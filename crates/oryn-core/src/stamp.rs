use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::tools::checksum::{check, Checked};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stamp {
    pub id: (u64, u64),
    pub size: u64,
    pub modified: i128,
    pub changed: i128,
}

impl Stamp {
    pub fn of(path: &Path) -> io::Result<Stamp> {
        Ok(Stamp::from_checked(&check(path, false)?))
    }

    pub fn of_what_is_read(path: &Path) -> io::Result<Stamp> {
        Ok(Stamp::from_checked(&check(path, true)?))
    }

    pub(crate) fn from_checked(checked: &Checked) -> Stamp {
        let modified = checked.meta.modified().ok();
        let nanos = modified.map(|at| match at.duration_since(UNIX_EPOCH) {
            Ok(since) => since.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        });
        Stamp {
            id: checked.id,
            size: checked.meta.len(),
            modified: nanos.unwrap_or_default(),
            changed: checked.changed,
        }
    }

    pub fn seconds(&self) -> i64 {
        self.modified.div_euclid(1_000_000_000) as i64
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_stamp_tells_a_file_from_another_and_from_itself_after_a_change() {
        let room = tempfile::tempdir().unwrap();
        let [one, two, link] = ["one", "two", "link"].map(|name| room.path().join(name));
        fs::write(&one, "same").unwrap();
        fs::copy(&one, &two).unwrap();
        fs::hard_link(&one, &link).unwrap();
        let before = Stamp::of(&one).unwrap();
        assert_eq!(Stamp::of(&link).unwrap(), before);
        assert_ne!(Stamp::of(&two).unwrap().id, before.id);
        let old = UNIX_EPOCH - Duration::from_millis(1500);
        let file = File::options().write(true).open(&one).unwrap();
        file.set_modified(old).unwrap();
        let after = Stamp::of(&one).unwrap();
        assert_ne!(after, before);
        assert_eq!((after.id, after.seconds()), (before.id, -2));
        assert!(Stamp::of(&room.path().join("gone")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_has_the_stamp_of_the_file_that_is_read_through_it() {
        let room = tempfile::tempdir().unwrap();
        let (file, link) = (room.path().join("file"), room.path().join("link"));
        fs::write(&file, "text").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let right = Stamp::of(&file).unwrap();
        assert_eq!(Stamp::of_what_is_read(&link).unwrap(), right);
        assert_ne!(Stamp::of(&link).unwrap(), right);
    }

    #[test]
    fn an_edit_shows_even_when_the_old_time_is_put_back() {
        let room = tempfile::tempdir().unwrap();
        let file = room.path().join("file");
        fs::write(&file, "twins").unwrap();
        let before = Stamp::of(&file).unwrap();
        let time = file.metadata().unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(&file, "other").unwrap();
        let open = File::options().write(true).open(&file).unwrap();
        open.set_modified(time).unwrap();
        let after = Stamp::of(&file).unwrap();
        assert_eq!((after.size, after.modified), (before.size, before.modified));
        assert_ne!(after, before);
    }
}
