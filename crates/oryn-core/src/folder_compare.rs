use std::cmp::Ordering as Order;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::UNIX_EPOCH;

use oryn_words::tr;
use unicode_normalization::UnicodeNormalization;
use walkdir::WalkDir;

use crate::duplicates::Progress;
use crate::empty_folders::is_system_file;
use crate::tools::checksum::not_downloaded;
use crate::tools::work_queue::Queue;

/// What a system keeps at the top of a disk, or its trash in the home folder.
const OF_THE_DISK: [&str; 9] = [
    "$RECYCLE.BIN",
    "System Volume Information",
    ".Trash",
    ".Trashes",
    ".Spotlight-V100",
    ".fseventsd",
    ".DocumentRevisions-V100",
    ".TemporaryItems",
    "lost+found",
];
const SAME_TIME: i128 = 2_000_000_000;
const CHUNK: u64 = 256 << 10;
const MOST_WORKERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Folder,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Seen {
    pub kind: Kind,
    pub size: u64,
    pub modified: i128,
    pub inside: u64,
}

impl Seen {
    fn of(facts: &Metadata) -> Option<Seen> {
        let kind = facts.file_type();
        let kind = if kind.is_symlink() {
            Kind::Link
        } else if kind.is_dir() {
            Kind::Folder
        } else if kind.is_file() {
            Kind::File
        } else {
            return None;
        };
        if kind == Kind::Folder {
            return Some(Seen {
                kind,
                size: 0,
                modified: 0,
                inside: 0,
            });
        }
        let modified = match facts.modified().ok()?.duration_since(UNIX_EPOCH) {
            Ok(since) => since.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        };
        Some(Seen {
            kind,
            size: facts.len(),
            modified,
            inside: 0,
        })
    }

    fn with_inside(self, path: &Path, stopped: &dyn Fn() -> bool) -> Seen {
        match self.kind {
            Kind::Folder => Seen {
                inside: inside(path, stopped),
                ..self
            },
            _ => self,
        }
    }
}

fn inside(folder: &Path, stopped: &dyn Fn() -> bool) -> u64 {
    let mut sum = 0u64;
    let walk = WalkDir::new(folder).min_depth(1);
    for entry in walk.into_iter().take_while(|_| !stopped()) {
        let mut hasher = DefaultHasher::new();
        match &entry {
            Ok(entry) if is_system_file(entry.file_name()) => continue,
            Ok(entry) => {
                entry.path().strip_prefix(folder).ok().hash(&mut hasher);
                let seen = entry.metadata().ok().and_then(|facts| Seen::of(&facts));
                seen.hash(&mut hasher);
            }
            Err(error) => error.path().hash(&mut hasher),
        }
        sum = sum.wrapping_add(hasher.finish());
    }
    sum
}

pub fn is_as_seen(path: &Path, seen: Option<Seen>) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(facts) => {
            let now = Seen::of(&facts).map(|now| now.with_inside(path, &|| false));
            Ok(seen.is_some() && now == seen)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(seen.is_none()),
        Err(error) => Err(error),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Same,
    LeftNewer,
    RightNewer,
    Differs,
    LeftOnly,
    RightOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    pub path: PathBuf,
    pub seen: Seen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub left: Option<Side>,
    pub right: Option<Side>,
    pub beside: Option<PathBuf>,
    pub state: State,
}

impl Row {
    fn path(&self) -> Option<&Path> {
        let side = self.left.as_ref().or(self.right.as_ref());
        side.map(|side| side.path.as_path())
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub rows: Vec<Row>,
    pub left_out: usize,
}

pub struct Comparer<'a> {
    pub contents: bool,
    pub progress: &'a Progress,
    pub stop: &'a AtomicBool,
}

struct Pair {
    left: PathBuf,
    right: PathBuf,
}

type Names = Vec<(OsString, Option<Seen>)>;

