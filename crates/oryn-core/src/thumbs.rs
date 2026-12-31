use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageFormat};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};

pub const CAP_BYTES: u64 = 256 * 1024 * 1024;
const COUNT_AGAIN: u32 = 64;
const LEFT_BEHIND: Duration = Duration::from_secs(60 * 60);

static TOTALS: Mutex<BTreeMap<PathBuf, Total>> = Mutex::new(BTreeMap::new());
static WRITES: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct Total {
    bytes: u64,
    writes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: PathBuf,
    pub len: u64,
    pub modified_ns: i128,
    pub size: (u32, u32),
}

impl Key {
    pub fn of(path: &Path, size: (u32, u32)) -> io::Result<Self> {
        let meta = fs::metadata(path)?;
        let modified_ns = match meta.modified()?.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        };
        Ok(Self {
            path: path.to_path_buf(),
            len: meta.len(),
            modified_ns,
            size,
        })
    }

    pub fn file_name(&self) -> String {
        let mut h = Sha256::new();
        h.update(self.path.as_os_str().as_encoded_bytes());
        h.update(self.len.to_le_bytes());
        h.update(self.modified_ns.to_le_bytes());
        h.update(self.size.0.to_le_bytes());
        h.update(self.size.1.to_le_bytes());
        format!("{}.png", hex::encode(h.finalize()))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    pub fn pack(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
        let mut png = Vec::new();
        let encoder =
            PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
        let is_whole = rgba.len() as u64 == u64::from(width) * u64::from(height) * 4;
        let written =
            is_whole.then(|| encoder.write_image(rgba, width, height, ExtendedColorType::Rgba8))?;
        written.ok().map(|()| png)
    }

    pub fn unpack(png: &[u8]) -> Option<Self> {
        let image = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?;
        let rgba = image.into_rgba8();
        let (width, height) = rgba.dimensions();
        Some(Self {
            width,
            height,
            rgba: rgba.into_raw(),
        })
    }
}

pub struct Cache {
    dir: PathBuf,
    cap: u64,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>, cap: u64) -> Self {
        Self {
            dir: dir.into(),
            cap,
        }
    }

    pub fn path_of(&self, key: &Key) -> PathBuf {
        self.dir.join(key.file_name())
    }

    pub fn room(&self) -> io::Result<PathBuf> {
        make_private(&self.dir)?;
        let write = WRITES.fetch_add(1, Ordering::Relaxed);
        let name = format!("new-{}-{write}.png", std::process::id());
        Ok(self.dir.join(name))
    }

    pub fn holds(&self, file: &Path) -> bool {
        file.parent().is_some_and(|folder| {
            folder == self.dir || same_file::is_same_file(folder, &self.dir).unwrap_or(false)
        })
    }

    pub fn get(&self, key: &Key) -> Option<Vec<u8>> {
        let path = self.path_of(key);
        let bytes = fs::read(&path).ok()?;
        let file = fs::OpenOptions::new().write(true).open(&path).ok()?;
        file.set_modified(SystemTime::now()).ok()?;
        Some(bytes)
    }

    pub fn put(&self, key: &Key, png: &[u8]) -> io::Result<()> {
        make_private(&self.dir)?;
        let path = self.path_of(key);
        let write = WRITES.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}-{write}.tmp", std::process::id()));
        let written = fs::write(&tmp, png);
        let mut totals = TOTALS.lock();
        let replaced = fs::metadata(&path).map_or(0, |m| m.len());
        let written = written.and_then(|()| fs::rename(&tmp, &path));
        if let Err(error) = written {
            let _ = fs::remove_file(&tmp);
            return Err(error);
        }
        let known = totals.get(&self.dir).filter(|t| t.writes < COUNT_AGAIN);
        let mut total = match known {
            Some(known) => Total {
                bytes: (known.bytes + png.len() as u64).saturating_sub(replaced),
                writes: known.writes + 1,
            },
            None => Total {
                bytes: self.total()?,
                writes: 0,
            },
        };
        if total.bytes > self.cap {
            total.bytes = self.evict()?;
        }
        totals.insert(self.dir.clone(), total);
        Ok(())
    }

    fn total(&self) -> io::Result<u64> {
        Ok(self.listed()?.iter().map(|f| f.1).sum())
    }

    fn listed(&self) -> io::Result<Vec<(SystemTime, u64, PathBuf)>> {
        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            let ending = path.extension().and_then(|ending| ending.to_str());
            if ending == Some("tmp") && is_left_behind(&entry) {
                let _ = fs::remove_file(&path);
            }
            if ending != Some("png") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                files.push((meta.modified()?, meta.len(), path));
            }
        }
        Ok(files)
    }

    fn evict(&self) -> io::Result<u64> {
        let mut files = self.listed()?;
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.0);
        for (_, len, path) in files {
            if total <= self.cap {
                break;
            }
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {}
                _ => total -= len,
            }
        }
        Ok(total)
    }
}

