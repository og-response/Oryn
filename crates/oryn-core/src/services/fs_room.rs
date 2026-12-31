use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::fs_size::{device_of, link_id, walk_many, DirSizeSummary, Scan, Tally};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: OsString,
    pub folder: bool,
    pub size: DirSizeSummary,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub items: Vec<Item>,
    pub whole: DirSizeSummary,
}

pub struct Meter<'a> {
    pub stop: &'a AtomicBool,
    pub seen: &'a AtomicU64,
}

impl Meter<'_> {
    pub fn folder(&self, folder: &Path) -> Option<DirSizeSummary> {
        let size = parking_lot::Mutex::new(None);
        self.folders(&[folder.into()], &|_, found| *size.lock() = found);
        size.into_inner()
    }

    pub fn folders(
        &self,
        folders: &[PathBuf],
        done: &(dyn Fn(usize, Option<DirSizeSummary>) + Sync),
    ) {
        let (mut tallies, mut places) = (Vec::new(), Vec::new());
        for (i, folder) in folders.iter().enumerate() {
            match folder.symlink_metadata() {
                Ok(facts) if facts.is_dir() => {
                    tallies.push(Tally::new(folder, Some(device_of(&facts))));
                    places.push(i);
                }
                _ => done(i, None),
            }
        }
        self.walk(&tallies, &|i| {
            let tally = &tallies[i];
            done(
                places[i],
                (!tally.root_unreadable()).then(|| tally.summary()),
            );
        });
    }

    pub fn room(&self, folder: &Path) -> io::Result<Option<Room>> {
        let disk = device_of(&folder.metadata()?);
        let (mut room, mut links, mut below) = (Room::default(), HashSet::new(), Vec::new());
        for entry in folder.read_dir()? {
            if self.stopped() {
                return Ok(None);
            }
            let known = entry.and_then(|entry| Ok((entry.metadata()?, entry)));
            let Ok((facts, entry)) = known else {
                room.whole.incomplete = true;
                continue;
            };
            if facts.is_symlink() {
                continue;
            }
            let folder = facts.is_dir();
            let mut size = DirSizeSummary::default();
            if !folder {
                (size.bytes, size.files) = (facts.len(), 1);
                self.seen.fetch_add(1, Ordering::Relaxed);
                if link_id(&facts).is_none_or(|id| links.insert(id)) {
                    room.whole.bytes += facts.len();
                }
            } else if device_of(&facts) == disk {
                below.push((room.items.len(), entry.path()));
            } else {
                size.elsewhere = true;
            }
            let name = entry.file_name();
            room.items.push(Item { name, folder, size });
        }
        let tallies = below.iter().map(|(_, path)| Tally::new(path, Some(disk)));
        let tallies: Vec<Tally> = tallies.collect();
        self.walk(&tallies, &|_| {});
        if self.stopped() {
            return Ok(None);
        }
        for ((i, _), tally) in below.iter().zip(tallies) {
            let size = tally.summary();
            room.items[*i].size = size;
            room.whole.bytes += size.bytes;
            for (id, bytes) in tally.into_links() {
                if !links.insert(id) {
                    room.whole.bytes -= bytes;
                }
            }
        }
        for Item { folder, size, .. } in &room.items {
            room.whole.files += size.files;
            room.whole.dirs += size.dirs + u64::from(*folder);
            room.whole.incomplete |= size.incomplete;
            room.whole.elsewhere |= size.elsewhere;
        }
        let order = |a: &Item, b: &Item| {
            let by_size = b.size.bytes.cmp(&a.size.bytes);
            by_size.then_with(|| a.name.cmp(&b.name))
        };
        room.items.sort_unstable_by(order);
        Ok(Some(room))
    }

    fn walk(&self, tallies: &[Tally], done: &(dyn Fn(usize) + Sync)) {
        let scan = Scan {
            cancelled: &|| self.stopped(),
            once: true,
            seen: Some(self.seen),
            done,
        };
        walk_many(tallies, &scan);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use parking_lot::Mutex;

    use super::*;

    fn tree() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (name, size) in [
            ("big/deep/a", 700),
            ("big/b", 200),
            ("small/c", 5),
            ("d", 60),
        ] {
            let path = t.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0; size]).unwrap();
        }
        t
    }

    fn room(folder: &Path) -> Room {
        let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
        let meter = Meter {
            stop: &stop,
            seen: &seen,
        };
        let room = meter.room(folder).unwrap().unwrap();
        assert_eq!(seen.into_inner(), room.whole.files);
        room
    }

    fn sizes(room: &Room) -> Vec<(&str, u64)> {
        let items = room.items.iter();
        let items = items.map(|item| (item.name.to_str().unwrap(), item.size.bytes));
        items.collect()
    }

    fn each(folders: &[PathBuf], stop: bool) -> Vec<(usize, Option<DirSizeSummary>)> {
        let (stop, seen, told) = (
            AtomicBool::new(stop),
            AtomicU64::new(0),
            Mutex::new(Vec::new()),
        );
        let meter = Meter {
            stop: &stop,
            seen: &seen,
        };
        meter.folders(folders, &|i, size| told.lock().push((i, size)));
        let mut told = told.into_inner();
        told.sort_by_key(|(i, _)| *i);
        told
    }

    #[test]
    fn what_takes_the_most_room_comes_first() {
        let t = tree();
        let found = room(t.path());
        assert_eq!(sizes(&found), [("big", 900), ("d", 60), ("small", 5)]);
        let whole = found.whole;
        assert_eq!((whole.bytes, whole.files, whole.dirs), (965, 4, 3));
        assert!(!whole.incomplete && !whole.elsewhere);
        assert!(found.items[0].folder && !found.items[1].folder);
        assert_eq!(
            sizes(&room(&t.path().join("big"))),
            [("deep", 700), ("b", 200)]
        );
    }

    #[test]
    fn an_empty_folder_has_nothing_and_one_that_is_gone_says_so() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(room(t.path()), Room::default());
        let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
        let meter = Meter {
            stop: &stop,
            seen: &seen,
        };
        assert!(meter.room(&t.path().join("gone")).is_err());
        assert_eq!(meter.folder(&t.path().join("gone")), None);
        assert_eq!(meter.folder(t.path()), Some(DirSizeSummary::default()));
    }

    #[test]
    fn each_folder_is_told_when_it_is_counted_and_a_file_has_no_size_there() {
        let t = tree();
        let folders = ["big", "d", "small", "gone"].map(|name| t.path().join(name));
        let told = each(&folders, false).into_iter();
        let told: Vec<_> = told.map(|(i, size)| (i, size.map(|s| s.bytes))).collect();
        assert_eq!(told, [(0, Some(900)), (1, None), (2, Some(5)), (3, None)]);
    }

    #[test]
    fn nothing_is_told_of_what_was_stopped() {
        let t = tree();
        assert!(each(&[t.path().into()], true).is_empty());
        let (stop, seen) = (AtomicBool::new(true), AtomicU64::new(0));
        let meter = Meter {
            stop: &stop,
            seen: &seen,
        };
        assert_eq!(meter.room(t.path()).unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_with_two_names_takes_its_room_once() {
        let t = tree();
        let at = |name: &str| t.path().join(name);
        fs::hard_link(at("big/b"), at("big/deep/again")).unwrap();
        fs::hard_link(at("big/b"), at("small/again")).unwrap();
        fs::hard_link(at("big/b"), at("again")).unwrap();
        let found = room(t.path());
        let right = [("big", 900), ("small", 205), ("again", 200), ("d", 60)];
        assert_eq!(sizes(&found), right);
        assert_eq!((found.whole.bytes, found.whole.files), (965, 7));
        assert_eq!(each(&[at("big")], false)[0].1.unwrap().bytes, 900);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_leads_nowhere() {
        let t = tree();
        std::os::unix::fs::symlink(t.path().join("big"), t.path().join("link")).unwrap();
        assert_eq!(room(t.path()).items.len(), 3);
        assert_eq!(each(&[t.path().join("link")], false), [(0, None)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_is_told() {
        use std::os::unix::fs::PermissionsExt;
        let t = tree();
        let deep = t.path().join("big/deep");
        let permit = |mode| fs::set_permissions(&deep, fs::Permissions::from_mode(mode)).unwrap();
        permit(0o000);
        let locked = fs::read_dir(&deep).is_err();
        let (found, told) = (room(t.path()), each(std::slice::from_ref(&deep), false));
        permit(0o755);
        if locked {
            assert_eq!(sizes(&found), [("big", 200), ("d", 60), ("small", 5)]);
            assert!(found.items[0].size.incomplete && found.whole.incomplete);
            assert_eq!(told, [(0, None)]);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn another_disk_in_the_folder_is_told_and_not_counted() {
        let found = room(Path::new("/dev"));
        let pts = found.items.iter().find(|item| item.name == "pts").unwrap();
        assert_eq!((pts.size.bytes, pts.size.elsewhere), (0, true));
        assert!(found.whole.elsewhere);
        let own = each(&["/dev/pts".into()], false)[0].1.unwrap();
        assert!(!own.elsewhere && own.files > 0);
    }
}