impl Comparer<'_> {
    pub fn compare(&self, left: &Path, right: &Path) -> io::Result<Option<Found>> {
        let wholes = (left.canonicalize()?, right.canonicalize()?);
        if wholes.0 == wholes.1 {
            return Err(io::Error::other(tr!("it is the same folder on both sides")));
        }
        if wholes.0.starts_with(&wholes.1) || wholes.1.starts_with(&wholes.0) {
            return Err(io::Error::other(tr!("one folder is in the other")));
        }
        left.read_dir()?;
        right.read_dir()?;
        let mut found = self.walk(left, right);
        if self.contents {
            self.read(left, right, &mut found);
        }
        found.rows.sort_unstable_by(|a, b| a.path().cmp(&b.path()));
        Ok((!self.stopped()).then_some(found))
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn walk(&self, left: &Path, right: &Path) -> Found {
        let queue = Queue::new(Pair {
            left: PathBuf::new(),
            right: PathBuf::new(),
        });
        let (rows, left_out) = (Mutex::new(Vec::new()), AtomicUsize::new(0));
        let work = || {
            while let Some(mut turn) = queue.next(&|| self.stopped()) {
                let Some(pair) = turn.take() else { continue };
                let mut below = Vec::new();
                let (found, out) = self.compare_pair((left, right), &pair, &mut below);
                below.into_iter().for_each(|pair| turn.add(pair));
                left_out.fetch_add(out, Ordering::Relaxed);
                let mut rows = rows.lock().unwrap_or_else(PoisonError::into_inner);
                rows.extend(found);
            }
        };
        let cores = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            for _ in 1..cores.min(MOST_WORKERS) {
                scope.spawn(work);
            }
            work();
        });
        Found {
            rows: rows.into_inner().unwrap_or_else(PoisonError::into_inner),
            left_out: left_out.into_inner(),
        }
    }

    fn compare_pair(
        &self,
        (left, right): (&Path, &Path),
        pair: &Pair,
        below: &mut Vec<Pair>,
    ) -> (Vec<Row>, usize) {
        let folders = (left.join(&pair.left), right.join(&pair.right));
        let top = pair.left.as_os_str().is_empty();
        let lists = self
            .names(&folders.0, top)
            .and_then(|names| Ok((names, self.names(&folders.1, top)?)));
        let Ok((l, r)) = lists else {
            return (Vec::new(), 1);
        };
        let (mut rows, mut left_out) = (Vec::new(), 0);
        for (l, r) in paired(l, r, (&folders.0, &folders.1)) {
            let known = [&l, &r].map(|side| side.as_ref().is_none_or(|(_, seen)| seen.is_some()));
            if known != [true; 2] {
                left_out += 1;
                continue;
            }
            let side = |side: Option<(OsString, Option<Seen>)>, folder: &Path| {
                let (name, seen) = side?;
                Some(Side {
                    path: folder.join(name),
                    seen: seen?,
                })
            };
            let (l, r) = (side(l, &pair.left), side(r, &pair.right));
            let state = match (&l, &r) {
                (Some(_), None) => State::LeftOnly,
                (None, _) => State::RightOnly,
                (Some(l), Some(r)) => match (l.seen.kind, r.seen.kind) {
                    (Kind::Folder, Kind::Folder) => {
                        below.push(Pair {
                            left: l.path.clone(),
                            right: r.path.clone(),
                        });
                        continue;
                    }
                    (Kind::Link, Kind::Link) => {
                        let ways = [(left, l), (right, r)];
                        match ways.map(|(root, side)| fs::read_link(root.join(&side.path))) {
                            [Ok(l), Ok(r)] if l == r => State::Same,
                            [Ok(_), Ok(_)] => State::Differs,
                            _ => {
                                left_out += 1;
                                continue;
                            }
                        }
                    }
                    (Kind::File, Kind::File) if is_alike(&l.seen, &r.seen) => State::Same,
                    (Kind::File, Kind::File) => newer(&l.seen, &r.seen),
                    _ => State::Differs,
                },
            };
            let beside = match (&l, &r) {
                _ if pair.left == pair.right => None,
                (Some(l), None) => l.path.file_name().map(|name| pair.right.join(name)),
                (None, Some(r)) => r.path.file_name().map(|name| pair.left.join(name)),
                _ => None,
            };
            let whole = |side: Option<Side>, root: &Path| {
                side.map(|side| Side {
                    seen: (side.seen).with_inside(&root.join(&side.path), &|| self.stopped()),
                    ..side
                })
            };
            rows.push(Row {
                left: whole(l, left),
                right: whole(r, right),
                beside,
                state,
            });
        }
        (rows, left_out)
    }

    fn names(&self, folder: &Path, top: bool) -> io::Result<Names> {
        let mut names = Vec::new();
        for entry in folder.read_dir()? {
            if self.stopped() {
                break;
            }
            let entry = entry?;
            let name = entry.file_name();
            if is_system_file(&name) || top && is_of_the_disk(&name) {
                continue;
            }
            let seen = entry.metadata().ok().and_then(|facts| Seen::of(&facts));
            names.push((name, seen));
        }
        self.progress
            .files
            .fetch_add(names.len(), Ordering::Relaxed);
        names.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Ok(names)
    }

    fn read(&self, left: &Path, right: &Path, found: &mut Found) {
        let same_size = |row: &Row| match (&row.left, &row.right) {
            (Some(l), Some(r)) if [l.seen.kind, r.seen.kind] == [Kind::File; 2] => {
                (l.seen.size == r.seen.size).then_some(l.seen.size)
            }
            _ => None,
        };
        let whole = found.rows.iter().filter_map(same_size).sum();
        self.progress.whole.store(whole, Ordering::Relaxed);
        let mut left_out = 0;
        found.rows.retain_mut(|row| {
            let sides = [(left, &row.left), (right, &row.right)];
            let sides = sides.into_iter().filter_map(|(root, side)| {
                let side = side.as_ref().filter(|side| side.seen.kind == Kind::File)?;
                Some(root.join(&side.path))
            });
            let mut closed =
                sides.filter(|path| !not_downloaded(path) && File::open(path).is_err());
            if !self.stopped() && closed.next().is_some() {
                left_out += 1;
                return false;
            }
            let (Some(_), Some(l), Some(r)) = (same_size(row), &row.left, &row.right) else {
                return true;
            };
            let same = self.has_same_bytes(&left.join(&l.path), &right.join(&r.path));
            match same {
                Ok(true) => row.state = State::Same,
                Ok(false) => row.state = newer(&l.seen, &r.seen),
                Err(_) => left_out += 1,
            }
            same.is_ok()
        });
        found.left_out += left_out;
    }

    fn has_same_bytes(&self, left: &Path, right: &Path) -> io::Result<bool> {
        if self.stopped() || not_downloaded(left) || not_downloaded(right) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let (l, r) = (File::open(left)?, File::open(right)?);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        loop {
            for (mut file, bytes) in [(&l, &mut a), (&r, &mut b)] {
                bytes.clear();
                file.by_ref().take(CHUNK).read_to_end(bytes)?;
            }
            if a != b {
                return Ok(false);
            }
            if a.is_empty() {
                return Ok(true);
            }
            if self.stopped() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.progress
                .done
                .fetch_add(a.len() as u64, Ordering::Relaxed);
        }
    }
}

