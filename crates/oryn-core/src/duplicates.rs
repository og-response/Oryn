use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use walkdir::{DirEntry, WalkDir};

use crate::cloud::{state_of, CloudState};
use crate::hidden::{is_hidden, HAS_FLAG};
use crate::sealed::is_sealed;
use crate::stamp::Stamp;
use crate::tools::checksum::{check, open_as, read_chunks};

const SAMPLE: usize = 16 << 10;
const SAMPLED: u64 = 3 * SAMPLE as u64;
const CHUNK: usize = 1 << 20;
const MOST_WORKERS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twin {
    pub path: PathBuf,
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub size: u64,
    pub files: Vec<Twin>,
}

impl Group {
    pub fn spare(&self) -> u64 {
        self.size * (self.files.len() as u64).saturating_sub(1)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub groups: Vec<Group>,
    pub left_out: usize,
}

#[derive(Debug, Default)]
pub struct Progress {
    pub files: AtomicUsize,
    pub done: AtomicU64,
    pub whole: AtomicU64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Changed,
    LastOne,
}

pub fn may_go(file: &Twin, stays: &[Twin]) -> io::Result<Result<(), Refusal>> {
    if Stamp::of(&file.path)? != file.stamp {
        return Ok(Err(Refusal::Changed));
    }
    let stays = stays.iter().any(|twin| {
        let there = Stamp::of(&twin.path).is_ok_and(|now| now == twin.stamp);
        there && twin.stamp.id != file.stamp.id
    });
    Ok(if stays { Ok(()) } else { Err(Refusal::LastOne) })
}

struct Candidate {
    group: usize,
    path: PathBuf,
}

struct Known {
    group: usize,
    hash: blake3::Hash,
    whole: bool,
    twin: Twin,
}

#[derive(Clone, Copy)]
enum Depth {
    Sample,
    Whole,
}

pub struct Finder<'a> {
    pub hidden: bool,
    pub progress: &'a Progress,
    pub stop: &'a AtomicBool,
}

