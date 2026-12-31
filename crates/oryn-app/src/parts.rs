use std::path::{Path, PathBuf};

use oryn_core::plain_error::plain_error;
use oryn_core::services::origin::{OriginMark, hand_down};
use oryn_core::split_join::{self, Failure, MOST_PARTS};
use oryn_ui::host::{Joined, Parts, Step};
use oryn_words::{number, tr};

pub struct DiskParts<M> {
    marks: M,
}

impl<M> DiskParts<M> {
    pub fn new(marks: M) -> DiskParts<M> {
        DiskParts { marks }
    }
}

impl<M: OriginMark + Send + Sync> Parts for DiskParts<M> {
    fn split(
        &self,
        file: &Path,
        size: u64,
        to: &Path,
        step: &mut Step,
    ) -> Result<Vec<PathBuf>, String> {
        let names = split_join::split(file, size, to, step).map_err(words)?;
        hand_down(&self.marks, file, to);
        Ok(names.into_iter().map(PathBuf::from).collect())
    }

    fn weigh(&self, first: &Path) -> u64 {
        split_join::len_of_parts(first).unwrap_or_default()
    }

    fn join(&self, first: &Path, to: &Path, step: &mut Step) -> Result<Joined, String> {
        let joined = split_join::join(first, to, step).map_err(words)?;
        hand_down(&self.marks, first, to);
        Ok(Joined {
            parts: joined.parts,
            checked: joined.checked,
        })
    }
}

fn words(failure: Failure) -> String {
    match failure {
        Failure::Stopped => tr!("It was stopped").into(),
        Failure::NoSize => tr!("A part needs at least 1 byte.").into(),
        Failure::TooMany => tr!(
            "At most {most} parts can be made. Choose a larger size.",
            most = number(MOST_PARTS as usize),
        ),
        Failure::NotFirst => tr!("Select the first part, the one whose name ends in .001").into(),
        Failure::Changed => tr!("The file changed meanwhile").into(),
        Failure::Taken(name) => tr!("“{name}” is there already", name = name.to_string_lossy()),
        Failure::Missing(name) => tr!("“{name}” is missing", name = name.to_string_lossy()),
        Failure::Damaged { list } => tr!(
            "The result does not match “{name}”. A part may be damaged or missing",
            name = list.to_string_lossy(),
        ),
        Failure::Unlisted { list } => tr!(
            "“{name}” does not list the file",
            name = list.to_string_lossy(),
        ),
        Failure::BadList { list, error } => tr!(
            "“{name}” cannot be read. {why}",
            name = list.to_string_lossy(),
            why = plain_error(&error.to_string()),
        ),
        Failure::Io(error) => plain_error(&error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs::{self, Metadata};
    use std::io;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Marks(Mutex<Vec<PathBuf>>);

    impl OriginMark for Marks {
        fn read(&self, _: &Path) -> Option<Vec<u8>> {
            Some(b"web".into())
        }

        fn write(&self, path: &Path, _: &Metadata, _: &[u8]) -> io::Result<()> {
            self.0.lock().unwrap().push(path.into());
            Ok(())
        }
    }

    #[test]
    fn a_file_goes_there_and_back_and_keeps_the_mark_of_where_it_came_from() {
        let room = tempfile::tempdir().unwrap();
        let at = |name: &str| room.path().join(name);
        fs::write(at("a.bin"), [7; 2500]).unwrap();
        fs::create_dir(at("to")).unwrap();
        let parts = DiskParts::new(Marks::default());
        let seen = Cell::new(0);
        let mut step = |bytes| {
            seen.set(seen.get() + bytes);
            true
        };
        let names = parts.split(&at("a.bin"), 1000, &at("to"), &mut step);
        let right = ["a.bin.001", "a.bin.002", "a.bin.003", "a.bin.sha256"];
        assert_eq!(names, Ok(right.map(PathBuf::from).into()));
        let first = at("to/a.bin.001");
        assert_eq!((parts.weigh(&first), seen.get()), (2500, 2500));
        let joined = parts.join(&first, &at("back"), &mut step).unwrap();
        assert_eq!((joined.parts, joined.checked), (3, true));
        assert_eq!(fs::read(at("back")).unwrap(), [7; 2500]);
        let marked = parts.marks.0.lock().unwrap();
        assert!(marked.contains(&first) && marked.contains(&at("back")));
        assert_eq!(parts.weigh(&at("none.001")), 0);
    }

    #[test]
    fn every_failure_has_its_words() {
        let list = || "a.sha256".into();
        let error = || io::Error::from(io::ErrorKind::StorageFull);
        for (failure, right) in [
            (Failure::Stopped, "stopped"),
            (Failure::NoSize, "1 byte"),
            (Failure::TooMany, "9,999"),
            (Failure::NotFirst, ".001"),
            (Failure::Changed, "changed"),
            (Failure::Taken("a.001".into()), "“a.001” is there already"),
            (Failure::Missing("a.002".into()), "“a.002” is missing"),
            (Failure::Damaged { list: list() }, "match “a.sha256”"),
            (Failure::Unlisted { list: list() }, "“a.sha256” does not"),
            (
                Failure::BadList {
                    list: list(),
                    error: error(),
                },
                "“a.sha256” cannot be read. ",
            ),
            (Failure::Io(error()), "space"),
        ] {
            let words = words(failure);
            assert!(words.contains(right), "{words}");
        }
    }
}
