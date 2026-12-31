use crate::json_store;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tags {
    #[serde(flatten)]
    map: BTreeMap<String, Vec<String>>,
}

/// Waits until no other Oryn changes the tags in `file`, and has the others wait until the returned
/// file is dropped. On Windows a file seems to be gone for a moment while another takes its place.
fn wait_for_turn(file: &Path) -> io::Result<File> {
    file.parent().map(fs::create_dir_all).transpose()?;
    let turn = file.with_extension("json.lock");
    let turn = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(turn)?;
    match turn.lock() {
        Err(error) if !has_no_locks(&error) => Err(error),
        _ => Ok(turn),
    }
}

/// What the system says of a disk without locks, as some over the network are, where Rust has no
/// kind of error for it. Tags are kept there all the same.
#[cfg(windows)]
const NO_LOCKS: [i32; 2] = [
    windows::Win32::Foundation::ERROR_INVALID_FUNCTION.0 as i32,
    windows::Win32::Foundation::ERROR_NOT_SUPPORTED.0 as i32,
];
#[cfg(unix)]
const NO_LOCKS: [i32; 2] = [libc::ENOTSUP, libc::ENOLCK];

fn has_no_locks(error: &io::Error) -> bool {
    let code = error.raw_os_error();
    error.kind() == ErrorKind::Unsupported || code.is_some_and(|code| NO_LOCKS.contains(&code))
}