fn is_left_behind(entry: &fs::DirEntry) -> bool {
    let modified = entry.metadata().and_then(|meta| meta.modified());
    let age = modified.ok().and_then(|at| at.elapsed().ok());
    age.is_some_and(|age| age > LEFT_BEHIND)
}

fn make_private(dir: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::metadata(dir) {
        return close_to_others(dir, &meta);
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(dir)
}

#[cfg(unix)]
fn close_to_others(dir: &Path, meta: &fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if meta.permissions().mode() & 0o077 == 0 {
        return Ok(());
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn close_to_others(_: &Path, _: &fs::Metadata) -> io::Result<()> {
    Ok(())
}

pub fn dir_under(data: &Path) -> PathBuf {
    data.join("cache").join("thumbs")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, len: u64, modified_ns: i128, edge: u32) -> Key {
        Key {
            path: PathBuf::from(name),
            len,
            modified_ns,
            size: (edge, 8),
        }
    }

    #[test]
    fn file_name_depends_on_every_field() {
        let base = key("a.png", 10, 5, 88);
        assert_eq!(base.file_name(), key("a.png", 10, 5, 88).file_name());
        assert_ne!(base.file_name(), key("b.png", 10, 5, 88).file_name());
        assert_ne!(base.file_name(), key("a.png", 11, 5, 88).file_name());
        assert_ne!(base.file_name(), key("a.png", 10, 6, 88).file_name());
        assert_ne!(base.file_name(), key("a.png", 10, 5, 89).file_name());
        let higher = Key {
            size: (88, 9),
            ..base.clone()
        };
        assert_ne!(base.file_name(), higher.file_name());
        assert!(base.file_name().ends_with(".png"));
    }

    #[test]
    fn put_then_get_round_trips_and_missing_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path(), CAP_BYTES);
        let k = key("a.png", 1, 1, 8);
        assert_eq!(cache.get(&k), None);
        cache.put(&k, b"thumb").unwrap();
        assert_eq!(cache.get(&k).as_deref(), Some(&b"thumb"[..]));
        assert!(cache.path_of(&k).exists());
    }

    #[test]
    fn oldest_entries_are_evicted_first_and_hits_refresh_age() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path(), 12);
        let (k1, k2, k3) = (key("1", 1, 1, 8), key("2", 1, 1, 8), key("3", 1, 1, 8));
        cache.put(&k1, b"aaaaaa").unwrap();
        cache.put(&k2, b"bbbbbb").unwrap();
        let old = UNIX_EPOCH + Duration::from_secs(1000);
        fs::File::options()
            .write(true)
            .open(cache.path_of(&k1))
            .unwrap()
            .set_modified(old)
            .unwrap();
        fs::File::options()
            .write(true)
            .open(cache.path_of(&k2))
            .unwrap()
            .set_modified(old + Duration::from_secs(1))
            .unwrap();
        assert!(cache.get(&k1).is_some());
        cache.put(&k3, b"cccccc").unwrap();
        assert!(cache.path_of(&k1).exists());
        assert!(!cache.path_of(&k2).exists());
        assert!(cache.path_of(&k3).exists());
    }

    #[test]
    fn the_running_total_starts_from_what_is_on_disk_and_counts_a_rewrite_once() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("old.png"), "xxxxxxxx").unwrap();
        fs::File::options()
            .write(true)
            .open(dir.path().join("old.png"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1000))
            .unwrap();
        let cache = Cache::new(dir.path(), 16);
        let (k1, k2) = (key("1", 1, 1, 8), key("2", 1, 1, 8));
        cache.put(&k1, b"aaaa").unwrap();
        cache.put(&k1, b"bbbb").unwrap();
        cache.put(&k1, b"cccc").unwrap();
        assert!(dir.path().join("old.png").exists());
        assert_eq!(TOTALS.lock()[dir.path()].bytes, 12);
        cache.put(&k2, b"ddddd").unwrap();
        assert!(!dir.path().join("old.png").exists());
        assert_eq!(cache.get(&k1).as_deref(), Some(&b"cccc"[..]));
        assert_eq!(TOTALS.lock()[dir.path()].bytes, 9);
    }

    #[test]
    fn many_writes_keep_the_cache_under_its_cap_and_drop_the_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path(), 100);
        for i in 0..60 {
            let k = key(&i.to_string(), 1, 1, 8);
            cache.put(&k, b"0123456789").unwrap();
            fs::File::options()
                .write(true)
                .open(cache.path_of(&k))
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(1000 + i))
                .unwrap();
        }
        let left: Vec<bool> = (0..60)
            .map(|i| cache.path_of(&key(&i.to_string(), 1, 1, 8)).exists())
            .collect();
        assert_eq!(left.iter().filter(|kept| **kept).count(), 10);
        assert!(left[50..].iter().all(|kept| *kept));
    }

    #[test]
    fn what_a_stopped_write_left_behind_goes_after_a_while() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a.1-0.tmp"), dir.path().join("b.1-1.tmp"));
        fs::write(&old, "old").unwrap();
        fs::write(&new, "new").unwrap();
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - LEFT_BEHIND * 2)
            .unwrap();
        let cache = Cache::new(dir.path(), CAP_BYTES);
        cache.put(&key("a", 1, 1, 8), b"a").unwrap();
        assert!(!old.exists());
        assert!(new.exists());
    }

    #[test]
    fn what_another_program_wrote_is_counted_after_a_while() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path(), 100);
        let k = key("a", 1, 1, 8);
        cache.put(&k, b"a").unwrap();
        fs::write(dir.path().join("other.png"), [0; 200]).unwrap();
        for _ in 0..=COUNT_AGAIN {
            cache.put(&k, b"a").unwrap();
        }
        assert!(cache.path_of(&k).exists());
        assert!(!dir.path().join("other.png").exists());
    }

    #[test]
    fn evict_ignores_non_png_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("note.txt"), "xxxxxxxxxxxxxxxxxxxx").unwrap();
        let cache = Cache::new(dir.path(), 4);
        cache.put(&key("a", 1, 1, 8), b"abcd").unwrap();
        assert!(dir.path().join("note.txt").exists());
    }

    #[test]
    fn a_key_is_made_of_what_the_file_is_now() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.png");
        fs::write(&file, "four").unwrap();
        let at = |time| {
            let opened = fs::File::options().write(true).open(&file).unwrap();
            opened.set_modified(time).unwrap();
            Key::of(&file, (3, 2)).unwrap()
        };
        let made = at(UNIX_EPOCH + Duration::from_millis(1500));
        assert_eq!(
            (made.len, made.modified_ns, made.size),
            (4, 1_500_000_000, (3, 2))
        );
        assert_eq!(
            at(UNIX_EPOCH - Duration::from_secs(2)).modified_ns,
            -2_000_000_000
        );
        assert!(Key::of(&dir.path().join("gone"), (3, 2)).is_err());
    }

    #[test]
    fn pixels_come_back_as_they_were_and_broken_ones_do_not() {
        let rgba = [200, 100, 50, 10, 0, 0, 0, 0];
        let png = Pixels::pack(1, 2, &rgba).unwrap();
        let found = Pixels::unpack(&png).unwrap();
        assert_eq!((found.width, found.height), (1, 2));
        assert_eq!(found.rgba, rgba);
        assert_eq!(Pixels::pack(2, 2, &rgba), None);
        assert_eq!(Pixels::unpack(&png[..20]), None);
    }

    #[test]
    fn it_knows_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path().join("thumbs"), CAP_BYTES);
        assert!(cache.holds(&dir.path().join("thumbs").join("a.png")));
        assert!(!cache.holds(&dir.path().join("a.png")));
        cache.put(&key("a", 1, 1, 8), b"a").unwrap();
        let other_name = dir.path().join("thumbs").join(".").join("a.png");
        assert!(cache.holds(&other_name));
    }

    #[test]
    fn a_picture_that_cannot_be_written_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path(), CAP_BYTES);
        let k = key("a", 1, 1, 8);
        fs::create_dir(cache.path_of(&k)).unwrap();
        assert!(cache.put(&k, b"a").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn one_picture_can_be_put_from_many_threads() {
        let dir = tempfile::tempdir().unwrap();
        let k = key("a", 1, 1, 8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let cache = Cache::new(dir.path(), CAP_BYTES);
                    for _ in 0..20 {
                        let _ = cache.put(&k, b"thumb");
                    }
                });
            }
        });
        let cache = Cache::new(dir.path(), CAP_BYTES);
        assert_eq!(cache.get(&k).as_deref(), Some(&b"thumb"[..]));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_open_the_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let own = dir_under(dir.path());
        let cache = Cache::new(&own, CAP_BYTES);
        cache.put(&key("a", 1, 1, 8), b"a").unwrap();
        let mode = || fs::metadata(&own).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(), 0o700);
        fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
        cache.put(&key("b", 1, 1, 8), b"b").unwrap();
        assert_eq!(mode(), 0o700);
    }

    #[test]
    fn dir_under_puts_thumbs_inside_the_data_dir() {
        assert_eq!(
            dir_under(Path::new("/d")),
            PathBuf::from("/d").join("cache").join("thumbs")
        );
    }
}