fn is_of_the_disk(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    let is_one = |known: &&str| known.eq_ignore_ascii_case(&name);
    name.starts_with(".Trash-") || OF_THE_DISK.iter().any(is_one)
}

fn is_alike(left: &Seen, right: &Seen) -> bool {
    left.size == right.size && (left.modified - right.modified).abs() <= SAME_TIME
}

fn newer(left: &Seen, right: &Seen) -> State {
    match left.modified - right.modified {
        later if later > SAME_TIME => State::LeftNewer,
        later if later < -SAME_TIME => State::RightNewer,
        _ => State::Differs,
    }
}

type Name = (OsString, Option<Seen>);

fn paired(left: Names, right: Names, folders: (&Path, &Path)) -> Vec<(Option<Name>, Option<Name>)> {
    let mut pairs = Vec::with_capacity(left.len().max(right.len()));
    let (mut only_left, mut only_right) = (Vec::new(), Vec::new());
    let (mut left, mut right) = (left.into_iter().peekable(), right.into_iter().peekable());
    loop {
        let order = match (left.peek(), right.peek()) {
            (None, None) => break,
            (Some(_), None) => Order::Less,
            (None, Some(_)) => Order::Greater,
            (Some(l), Some(r)) => l.0.cmp(&r.0),
        };
        match order {
            Order::Less => only_left.extend(left.next()),
            Order::Greater => only_right.extend(right.next().map(Some)),
            Order::Equal => pairs.push((left.next(), right.next())),
        }
    }
    let folded = |name: &OsStr| name.to_string_lossy().to_lowercase().nfc().collect();
    let mut places: HashMap<String, usize> = HashMap::new();
    if !only_left.is_empty() {
        let names = only_right.iter().flatten().enumerate();
        places.extend(names.map(|(i, (name, _))| (folded(name), i)));
    }
    for name in only_left {
        let place = (!places.is_empty()).then(|| places.get(&folded(&name.0)));
        let other = place.flatten().and_then(|&place| {
            let there = &mut only_right[place];
            there.take_if(|there| is_one_name((&name.0, &there.0), folders))
        });
        pairs.push((Some(name), other));
    }
    let rest = only_right.into_iter().flatten();
    pairs.extend(rest.map(|name| (None, Some(name))));
    pairs
}