impl Finder<'_> {
    pub fn find(&self, root: &Path) -> io::Result<Option<Found>> {
        root.read_dir()?;
        let left_out = AtomicUsize::new(0);
        let candidates = self.same_size(root, &left_out);
        let read = |depth| {
            let left_out = &left_out;
            move |candidate: Candidate| match self.read(&candidate, depth) {
                Ok(known) => known,
                Err(_) => {
                    left_out.fetch_add(1, Ordering::Relaxed);
                    None
                }
            }
        };
        let sampled = self.on_threads(candidates, read(Depth::Sample));
        let sampled = same_content(once_each(in_order(sampled)));
        let (mut known, long): (Vec<_>, Vec<_>) = sampled.into_iter().partition(|k| k.whole);
        let sizes = long.iter().map(|known| known.twin.stamp.size).sum();
        self.progress.whole.store(sizes, Ordering::Relaxed);
        let long = long.into_iter().map(|known| Candidate {
            group: known.group,
            path: known.twin.path,
        });
        known.extend(self.on_threads(long.collect(), read(Depth::Whole)));
        if self.stopped() {
            return Ok(None);
        }
        Ok(Some(Found {
            groups: groups(same_content(once_each(in_order(known)))),
            left_out: left_out.into_inner(),
        }))
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn enters(&self, entry: &DirEntry) -> bool {
        if entry.depth() == 0 {
            return true;
        }
        if entry.file_type().is_dir() && is_sealed(entry.file_name()) {
            return false;
        }
        let facts = || entry.metadata().ok();
        let facts = (HAS_FLAG && !self.hidden).then(facts).flatten();
        self.hidden || !is_hidden(&entry.file_name().to_string_lossy(), facts.as_ref())
    }

    fn same_size(&self, root: &Path, left_out: &AtomicUsize) -> Vec<Candidate> {
        let mut files: Vec<(u64, PathBuf)> = Vec::new();
        let walk = WalkDir::new(root).same_file_system(true).into_iter();
        for step in walk.filter_entry(|entry| self.enters(entry)) {
            if self.stopped() {
                return Vec::new();
            }
            let sized = step.and_then(|entry| {
                let file = entry.file_type().is_file();
                Ok(match file {
                    true => Some((entry.metadata()?.len(), entry.into_path())),
                    false => None,
                })
            });
            match sized {
                Ok(None) => {}
                Ok(Some(file)) => {
                    self.progress.files.fetch_add(1, Ordering::Relaxed);
                    files.extend((file.0 > 0).then_some(file));
                }
                Err(_) => {
                    left_out.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        files.sort_unstable();
        let mut candidates = Vec::new();
        let (mut group, mut last) = (0, None);
        let mut files = files.into_iter().peekable();
        while let Some((size, path)) = files.next() {
            let before = last.replace(size) == Some(size);
            group += usize::from(!before);
            if before || files.peek().is_some_and(|next| next.0 == size) {
                candidates.push(Candidate { group, path });
            }
        }
        candidates
    }

    fn read(&self, candidate: &Candidate, depth: Depth) -> io::Result<Option<Known>> {
        let path = &candidate.path;
        let before = check(path, false)?;
        if state_of(path, &before.meta) == CloudState::Placeholder {
            return Err(io::Error::other("Not downloaded"));
        }
        let (file, size) = open_as(path, &before, false)?;
        let (hash, whole) = match depth {
            Depth::Sample if size > SAMPLED => (Some(sample(file, size)?), false),
            Depth::Sample => (self.hash(file, size, &AtomicU64::new(0))?, true),
            Depth::Whole => (self.hash(file, size, &self.progress.done)?, true),
        };
        let stamp = Stamp::from_checked(&before);
        if Stamp::of(path)? != stamp {
            return Err(io::Error::other("Changed meanwhile"));
        }
        Ok(hash.map(|hash| Known {
            group: candidate.group,
            hash,
            whole,
            twin: Twin {
                path: path.clone(),
                stamp,
            },
        }))
    }

    fn hash(&self, file: File, size: u64, done: &AtomicU64) -> io::Result<Option<blake3::Hash>> {
        let mut hasher = blake3::Hasher::new();
        let room = size.clamp(1, CHUNK as u64) as usize;
        let read = read_chunks(file, room, done, &|| self.stopped(), |part| {
            hasher.update(part);
        })?;
        Ok(read.then(|| hasher.finalize()))
    }

    fn on_threads<T, R>(&self, items: Vec<T>, work: impl Fn(T) -> Option<R> + Sync) -> Vec<R>
    where
        T: Send,
        R: Send,
    {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let workers = cores.min(MOST_WORKERS).min(items.len());
        let queue = Mutex::new(items.into_iter());
        let next = || {
            let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
            queue.next().filter(|_| !self.stopped())
        };
        let done = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    let mut own = Vec::new();
                    while let Some(item) = next() {
                        own.extend(work(item));
                    }
                    let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
                    done.append(&mut own);
                });
            }
        });
        done.into_inner().unwrap_or_else(PoisonError::into_inner)
    }
}

fn sample(mut file: File, size: u64) -> io::Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    let mut part = vec![0; SAMPLE];
    for start in [0, size / 2, size - SAMPLE as u64] {
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut part)?;
        hasher.update(&part);
    }
    Ok(hasher.finalize())
}

fn in_order(mut known: Vec<Known>) -> Vec<Known> {
    known.sort_unstable_by(|a, b| {
        let content = (a.group, a.hash.as_bytes()).cmp(&(b.group, b.hash.as_bytes()));
        content.then_with(|| a.twin.path.cmp(&b.twin.path))
    });
    known
}

fn once_each(mut known: Vec<Known>) -> Vec<Known> {
    let mut seen = HashSet::with_capacity(known.len());
    known.retain(|known| seen.insert(known.twin.stamp.id));
    known
}