fn key(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Tags {
    pub fn path() -> Option<PathBuf> {
        crate::services::fs_config::data_dir()
            .ok()
            .map(|d| d.join("tags.json"))
    }

    pub fn load_from(path: &Path) -> Self {
        json_store::load::<Self>(path, |_| true).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        json_store::save(path, self)
    }

    /// Changes the tags in `file` as they are there now, so that it keeps what another Oryn has
    /// changed since. A file that cannot be read stays as it is, and one that is damaged is put
    /// aside.
    pub fn change<T>(file: &Path, change: impl FnOnce(&mut Self) -> T) -> io::Result<(Self, T)> {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let _one_at_a_time = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let _turn = wait_for_turn(file)?;
        let mut tags = json_store::read::<Self>(file, |_| true)?.unwrap_or_default();
        let before = tags.clone();
        let done = change(&mut tags);
        if tags != before {
            tags.save_to(file)?;
        }
        Ok((tags, done))
    }

    pub fn load() -> Self {
        Self::path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = self.save_to(&p);
        }
    }

    pub fn of(&self, p: &Path) -> &[String] {
        self.map.get(&key(p)).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn has(&self, p: &Path, color: &str) -> bool {
        self.of(p).iter().any(|c| c == color)
    }

    pub fn toggle(&mut self, paths: &[PathBuf], color: &str) -> bool {
        let on = !paths.iter().all(|p| self.has(p, color));
        self.set(paths, color, on);
        on
    }

    /// Gives the files this tag, or takes it away.
    pub fn set(&mut self, paths: &[PathBuf], color: &str, on: bool) {
        for p in paths {
            if self.has(p, color) == on {
                continue;
            }
            let k = key(p);
            let list = self.map.entry(k.clone()).or_default();
            list.retain(|c| c != color);
            if on {
                list.push(color.to_string());
            }
            if list.is_empty() {
                self.map.remove(&k);
            }
        }
    }

    /// Every file that has tags, by its path, with their names.
    pub fn files(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.map.iter().map(|(path, tags)| (&path[..], &tags[..]))
    }

    pub fn tagged(&self, color: &str) -> Vec<PathBuf> {
        self.map
            .iter()
            .filter(|(_, v)| v.iter().any(|c| c == color))
            .map(|(k, _)| PathBuf::from(k))
            .filter(|p| p.exists())
            .collect()
    }

    pub fn rename_tag(&mut self, old: &str, new: &str) {
        for list in self.map.values_mut() {
            if list.iter().any(|c| c == old) {
                let mut renamed: Vec<String> = Vec::with_capacity(list.len());
                for c in list.drain(..) {
                    let c = if c == old { new.to_string() } else { c };
                    if !renamed.contains(&c) {
                        renamed.push(c);
                    }
                }
                *list = renamed;
            }
        }
    }

    pub fn remove_tag(&mut self, name: &str) {
        for list in self.map.values_mut() {
            list.retain(|c| c != name);
        }
        self.map.retain(|_, v| !v.is_empty());
    }

    /// Carries the tags of files that moved, all at the same time, and of what is in them. Returns
    /// those of the files that they took the place of.
    pub fn moved(&mut self, pairs: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, Vec<String>)> {
        let (mut carried, mut replaced) = (Vec::new(), Vec::new());
        for (from, to) in pairs {
            let prefix = key(from);
            for k in self.within(&prefix) {
                let moved = format!("{}{}", key(to), &k[prefix.len()..]);
                carried.extend(self.map.remove(&k).map(|v| (moved, v)));
            }
        }
        for (_, to) in pairs {
            for k in self.within(&key(to)) {
                replaced.extend(self.map.remove(&k).map(|v| (PathBuf::from(k), v)));
            }
        }
        self.map.extend(carried);
        replaced
    }

    /// Gives files that came back the tags that [`Tags::moved`] took from them.
    pub fn give_back(&mut self, replaced: &[(PathBuf, Vec<String>)]) {
        for (path, tags) in replaced {
            for tag in tags {
                self.set(std::slice::from_ref(path), tag, true);
            }
        }
    }

    fn within(&self, prefix: &str) -> Vec<String> {
        let exact = self.map.get_key_value(prefix).map(|(k, _)| k.clone());
        let below = ['/', '\\'].into_iter().flat_map(|sep| {
            let start = format!("{prefix}{sep}");
            self.map
                .range(start.clone()..)
                .take_while(move |(k, _)| k.starts_with(&start))
                .map(|(k, _)| k.clone())
        });
        exact.into_iter().chain(below).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_lists_and_persists() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        fs::write(&a, "").unwrap();
        fs::write(&b, "").unwrap();
        let mut t = Tags::default();
        assert!(t.toggle(std::slice::from_ref(&a), "Blue"));
        assert!(t.toggle(&[a.clone(), b.clone()], "Red"));
        assert_eq!(t.of(&a), ["Blue", "Red"]);
        assert!(!t.toggle(std::slice::from_ref(&a), "Blue"));
        assert_eq!(t.tagged("Red").len(), 2);
        assert!(!t.toggle(&[a.clone(), b.clone()], "Red"));
        assert!(t.of(&b).is_empty());
        t.toggle(std::slice::from_ref(&a), "Green");
        let file = tmp.path().join("cfg/tags.json");
        t.save_to(&file).unwrap();
        assert_eq!(Tags::load_from(&file), t);
        t.moved(&[(a.clone(), tmp.path().join("c"))]);
        assert!(t.of(&a).is_empty());
        assert_eq!(t.of(&tmp.path().join("c")), ["Green"]);
    }

    #[test]
    fn a_tag_is_given_to_the_files_without_it_and_taken_from_those_with_it() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        let both = [a.clone(), b.clone()];
        let mut t = Tags::default();
        t.set(std::slice::from_ref(&a), "Red", true);
        t.set(&both, "Blue", true);
        t.set(&both, "Red", true);
        assert_eq!(t.of(&a), ["Red", "Blue"], "it stays where it was");
        assert_eq!(t.of(&b), ["Blue", "Red"]);
        t.set(&both, "Red", false);
        t.set(&both, "Red", false);
        t.set(std::slice::from_ref(&b), "Blue", false);
        let kept: Vec<_> = t.files().collect();
        let blue = ["Blue".to_string()];
        assert_eq!(kept, [("/a", &blue[..])], "one without a tag is not kept");
    }

    #[test]
    fn a_change_keeps_the_tags_that_another_window_gave_meanwhile() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("cfg/tags.json");
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        let give = |path: &PathBuf, tag| {
            let paths = std::slice::from_ref(path);
            Tags::change(&file, |t| t.set(paths, tag, true)).unwrap().0
        };
        give(&a, "Red");
        let now = give(&b, "Blue");
        assert_eq!(
            (now.of(&a), now.of(&b)),
            (&["Red".into()][..], &["Blue".into()][..])
        );
        assert_eq!(Tags::load_from(&file), now);
    }

    #[test]
    fn changes_at_the_same_time_are_all_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tags.json");
        std::thread::scope(|scope| {
            for i in 0..8 {
                let file = &file;
                scope.spawn(move || {
                    for j in 0..20 {
                        let path = [PathBuf::from(format!("/{i}/{j}"))];
                        Tags::change(file, |t| t.set(&path, "Red", true)).unwrap();
                    }
                });
            }
        });
        assert_eq!(Tags::load_from(&file).map.len(), 160);
    }

    #[test]
    fn only_a_disk_without_locks_keeps_tags_without_one() {
        for code in NO_LOCKS {
            assert!(has_no_locks(&io::Error::from_raw_os_error(code)));
        }
        assert!(has_no_locks(&ErrorKind::Unsupported.into()));
        assert!(!has_no_locks(&ErrorKind::PermissionDenied.into()));
        assert!(!has_no_locks(&ErrorKind::Interrupted.into()));
    }

    #[test]
    fn a_change_of_nothing_writes_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tags.json");
        Tags::change(&file, |t| t.set(&["/a".into()], "Red", false)).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn tags_that_cannot_be_read_or_written_are_told_and_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let give = |file: &Path| Tags::change(file, |t| t.set(&["/a".into()], "Red", true));
        fs::write(tmp.path().join("file"), "").unwrap();
        assert!(give(&tmp.path().join("file").join("tags.json")).is_err());
        let folder = tmp.path().join("tags.json");
        fs::create_dir(&folder).unwrap();
        assert!(give(&folder).is_err());
        assert!(folder.is_dir(), "what is there is not put aside");
    }

    #[test]
    fn a_change_takes_the_place_of_a_damaged_file_only_when_that_is_put_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, bad) = (
            tmp.path().join("tags.json"),
            tmp.path().join("tags.json.bad"),
        );
        let give = || Tags::change(&file, |t| t.set(&["/a".into()], "Red", true));
        fs::write(&file, r#"{"/b": ["Blue"]"#).unwrap();
        fs::create_dir(&bad).unwrap();
        assert!(give().is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"/b": ["Blue"]"#);
        fs::remove_dir(&bad).unwrap();
        assert_eq!(give().unwrap().0.files().count(), 1);
        assert_eq!(fs::read_to_string(&bad).unwrap(), r#"{"/b": ["Blue"]"#);
    }

    #[test]
    fn a_swap_trades_the_tags_of_the_two_names() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        let mut t = Tags::default();
        t.toggle(std::slice::from_ref(&a), "Red");
        t.toggle(std::slice::from_ref(&b), "Blue");
        t.moved(&[(a.clone(), b.clone()), (b.clone(), a.clone())]);
        assert_eq!(t.of(&a), ["Blue"]);
        assert_eq!(t.of(&b), ["Red"]);
    }

    #[test]
    fn a_folder_move_carries_the_tags_below_it_and_a_stale_tag_at_the_new_name_goes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("dir");
        let moved = tmp.path().join("moved");
        let old_file = tmp.path().join("old.txt");
        let mut t = Tags::default();
        t.toggle(std::slice::from_ref(&dir.join("x.txt")), "Green");
        t.toggle(std::slice::from_ref(&moved.join("x.txt")), "Red");
        t.moved(&[(dir.clone(), moved.clone())]);
        assert_eq!(t.of(&moved.join("x.txt")), ["Green"]);
        assert!(t.of(&dir.join("x.txt")).is_empty());
        t.toggle(std::slice::from_ref(&old_file), "Blue");
        t.moved(&[(tmp.path().join("gone.txt"), old_file.clone())]);
        assert!(t.of(&old_file).is_empty());
    }

    #[test]
    fn what_a_moved_file_took_the_place_of_gets_its_tags_back() {
        let at = |path: &str| [PathBuf::from(path)];
        let mut t = Tags::default();
        t.set(&at("/a/x"), "Red", true);
        t.set(&at("/b/x"), "Blue", true);
        t.set(&at("/b/x/in"), "Green", true);
        let before = t.clone();
        let there = (PathBuf::from("/a/x"), PathBuf::from("/b/x"));
        let back = (there.1.clone(), there.0.clone());
        let replaced = t.moved(&[there]);
        assert_eq!(t.of(Path::new("/b/x")), ["Red"]);
        assert_eq!(replaced.len(), 2);
        assert!(t.moved(&[back]).is_empty());
        t.give_back(&replaced);
        assert_eq!(t, before);
    }

    #[test]
    fn a_move_carries_only_the_name_and_what_is_below_it_not_names_that_start_alike() {
        let mut t = Tags::default();
        for (path, color) in [
            ("/d/a", "1"),
            ("/d/a/x", "2"),
            ("/d/a\\y", "3"),
            ("/d/a.txt", "4"),
            ("/d/ab", "5"),
            ("/d/a-b/z", "6"),
            ("/e/a", "7"),
            ("/e/a/old", "8"),
            ("/e/ab", "9"),
        ] {
            t.toggle(&[PathBuf::from(path)], color);
        }
        t.moved(&[(PathBuf::from("/d/a"), PathBuf::from("/e/a"))]);
        let all: Vec<(&str, &str)> = t
            .map
            .iter()
            .map(|(k, v)| (k.as_str(), v[0].as_str()))
            .collect();
        assert_eq!(
            all,
            [
                ("/d/a-b/z", "6"),
                ("/d/a.txt", "4"),
                ("/d/ab", "5"),
                ("/e/a", "1"),
                ("/e/a/x", "2"),
                ("/e/a\\y", "3"),
                ("/e/ab", "9"),
            ]
        );
    }

    #[test]
    fn a_move_of_many_files_among_many_tags_carries_each_tag() {
        let mut t = Tags::default();
        let olds: Vec<PathBuf> = (0..3000)
            .map(|i| PathBuf::from(format!("/a/f{i}")))
            .collect();
        for (i, old) in olds.iter().enumerate() {
            t.toggle(std::slice::from_ref(old), &format!("c{}", i % 7));
        }
        let pairs: Vec<(PathBuf, PathBuf)> = olds
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 2 == 0)
            .map(|(i, old)| (old.clone(), PathBuf::from(format!("/b/f{i}"))))
            .collect();
        t.moved(&pairs);
        for (i, old) in olds.iter().enumerate() {
            let color = format!("c{}", i % 7);
            let new = PathBuf::from(format!("/b/f{i}"));
            match i % 2 {
                0 => assert_eq!((t.of(old), t.of(&new)), (&[][..], &[color][..])),
                _ => assert_eq!((t.of(old), t.of(&new)), (&[color][..], &[][..])),
            }
        }
    }

    #[test]
    fn renames_a_tag_without_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        fs::write(&a, "").unwrap();
        fs::write(&b, "").unwrap();
        let mut t = Tags::default();
        t.toggle(&[a.clone(), b.clone()], "Red");
        t.toggle(std::slice::from_ref(&b), "Blue");
        t.toggle(std::slice::from_ref(&a), "Urgent");
        t.rename_tag("Red", "Urgent");
        assert_eq!(t.of(&a), ["Urgent"]);
        assert_eq!(t.of(&b), ["Urgent", "Blue"]);
        assert!(t.tagged("Red").is_empty());
    }

    #[test]
    fn removing_a_tag_drops_it_everywhere() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        fs::write(&a, "").unwrap();
        fs::write(&b, "").unwrap();
        let mut t = Tags::default();
        t.toggle(&[a.clone(), b.clone()], "Red");
        t.toggle(std::slice::from_ref(&b), "Blue");
        t.remove_tag("Red");
        assert_eq!(t.of(&b), ["Blue"]);
        assert!(t.of(&a).is_empty());
        assert!(t.tagged("Red").is_empty());
        t.remove_tag("Blue");
        assert_eq!(t, Tags::default());
    }

    #[test]
    fn a_missing_tags_file_gives_no_tags_and_no_bad_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tags.json");
        assert_eq!(Tags::load_from(&file), Tags::default());
        assert!(!tmp.path().join("tags.json.bad").exists());
    }

    #[test]
    fn damaged_tags_are_kept_as_bad_and_give_no_tags() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tags.json");
        let bad = tmp.path().join("tags.json.bad");
        fs::write(&file, "{ not json").unwrap();
        assert_eq!(Tags::load_from(&file), Tags::default());
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
    }

    #[test]
    fn non_utf8_tags_are_kept_as_bad_and_give_no_tags() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tags.json");
        let bad = tmp.path().join("tags.json.bad");
        let old = [0xff, 0xfe, b'{', b'}'];
        fs::write(&file, old).unwrap();
        assert_eq!(Tags::load_from(&file), Tags::default());
        assert!(!file.exists());
        assert_eq!(fs::read(&bad).unwrap(), old);
    }

    #[test]
    fn a_later_save_does_not_change_the_bad_tags_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tags.json");
        let bad = tmp.path().join("tags.json.bad");
        let a = tmp.path().join("a");
        fs::write(&file, "{ not json").unwrap();
        let mut t = Tags::load_from(&file);
        t.toggle(std::slice::from_ref(&a), "Red");
        t.save_to(&file).unwrap();
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
        assert_eq!(Tags::load_from(&file), t);
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
    }

    #[test]
    fn empty_and_wrongly_shaped_tags_are_kept_as_bad() {
        for old in ["", "[1, 2]"] {
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join("tags.json");
            fs::write(&file, old).unwrap();
            assert_eq!(Tags::load_from(&file), Tags::default());
            assert_eq!(
                fs::read_to_string(tmp.path().join("tags.json.bad")).unwrap(),
                old
            );
        }
    }

    #[test]
    fn renaming_a_tag_leaves_files_without_it_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        fs::write(&a, "").unwrap();
        fs::write(&b, "").unwrap();
        let mut t = Tags::default();
        t.toggle(std::slice::from_ref(&a), "Red");
        t.toggle(std::slice::from_ref(&b), "Blue");
        t.rename_tag("Red", "Urgent");
        assert_eq!(t.of(&a), ["Urgent"]);
        assert_eq!(t.of(&b), ["Blue"]);
    }
}