fn is_one_name((left, right): (&OsStr, &OsStr), folders: (&Path, &Path)) -> bool {
    let is_there = |path: PathBuf| fs::symlink_metadata(path).is_ok();
    is_there(folders.1.join(left)) || is_there(folders.0.join(right))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use tempfile::TempDir;

    use super::*;

    struct Room {
        room: TempDir,
        progress: Progress,
        stop: AtomicBool,
    }

    impl Room {
        fn new() -> Room {
            let room = tempfile::tempdir().unwrap();
            for side in ["l", "r"] {
                fs::create_dir(room.path().join(side)).unwrap();
            }
            Room {
                room,
                progress: Progress::default(),
                stop: AtomicBool::new(false),
            }
        }

        fn path(&self, path: &str) -> PathBuf {
            self.room.path().join(path)
        }

        fn put(&self, path: &str, text: &str, age: u64) {
            let path = self.path(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            let at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_000_000 - age);
            let file = File::options().write(true).open(&path).unwrap();
            file.set_modified(at).unwrap();
        }

        fn compare(&self, contents: bool) -> io::Result<Option<Found>> {
            let comparer = Comparer {
                contents,
                progress: &self.progress,
                stop: &self.stop,
            };
            comparer.compare(&self.path("l"), &self.path("r"))
        }

        fn states(&self, contents: bool) -> Vec<(String, State)> {
            let found = self.compare(contents).unwrap().unwrap();
            assert_eq!(found.left_out, 0);
            let rows = found.rows.into_iter();
            rows.map(|row| {
                let path = row.path().unwrap().to_string_lossy().replace('\\', "/");
                (path, row.state)
            })
            .collect()
        }
    }

    fn told(states: &[(String, State)]) -> Vec<(&str, State)> {
        let states = states.iter();
        states.map(|(path, state)| (&path[..], *state)).collect()
    }

    #[test]
    fn each_file_says_what_differs_and_a_folder_of_one_side_is_one_row() {
        let room = Room::new();
        room.put("l/deep/a/same", "same", 0);
        room.put("r/deep/a/same", "same", 0);
        room.put("l/deep/new", "longer", 0);
        room.put("r/deep/new", "old", 60_000);
        room.put("l/deep/old", "old", 60_000);
        room.put("r/deep/old", "longer", 0);
        room.put("l/other", "one", 0);
        room.put("r/other", "three", 0);
        room.put("l/mixed", "a file", 0);
        room.put("r/mixed/in a folder", "", 0);
        room.put("l/here/x", "", 0);
        room.put("l/here/y", "", 0);
        room.put("r/there", "", 0);
        room.put("r/.DS_Store", "", 0);
        let states = room.states(false);
        let right = [
            ("deep/a/same", State::Same),
            ("deep/new", State::LeftNewer),
            ("deep/old", State::RightNewer),
            ("here", State::LeftOnly),
            ("mixed", State::Differs),
            ("other", State::Differs),
            ("there", State::RightOnly),
        ];
        assert_eq!(told(&states), right);
        assert_eq!(room.progress.files.load(Ordering::Relaxed), 16);
    }

    #[test]
    fn dates_two_seconds_apart_are_the_same_and_contents_say_more_than_dates() {
        let room = Room::new();
        for (name, right, age) in [
            ("close", "text", 2_000),
            ("copied", "text", 9_000),
            ("edited", "next", 0),
            ("far", "next", 2_001),
        ] {
            room.put(&format!("l/{name}"), "text", 0);
            room.put(&format!("r/{name}"), right, age);
        }
        let by_date = [
            ("close", State::Same),
            ("copied", State::LeftNewer),
            ("edited", State::Same),
            ("far", State::LeftNewer),
        ];
        assert_eq!(told(&room.states(false)), by_date);
        let by_contents = [
            ("close", State::Same),
            ("copied", State::Same),
            ("edited", State::Differs),
            ("far", State::LeftNewer),
        ];
        assert_eq!(told(&room.states(true)), by_contents);
        assert_eq!(room.progress.whole.load(Ordering::Relaxed), 16);
    }

    #[test]
    fn long_files_are_read_to_their_end() {
        let room = Room::new();
        let mut text = "x".repeat(CHUNK as usize * 2 + 5);
        room.put("l/long", &text, 0);
        room.put("r/long", &text, 60_000);
        assert_eq!(told(&room.states(true)), [("long", State::Same)]);
        text.pop();
        room.put("r/long", &(text + "y"), 60_000);
        assert_eq!(told(&room.states(true)), [("long", State::LeftNewer)]);
    }

    #[test]
    fn names_in_other_letters_are_one_file_where_the_disk_says_so() {
        let room = Room::new();
        room.put("l/Read Me", "text", 0);
        room.put("r/read me", "text", 0);
        room.put("l/Work/a", "text", 0);
        room.put("r/work/a", "text", 0);
        let folds = room.path("l/READ ME").exists();
        let states = room.states(false);
        if folds {
            let right = [("Read Me", State::Same), ("Work/a", State::Same)];
            assert_eq!(told(&states), right);
        } else {
            assert_eq!(states.len(), 4);
            let one_side = [State::LeftOnly, State::RightOnly];
            assert!(states.iter().all(|(_, state)| one_side.contains(state)));
        }
    }

    #[test]
    fn a_name_that_leads_to_the_file_of_the_other_side_makes_a_pair() {
        let room = Room::new();
        room.put("r/README", "", 0);
        room.put("r/x/other", "", 0);
        let seen = Some(Seen {
            kind: Kind::File,
            size: 0,
            modified: 0,
            inside: 0,
        });
        let name = |name: &str| (OsString::from(name), seen);
        let (l, r) = (room.path("l"), room.path("r"));
        let pairs = |left: &str, right: &str| {
            paired(
                vec![name(left)],
                vec![name(right)],
                (l.as_path(), r.as_path()),
            )
        };
        let two = pairs("cafe", "caf\u{e9}");
        assert_eq!(two.len(), 2);
        room.put("r/Caf\u{e9}", "", 0);
        let one = pairs("Caf\u{e9}", "CAF\u{e9}");
        assert_eq!(one, [(Some(name("Caf\u{e9}")), Some(name("CAF\u{e9}")))]);
        let folders = (room.path("l/Work"), room.path("r/work"));
        fs::create_dir(&folders.0).unwrap();
        fs::create_dir(&folders.1).unwrap();
        room.put("l/Work/new", "", 0);
        let comparer = Comparer {
            contents: false,
            progress: &room.progress,
            stop: &room.stop,
        };
        let pair = Pair {
            left: "Work".into(),
            right: "work".into(),
        };
        let (rows, _) = comparer.compare_pair((&l, &r), &pair, &mut Vec::new());
        assert_eq!(rows[0].beside.as_deref(), Some(Path::new("work/new")));
        let composed = pairs("Caf\u{e9}", "cafe\u{301}");
        assert_eq!(composed.len(), 1);
    }

    #[test]
    fn a_folder_in_the_other_or_a_missing_one_is_not_compared() {
        let room = Room::new();
        room.put("l/in/a", "", 0);
        let comparer = Comparer {
            contents: false,
            progress: &room.progress,
            stop: &room.stop,
        };
        let (l, inside) = (room.path("l"), room.path("l/in"));
        for (left, right) in [(&l, &l), (&l, &inside), (&inside, &l)] {
            assert!(comparer.compare(left, right).is_err());
        }
        assert!(comparer.compare(&l, &room.path("gone")).is_err());
        assert!(comparer.compare(&l, &room.path("l/in/a")).is_err());
    }

    #[test]
    fn the_trash_and_the_system_folders_of_a_disk_are_left_alone() {
        let room = Room::new();
        room.put("l/$RECYCLE.BIN/S-1/$R1", "text", 0);
        room.put("l/System Volume Information/log", "", 0);
        room.put("r/$Recycle.Bin/S-1/$R2", "text", 0);
        room.put("r/.Trash-1000/files/a", "", 0);
        room.put("r/.Trashes/501/a", "", 0);
        room.put("l/deep/lost+found", "", 0);
        room.put("r/deep/b", "", 0);
        room.put("r/.Trashcan", "", 0);
        let right = [
            (".Trashcan", State::RightOnly),
            ("deep/b", State::RightOnly),
            ("deep/lost+found", State::LeftOnly),
        ];
        assert_eq!(told(&room.states(false)), right);
    }

    #[test]
    fn nothing_is_told_when_it_is_stopped() {
        let room = Room::new();
        room.put("l/a", "text", 0);
        room.put("r/a", "text", 0);
        room.stop.store(true, Ordering::Relaxed);
        assert_eq!(room.compare(true).unwrap(), None);
    }

    #[test]
    fn a_change_after_the_comparison_is_seen() {
        let room = Room::new();
        room.put("l/a", "text", 0);
        room.put("l/folder/x", "", 0);
        let found = room.compare(false).unwrap().unwrap();
        let seen: Vec<_> = found.rows.iter().map(|row| row.left.clone()).collect();
        let [Some(file), Some(folder)] = &seen[..] else {
            panic!("{seen:?}");
        };
        let is_as = |path, seen| is_as_seen(&room.path(path), seen).unwrap();
        assert!(is_as("l/a", Some(file.seen)) && is_as("r/a", None));
        assert!(!is_as("l/a", None) && !is_as("r/a", Some(file.seen)));
        room.put("l/folder/.DS_Store", "", 0);
        assert!(is_as("l/folder", Some(folder.seen)));
        room.put("l/folder/x", "", 1);
        assert!(!is_as("l/folder", Some(folder.seen)));
        room.put("l/folder/x", "", 0);
        assert!(is_as("l/folder", Some(folder.seen)));
        room.put("l/folder/y", "", 0);
        assert!(!is_as("l/folder", Some(folder.seen)));
        room.put("l/a", "text", 1);
        assert!(!is_as("l/a", Some(file.seen)));
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{symlink, PermissionsExt};
        use std::os::unix::net::UnixListener;

        use super::*;

        #[test]
        fn links_are_compared_by_where_they_lead_and_not_followed() {
            let room = Room::new();
            room.put("l/a", "text", 0);
            room.put("r/a", "text", 0);
            symlink("a", room.path("l/same")).unwrap();
            symlink("a", room.path("r/same")).unwrap();
            symlink("a", room.path("l/other")).unwrap();
            symlink("b", room.path("r/other")).unwrap();
            symlink("..", room.path("l/round")).unwrap();
            symlink("a", room.path("l/file")).unwrap();
            room.put("r/file", "text", 0);
            let right = [
                ("a", State::Same),
                ("file", State::Differs),
                ("other", State::Differs),
                ("round", State::LeftOnly),
                ("same", State::Same),
            ];
            assert_eq!(told(&room.states(true)), right);
        }

        #[test]
        fn what_cannot_be_read_is_left_out_on_both_sides() {
            let room = Room::new();
            for path in ["l/shut/a", "r/shut/b", "l/odd", "l/secret", "r/secret"] {
                room.put(path, "text", 0);
            }
            room.put("l/longer", "longer", 0);
            room.put("r/longer", "text", 0);
            let _odd = UnixListener::bind(room.path("r/odd")).unwrap();
            let permit = |path, mode| {
                let mode = fs::Permissions::from_mode(mode);
                fs::set_permissions(room.path(path), mode).unwrap();
            };
            permit("r/shut", 0o000);
            permit("r/secret", 0o000);
            permit("r/longer", 0o000);
            let found = room.compare(true).unwrap().unwrap();
            let is_root = room.path("r/shut").read_dir().is_ok();
            permit("r/shut", 0o755);
            if is_root {
                assert_eq!((found.rows.len(), found.left_out), (4, 1));
            } else {
                assert_eq!((found.rows.len(), found.left_out), (0, 4));
            }
        }
    }
}
