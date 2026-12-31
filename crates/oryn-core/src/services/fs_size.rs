use parking_lot::{Condvar, Mutex};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DirSizeSummary {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    pub incomplete: bool,
    /// Whether a folder in it was left out, as it is on another disk.
    pub elsewhere: bool,
}

pub fn path_size(root: &Path) -> DirSizeSummary {
    paths_size(&[root]).remove(0)
}

pub fn paths_size(roots: &[&Path]) -> Vec<DirSizeSummary> {
    let mut sizes = vec![DirSizeSummary::default(); roots.len()];
    let mut folders = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        match std::fs::symlink_metadata(root) {
            Ok(meta) if meta.is_dir() => folders.push(i),
            Ok(meta) => {
                sizes[i] = DirSizeSummary {
                    bytes: meta.len(),
                    files: 1,
                    dirs: 0,
                    ..DirSizeSummary::default()
                }
            }
            Err(_) => {}
        }
    }
    let scan = Scan::new(&|| false);
    let dirs = folders.iter().map(|&i| Tally::new(roots[i], None));
    let dirs: Vec<Tally> = dirs.collect();
    walk_many(&dirs, &scan);
    for (i, dir) in folders.into_iter().zip(&dirs) {
        sizes[i] = dir.summary();
    }
    sizes
}

pub fn folder_size(root: &Path, cancelled: &AtomicBool) -> Option<DirSizeSummary> {
    size_unless(root, &|| cancelled.load(Ordering::Relaxed))
}

fn size_unless(root: &Path, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<DirSizeSummary> {
    let meta = std::fs::symlink_metadata(root).ok()?;
    if meta.is_symlink() {
        return None;
    }
    if !meta.is_dir() {
        return Some(DirSizeSummary {
            bytes: meta.len(),
            files: 1,
            dirs: 0,
            ..DirSizeSummary::default()
        });
    }
    let tally = Tally::new(root, Some(device_of(&meta)));
    walk_many(std::slice::from_ref(&tally), &Scan::new(cancelled));
    (!cancelled() && !tally.root_unreadable()).then(|| tally.summary())
}

#[cfg(unix)]
pub(super) fn device_of(meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::dev(meta)
}

#[cfg(not(unix))]
pub(super) fn device_of(_: &std::fs::Metadata) -> u64 {
    0
}

/// The number of a file that has several names on its disk.
#[cfg(unix)]
pub(super) fn link_id(meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
pub(super) fn link_id(_: &std::fs::Metadata) -> Option<(u64, u64)> {
    None
}

pub(super) struct Scan<'a> {
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
    pub once: bool,
    pub seen: Option<&'a AtomicU64>,
    pub done: &'a (dyn Fn(usize) + Sync),
}

impl<'a> Scan<'a> {
    pub fn new(cancelled: &'a (dyn Fn() -> bool + Sync)) -> Scan<'a> {
        Scan {
            cancelled,
            once: false,
            seen: None,
            done: &|_| {},
        }
    }

    fn stopped(&self) -> bool {
        (self.cancelled)()
    }
}

struct Work {
    queue: Vec<(usize, PathBuf)>,
    pending: usize,
}

pub(super) struct Tally<'a> {
    root: &'a Path,
    device: Option<u64>,
    left: AtomicUsize,
    bytes: AtomicU64,
    files: AtomicU64,
    dirs: AtomicU64,
    links: Mutex<HashMap<(u64, u64), u64>>,
    incomplete: AtomicBool,
    elsewhere: AtomicBool,
    root_unreadable: AtomicBool,
}

impl<'a> Tally<'a> {
    pub fn new(root: &'a Path, device: Option<u64>) -> Tally<'a> {
        Tally {
            root,
            device,
            left: AtomicUsize::new(1),
            bytes: AtomicU64::new(0),
            files: AtomicU64::new(0),
            dirs: AtomicU64::new(0),
            links: Mutex::default(),
            incomplete: AtomicBool::new(false),
            elsewhere: AtomicBool::new(false),
            root_unreadable: AtomicBool::new(false),
        }
    }

    fn note<T>(&self, result: std::io::Result<T>) -> Option<T> {
        result
            .map_err(|_| self.incomplete.store(true, Ordering::Relaxed))
            .ok()
    }

    fn on_device(
        &self,
        entry: &std::fs::DirEntry,
        kind: std::fs::FileType,
    ) -> std::io::Result<bool> {
        match self.device.filter(|_| kind.is_dir()) {
            Some(dev) => entry.metadata().map(|m| device_of(&m) == dev),
            None => Ok(true),
        }
    }

    fn add(&self, meta: Option<std::fs::Metadata>, once: bool) {
        self.files.fetch_add(1, Ordering::Relaxed);
        let Some(meta) = meta else { return };
        let link = link_id(&meta).filter(|_| once);
        let known = link.is_some_and(|id| self.links.lock().insert(id, meta.len()).is_some());
        if !known {
            self.bytes.fetch_add(meta.len(), Ordering::Relaxed);
        }
    }

    pub fn summary(&self) -> DirSizeSummary {
        DirSizeSummary {
            bytes: self.bytes.load(Ordering::SeqCst),
            files: self.files.load(Ordering::SeqCst),
            dirs: self.dirs.load(Ordering::SeqCst),
            incomplete: self.incomplete.load(Ordering::SeqCst),
            elsewhere: self.elsewhere.load(Ordering::SeqCst),
        }
    }

    pub fn root_unreadable(&self) -> bool {
        self.root_unreadable.load(Ordering::SeqCst)
    }

    pub fn into_links(self) -> HashMap<(u64, u64), u64> {
        self.links.into_inner()
    }
}

pub(super) fn walk_many(roots: &[Tally], scan: &Scan) {
    if roots.is_empty() {
        return;
    }
    let queue = roots.iter().enumerate().rev();
    let work = Mutex::new(Work {
        queue: queue.map(|(i, tally)| (i, tally.root.into())).collect(),
        pending: roots.len(),
    });
    let available = Condvar::new();

    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(8);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let (i, dir) = {
                    let mut guard = work.lock();
                    loop {
                        if let Some(next) = guard.queue.pop() {
                            break next;
                        }
                        if guard.pending == 0 {
                            available.notify_all();
                            return;
                        }
                        available.wait(&mut guard);
                    }
                };

                let tally = &roots[i];
                if scan_one(i, &dir, scan, tally, &work, &available) && dir == tally.root {
                    tally.root_unreadable.store(true, Ordering::Relaxed);
                }
                if tally.left.fetch_sub(1, Ordering::SeqCst) == 1 && !scan.stopped() {
                    (scan.done)(i);
                }

                let mut guard = work.lock();
                guard.pending -= 1;
                if guard.pending == 0 {
                    available.notify_all();
                }
            });
        }
    });
}

