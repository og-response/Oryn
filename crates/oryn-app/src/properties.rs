//! What Properties shows of files.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use oryn_core::links::link_target;
use oryn_core::plain_error::plain_error;
use oryn_core::services::fs_size::folder_size;
use oryn_ui::Traits;
use oryn_ui::host::Tell;

/// Tells what is known at once, and then again after each folder that is counted.
pub fn examine(files: &[PathBuf], stop: &AtomicBool, tell: &mut Tell) {
    let (mut traits, mut folders, mut trouble) = (Traits::default(), Vec::new(), None);
    for file in files {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match file.symlink_metadata() {
            Ok(facts) if facts.is_dir() => folders.push(file),
            Ok(facts) if facts.is_file() => traits.size += facts.len(),
            Ok(_) => {}
            Err(error) => {
                trouble.get_or_insert(error);
            }
        }
    }
    traits.partial = trouble.is_some();
    if let [file] = files {
        if let Some(error) = trouble {
            return tell(Err(plain_error(&error.to_string())));
        }
        traits.created = created(file).ok();
        traits.link = link_target(file).map(|(target, there)| {
            let missing = if there { "" } else { " (missing)" };
            format!("{}{missing}", target.display())
        });
    }
    let mut left = folders.len();
    traits.counting = left > 0;
    tell(Ok(traits.clone()));
    for folder in folders {
        match folder_size(folder, stop) {
            _ if stop.load(Ordering::Relaxed) => return,
            Some(found) => {
                traits.size += found.bytes;
                traits.files += found.files;
                traits.folders += found.dirs;
                traits.partial |= found.incomplete;
                traits.elsewhere |= found.elsewhere;
            }
            None => traits.partial = true,
        }
        left -= 1;
        traits.counting = left > 0;
        tell(Ok(traits.clone()));
    }
}

/// When the file was made, in seconds since 1970. Not every disk keeps it.
fn created(file: &Path) -> io::Result<i64> {
    let made = file.symlink_metadata()?.created()?;
    let since = made.duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    Ok(since.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that is told of the files, until `stop_after` of it.
    fn told(files: &[PathBuf], stop_after: usize) -> Vec<Result<Traits, String>> {
        let (stop, mut told) = (AtomicBool::new(stop_after == 0), Vec::new());
        examine(files, &stop, &mut |found| {
            told.push(found);
            stop.store(told.len() >= stop_after, Ordering::Relaxed);
        });
        told
    }

    /// The last thing that is told, but for the time.
    fn found(files: &[PathBuf]) -> Traits {
        let last = told(files, usize::MAX).pop().expect("an answer");
        Traits {
            created: None,
            ..last.expect("they are there")
        }
    }

    /// A folder with two folders of files in it, and a file.
    fn room() -> (tempfile::TempDir, [PathBuf; 3]) {
        let room = tempfile::tempdir().expect("a folder");
        let [one, two, file] = ["one", "two", "file"].map(|name| room.path().join(name));
        std::fs::create_dir_all(one.join("deep")).expect("a folder");
        std::fs::create_dir(&two).expect("a folder");
        for (path, size) in [
            (one.join("a"), 10),
            (one.join("deep").join("b"), 200),
            (two.join("c"), 3000),
            (file.clone(), 40000),
        ] {
            std::fs::write(path, vec![0; size]).expect("a file");
        }
        (room, [one, two, file])
    }

    #[test]
    fn a_file_has_its_size_and_the_time_it_was_made() {
        let (_room, [_, _, file]) = room();
        let mut told = told(std::slice::from_ref(&file), usize::MAX);
        let traits = told.remove(0).expect("the file is there");
        assert!(told.is_empty(), "there is no more to tell");
        assert_eq!((traits.size, traits.counting), (40000, false));
        let made = file.metadata().unwrap().created().ok();
        let made = made.map(|at| at.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64);
        assert_eq!(traits.created, made);
    }

    #[test]
    fn the_folders_are_told_one_after_the_other() {
        let (_room, files) = room();
        let told = told(&files, usize::MAX).into_iter().map(Result::unwrap);
        let told: Vec<_> = told
            .map(|t| (t.size, t.files, t.folders, t.counting))
            .collect();
        let right = [
            (40000, 0, 0, true),
            (40210, 2, 1, true),
            (43210, 3, 1, false),
        ];
        assert_eq!(told, right);
    }

    #[test]
    fn nothing_is_told_once_the_dialog_is_gone() {
        let (_room, files) = room();
        assert!(told(&files, 0).is_empty());
        assert_eq!(told(&files, 1).len(), 1);
        assert_eq!(told(&files, 2).len(), 2);
    }

    #[test]
    fn a_file_that_is_gone_says_so_and_one_of_many_leaves_the_rest() {
        let (room, [one, _, file]) = room();
        let gone = room.path().join("gone");
        let told = told(std::slice::from_ref(&gone), usize::MAX);
        assert!(matches!(&told[..], [Err(why)] if !why.contains("os error")));
        let traits = found(&[gone, one, file]);
        assert_eq!((traits.size, traits.partial), (40210, true));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_says_so_and_leaves_the_rest() {
        use std::os::unix::fs::PermissionsExt;

        let (_room, [one, two, _]) = room();
        let set = |mode| std::fs::set_permissions(&one, PermissionsExt::from_mode(mode)).unwrap();
        set(0);
        let readable = std::fs::read_dir(&one).is_ok();
        let traits = found(&[one.clone(), two]);
        set(0o755);
        assert_eq!(traits.partial, !readable, "only root can read it");
        assert_eq!(traits.size, if readable { 3210 } else { 3000 });
    }

    #[cfg(unix)]
    #[test]
    fn a_link_says_where_it_leads_and_its_target_is_not_counted() {
        let (room, [one, ..]) = room();
        let [link, broken] = ["link", "broken"].map(|name| room.path().join(name));
        std::os::unix::fs::symlink(&one, &link).unwrap();
        std::os::unix::fs::symlink("nowhere", &broken).unwrap();
        let traits = found(std::slice::from_ref(&link));
        assert_eq!((traits.size, traits.files, traits.counting), (0, 0, false));
        assert_eq!(traits.link, Some(one.display().to_string()));
        let traits = found(&[broken]);
        assert!(traits.link.unwrap().ends_with("nowhere (missing)"));
    }
}
