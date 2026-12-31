use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use oryn_core::text_file::{self, TextFile};
use oryn_ui::{Draft, Saved};

use crate::read::{TEXT, here};

struct Kept(Mutex<TextFile>);

pub fn open(path: &Path) -> Result<(Arc<dyn Draft>, String), String> {
    here(path, path.symlink_metadata())?;
    here(path, path.metadata())?;
    let (file, text) = TextFile::open(path, TEXT as u64)?;
    Ok((Arc::new(Kept(Mutex::new(file))), text))
}

impl Draft for Kept {
    fn save(&self, text: &str, over: bool) -> Result<Saved, String> {
        let mut file = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(match file.save(text, over)? {
            text_file::Saved::Kept => Saved::Kept,
            text_file::Saved::Changed => Saved::Changed,
            text_file::Saved::Gone => Saved::Gone,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use oryn_core::cloud::{CloudState, simulate};

    use super::*;

    #[test]
    fn a_text_is_opened_and_saved() {
        let room = tempfile::tempdir().unwrap();
        let path = room.path().join("a.txt");
        fs::write(&path, "one\r\n").unwrap();
        let (draft, text) = open(&path).unwrap();
        assert_eq!(text, "one\n");
        assert_eq!(draft.save("two\n", false), Ok(Saved::Kept));
        assert_eq!(fs::read(&path).unwrap(), b"two\r\n");
        fs::write(&path, "other").unwrap();
        assert_eq!(draft.save("three\n", false), Ok(Saved::Changed));
        fs::remove_file(&path).unwrap();
        assert_eq!(draft.save("three\n", false), Ok(Saved::Gone));
        assert_eq!(draft.save("three\n", true), Ok(Saved::Kept));
    }

    #[test]
    fn a_file_that_is_only_in_the_cloud_is_not_opened() {
        let room = tempfile::tempdir().unwrap();
        let path = room.path().join("a.txt");
        fs::write(&path, "far away").unwrap();
        simulate(&path, Some(CloudState::Placeholder));
        let why = open(&path).err().unwrap();
        simulate(&path, None);
        assert!(why.contains("only in the cloud"), "{why}");
    }
}