fn is_same(a: &Known, b: &Known) -> bool {
    (a.group, a.hash) == (b.group, b.hash)
}

fn same_content(known: Vec<Known>) -> Vec<Known> {
    let alike: Vec<bool> = known
        .chunk_by(is_same)
        .flat_map(|same| std::iter::repeat_n(same.len() > 1, same.len()))
        .collect();
    let known = known.into_iter().zip(alike);
    known
        .filter_map(|(known, alike)| alike.then_some(known))
        .collect()
}

fn groups(known: Vec<Known>) -> Vec<Group> {
    let same = known.chunk_by(is_same);
    let mut groups: Vec<Group> = same
        .map(|same| Group {
            size: same[0].twin.stamp.size,
            files: same.iter().map(|known| known.twin.clone()).collect(),
        })
        .collect();
    groups.sort_by_key(|group| std::cmp::Reverse(group.spare()));
    groups
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::cloud::simulate;

    struct Room(tempfile::TempDir);

    impl Room {
        fn new(files: &[(&str, &[u8])]) -> Room {
            let room = Room(tempfile::tempdir().unwrap());
            for (name, content) in files {
                let path = room.at(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, content).unwrap();
            }
            room
        }

        fn at(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }

        fn found(&self, hidden: bool) -> Found {
            let progress = Progress::default();
            let finder = Finder {
                hidden,
                progress: &progress,
                stop: &AtomicBool::new(false),
            };
            let found = finder.find(self.0.path()).unwrap().unwrap();
            let count = |count: &AtomicU64| count.load(Ordering::Relaxed);
            assert_eq!(count(&progress.done), count(&progress.whole));
            found
        }

        fn names(&self, found: &Found) -> Vec<Vec<String>> {
            let name = |twin: &Twin| {
                let name = twin.path.strip_prefix(self.0.path()).unwrap();
                name.to_str().unwrap().replace('\\', "/")
            };
            let groups = found.groups.iter();
            groups.map(|g| g.files.iter().map(name).collect()).collect()
        }
    }

    #[test]
    fn files_of_the_same_content_are_together_and_the_most_room_comes_first() {
        let room = Room::new(&[
            ("a.txt", b"twins"),
            ("sub/b.txt", b"twins"),
            ("sub/other.txt", b"snowt"),
            ("large 1", &[7; 60]),
            ("large 2", &[7; 60]),
            ("large 3", &[7; 60]),
            ("empty 1", b""),
            ("empty 2", b""),
            ("alone", b"nobody has this size"),
        ]);
        let found = room.found(false);
        let right = [
            vec!["large 1", "large 2", "large 3"],
            vec!["a.txt", "sub/b.txt"],
        ];
        assert_eq!(room.names(&found), right);
        assert_eq!((found.groups[0].spare(), found.groups[0].size), (120, 60));
        assert_eq!(found.left_out, 0);
    }

    #[test]
    fn long_files_are_read_whole_before_they_are_called_the_same() {
        let long = vec![7; 200_000];
        let mut other = long.clone();
        other[40_000] = 8;
        let room = Room::new(&[("a", &long), ("b", &long), ("c", &other)]);
        assert_eq!(room.names(&room.found(false)), [["a", "b"]]);
        let room = Room::new(&[("a", &long), ("c", &other)]);
        assert!(room.found(false).groups.is_empty());
        other[0] = 9;
        let room = Room::new(&[("a", &long), ("c", &other)]);
        assert!(room.found(false).groups.is_empty());
    }

    #[test]
    fn hidden_files_come_when_they_are_wanted_and_those_of_git_never() {
        let room = Room::new(&[
            ("a", b"twins"),
            (".b", b"twins"),
            (".folder/c", b"twins"),
            (".git/d", b"twins"),
        ]);
        assert!(room.found(false).groups.is_empty());
        assert_eq!(room.names(&room.found(true)), [[".b", ".folder/c", "a"]]);
    }

    #[test]
    fn two_names_of_one_file_are_no_duplicates() {
        let room = Room::new(&[("a", b"twins"), ("c", b"twins")]);
        fs::hard_link(room.at("a"), room.at("b")).unwrap();
        assert_eq!(room.names(&room.found(false)), [["a", "c"]]);
        fs::remove_file(room.at("c")).unwrap();
        assert!(room.found(false).groups.is_empty());
    }

    #[test]
    fn a_file_that_is_only_in_the_cloud_is_left_out_and_not_read() {
        let room = Room::new(&[("a", b"twins"), ("b", b"twins"), ("c", b"twins")]);
        simulate(&room.at("b"), Some(CloudState::Placeholder));
        let found = room.found(false);
        simulate(&room.at("b"), None);
        assert_eq!(room.names(&found), [["a", "c"]]);
        assert_eq!(found.left_out, 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_passed_and_what_cannot_be_read_is_counted() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let room = Room::new(&[("a", b"twins"), ("b", b"twins"), ("locked/c", b"twins")]);
        symlink(room.at("a"), room.at("link")).unwrap();
        symlink(room.0.path(), room.at("loop")).unwrap();
        let mode = |name: &str, mode| {
            fs::set_permissions(room.at(name), fs::Permissions::from_mode(mode)).unwrap();
        };
        mode("b", 0);
        mode("locked", 0);
        let readable = File::open(room.at("b")).is_ok();
        let found = room.found(false);
        mode("locked", 0o755);
        if !readable {
            assert!(found.groups.is_empty(), "{found:?}");
            assert_eq!(found.left_out, 2);
        }
        mode("b", 0o644);
        assert_eq!(room.names(&room.found(false)), [["a", "b", "locked/c"]]);
    }

    #[test]
    fn a_stop_ends_it_and_a_folder_that_is_gone_is_an_error() {
        let long = vec![7; 200_000];
        let room = Room::new(&[("a", &long), ("b", &long)]);
        let progress = Progress::default();
        let find = |stop: bool, path: &Path| {
            let finder = Finder {
                hidden: false,
                progress: &progress,
                stop: &AtomicBool::new(stop),
            };
            finder.find(path)
        };
        assert!(find(true, room.0.path()).unwrap().is_none());
        assert_eq!(progress.done.load(Ordering::Relaxed), 0);
        assert!(find(false, &room.at("gone")).is_err());
        let finder = Finder {
            hidden: false,
            progress: &progress,
            stop: &AtomicBool::new(true),
        };
        let candidate = Candidate {
            group: 0,
            path: room.at("a"),
        };
        let read = finder.read(&candidate, Depth::Whole).unwrap();
        assert!(read.is_none(), "it stops within a file");
    }

    #[test]
    fn a_copy_may_go_only_while_another_stays_as_it_was() {
        let room = Room::new(&[("a", b"twins"), ("b", b"twins"), ("c", b"twins")]);
        let files = room.found(false).groups.remove(0).files;
        let [a, b, c] = [&files[0], &files[1], &files[2]];
        let go = |file: &Twin, stays: &[&Twin]| {
            let stays: Vec<_> = stays.iter().map(|&twin| twin.clone()).collect();
            may_go(file, &stays).map_err(|error| error.kind())
        };
        assert_eq!(go(a, &[b, c]), Ok(Ok(())));
        assert_eq!(go(a, &[]), Ok(Err(Refusal::LastOne)));
        assert_eq!(go(a, &[a]), Ok(Err(Refusal::LastOne)));
        fs::write(&b.path, "other words").unwrap();
        assert_eq!(go(a, &[b, c]), Ok(Ok(())), "one is enough");
        assert_eq!(go(a, &[b]), Ok(Err(Refusal::LastOne)));
        assert_eq!(go(b, &[c]), Ok(Err(Refusal::Changed)));
        fs::remove_file(&c.path).unwrap();
        assert_eq!(go(a, &[b, c]), Ok(Err(Refusal::LastOne)));
        assert_eq!(go(c, &[a]), Err(io::ErrorKind::NotFound));
    }
}