fn scan_one(
    root: usize,
    dir: &Path,
    scan: &Scan,
    tally: &Tally,
    work: &Mutex<Work>,
    available: &Condvar,
) -> bool {
    if scan.stopped() {
        return false;
    }
    let Some(entries) = tally.note(std::fs::read_dir(dir)) else {
        return true;
    };
    for entry in entries.take_while(|_| !scan.stopped()) {
        let kept = tally
            .note(entry)
            .and_then(|e| tally.note(e.file_type()).map(|ft| (e, ft)))
            .filter(|(_, ft)| !ft.is_symlink())
            .filter(|(e, ft)| {
                let here = tally.note(tally.on_device(e, *ft));
                tally
                    .elsewhere
                    .fetch_or(here == Some(false), Ordering::Relaxed);
                here == Some(true)
            });
        let Some((entry, ft)) = kept else { continue };
        if ft.is_dir() {
            tally.dirs.fetch_add(1, Ordering::Relaxed);
            tally.left.fetch_add(1, Ordering::SeqCst);
            let mut guard = work.lock();
            guard.queue.push((root, entry.path()));
            guard.pending += 1;
            available.notify_one();
        } else {
            tally.add(tally.note(entry.metadata()), scan.once);
            if let Some(seen) = scan.seen {
                seen.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{folder_size, path_size, paths_size, size_unless};
    use std::fs;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn live() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn folder_size_totals_nested_files() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), vec![0u8; 100]).unwrap();
        fs::create_dir_all(tmp.path().join("x/y")).unwrap();
        fs::write(tmp.path().join("x/b"), vec![0u8; 30]).unwrap();
        fs::write(tmp.path().join("x/y/c"), vec![0u8; 20]).unwrap();

        let s = folder_size(tmp.path(), &live()).unwrap();
        assert_eq!((s.bytes, s.files, s.dirs), (150, 3, 2));
    }

    #[test]
    fn folder_size_of_a_file_is_its_length() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a.bin");
        fs::write(&f, vec![0u8; 512]).unwrap();
        let s = folder_size(&f, &live()).unwrap();
        assert_eq!((s.bytes, s.files, s.dirs), (512, 1, 0));
    }

    #[test]
    fn folder_size_of_a_missing_path_is_nothing() {
        assert_eq!(
            folder_size(std::path::Path::new("/no/such/path"), &live()),
            None
        );
    }

    #[test]
    fn a_complete_walk_is_not_marked_incomplete() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), vec![0u8; 4]).unwrap();
        assert!(!folder_size(tmp.path(), &live()).unwrap().incomplete);
    }

    #[test]
    fn a_walk_stopped_inside_a_big_folder_returns_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..100 {
            fs::write(tmp.path().join(format!("f{i}")), b"x").unwrap();
        }
        let asked = AtomicUsize::new(0);
        let at_the_third_file = || asked.fetch_add(1, Ordering::SeqCst) >= 3;
        assert_eq!(size_unless(tmp.path(), &at_the_third_file), None);
        assert!(asked.into_inner() < 100, "the rest was read as well");
    }

    #[cfg(unix)]
    fn locked(path: &std::path::Path) -> Option<impl Drop> {
        use std::os::unix::fs::PermissionsExt;
        struct Unlock(std::path::PathBuf);
        impl Drop for Unlock {
            fn drop(&mut self) {
                let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
            }
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        let guard = Unlock(path.to_path_buf());
        fs::read_dir(path).is_err().then_some(guard)
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_folder_inside_marks_the_total_incomplete() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), vec![0u8; 10]).unwrap();
        let hidden = tmp.path().join("hidden");
        fs::create_dir(&hidden).unwrap();
        fs::write(hidden.join("big"), vec![0u8; 900]).unwrap();
        for _guard in locked(&hidden).into_iter() {
            let s = folder_size(tmp.path(), &live()).unwrap();
            assert_eq!((s.bytes, s.files, s.incomplete), (10, 1, true));
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_root_has_no_size() {
        let tmp = tempfile::tempdir().unwrap();
        let hidden = tmp.path().join("hidden");
        fs::create_dir(&hidden).unwrap();
        for _guard in locked(&hidden).into_iter() {
            assert_eq!(folder_size(&hidden, &live()), None);
        }
    }

    #[test]
    fn a_cancelled_walk_returns_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..40 {
            let d = tmp.path().join(format!("d{i}/inner"));
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("f"), vec![0u8; 10]).unwrap();
        }
        let stop = AtomicBool::new(true);
        let started = std::time::Instant::now();
        assert_eq!(folder_size(tmp.path(), &stop), None);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        stop.store(false, Ordering::SeqCst);
        assert_eq!(folder_size(tmp.path(), &stop).unwrap().bytes, 400);
    }

    #[cfg(unix)]
    #[test]
    fn folder_size_does_not_follow_links_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let sub = tmp.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("f"), vec![0u8; 10]).unwrap();
        std::os::unix::fs::symlink(tmp.path(), sub.join("loop")).unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("big"), vec![0u8; 999]).unwrap();
        std::os::unix::fs::symlink(outside.path(), sub.join("away")).unwrap();

        let s = folder_size(tmp.path(), &live()).unwrap();
        assert_eq!((s.bytes, s.files, s.dirs), (10, 1, 1));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_not_measured() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("f"), vec![0u8; 25]).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(folder_size(&link, &live()), None);
    }

    #[cfg(unix)]
    #[test]
    fn folder_size_stays_on_the_device_of_its_root() {
        use std::os::unix::fs::MetadataExt;
        let on_root = |want_same: bool| {
            let root_dev = fs::metadata("/").unwrap().dev();
            fs::read_dir("/")
                .unwrap()
                .flatten()
                .find(|e| {
                    e.metadata()
                        .is_ok_and(|m| m.is_dir() && (m.dev() == root_dev) == want_same)
                })
                .expect("a folder to compare")
        };
        let root = std::path::Path::new("/");
        let tally = super::Tally::new(root, Some(fs::metadata(root).unwrap().dev()));
        let (same, other) = (on_root(true), on_root(false));
        let dir = |e: &fs::DirEntry| e.file_type().unwrap();
        assert!(tally.on_device(&same, dir(&same)).unwrap());
        assert!(!tally.on_device(&other, dir(&other)).unwrap());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_that_has_another_disk_in_it_says_so() {
        // The terminals in /dev/pts are a file system of their own.
        assert!(
            folder_size(std::path::Path::new("/dev"), &live())
                .unwrap()
                .elsewhere
        );
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("inner")).unwrap();
        assert!(!folder_size(tmp.path(), &live()).unwrap().elsewhere);
    }

    #[cfg(unix)]
    #[test]
    fn file_size_is_its_length() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a.bin");
        fs::write(&f, vec![0u8; 512]).unwrap();
        let s = path_size(&f);
        assert_eq!((s.bytes, s.files, s.dirs), (512, 1, 0));
    }

    #[test]
    fn dir_size_sums_nested_files() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), vec![0u8; 100]).unwrap();
        fs::create_dir_all(tmp.path().join("x/y")).unwrap();
        fs::write(tmp.path().join("x/b"), vec![0u8; 30]).unwrap();
        fs::write(tmp.path().join("x/y/c"), vec![0u8; 20]).unwrap();

        let s = path_size(tmp.path());
        assert_eq!(s.bytes, 150);
        assert_eq!(s.files, 3);
        assert_eq!(s.dirs, 2);
    }

    #[test]
    fn deep_tree_does_not_overflow_stack() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = tmp.path().to_path_buf();
        for i in 0..200 {
            p.push(format!("d{i}"));
        }
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("leaf"), vec![0u8; 7]).unwrap();

        let s = path_size(tmp.path());
        assert_eq!(s.bytes, 7);
        assert_eq!(s.dirs, 200);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_cycle_terminates() {
        let tmp = tempfile::tempdir().unwrap();
        let sub = tmp.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("f"), vec![0u8; 10]).unwrap();
        std::os::unix::fs::symlink(tmp.path(), sub.join("loop")).unwrap();

        let s = path_size(tmp.path());
        assert_eq!(s.bytes, 10, "symlink must not be followed");
    }

    #[test]
    fn measuring_many_paths_at_once_gives_each_its_own_size_in_order() {
        let tmp = tempfile::tempdir().unwrap();
        let mut roots = Vec::new();
        for i in 0..40usize {
            let d = tmp.path().join(format!("d{i}"));
            fs::create_dir_all(d.join("inner")).unwrap();
            fs::write(d.join("a"), vec![0u8; i]).unwrap();
            fs::write(d.join("inner").join("b"), vec![0u8; 2]).unwrap();
            roots.push(d);
        }
        let file = tmp.path().join("loose.bin");
        fs::write(&file, vec![0u8; 9]).unwrap();
        roots.insert(5, file);
        roots.insert(9, tmp.path().join("gone"));
        let paths: Vec<&std::path::Path> = roots.iter().map(|p| p.as_path()).collect();
        let together = paths_size(&paths);
        let alone: Vec<_> = paths.iter().map(|p| path_size(p)).collect();
        assert_eq!(together, alone);
        assert_eq!(together[5].bytes, 9);
        assert_eq!(together[5].files, 1);
        assert_eq!(together[9], Default::default());
        assert_eq!(together[0].bytes, 2);
        assert_eq!(together[0].dirs, 1);
        assert_eq!(together[41].bytes, 39 + 2);
        assert!(paths_size(&[]).is_empty());
    }

    #[test]
    fn missing_path_is_zero() {
        assert_eq!(path_size(std::path::Path::new("/no/such/path")).bytes, 0);
    }

    #[test]
    fn wide_tree_drains_across_workers() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..60 {
            let d = tmp.path().join(format!("d{i}"));
            fs::create_dir_all(d.join("inner")).unwrap();
            fs::write(d.join("a"), vec![0u8; 3]).unwrap();
            fs::write(d.join("inner").join("b"), vec![0u8; 5]).unwrap();
        }
        let s = path_size(tmp.path());
        assert_eq!(s.bytes, 60 * 8);
        assert_eq!(s.files, 120);
        assert_eq!(s.dirs, 120);
    }
}
