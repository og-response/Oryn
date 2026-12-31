use std::fs;
use std::path::{Path, PathBuf};

use super::{Count, Desk, Progress, is_same_disk};
use crate::system::WINDOWS;
use crate::{Outcome, Thrown};
use oryn_words::{number, tr};

pub(super) fn doing(count: usize) -> String {
    tr!(
        "Deleting {count} item",
        "Deleting {count} items",
        count = count
    )
}

impl Desk {
    pub(super) fn purge(&self, items: &[Thrown]) -> Outcome {
        let files: Vec<PathBuf> = items.iter().map(|item| item.path.clone()).collect();
        self.delete(&files, |index| self.is_as_listed(&items[index]))
    }

    pub(super) fn delete(
        &self,
        files: &[PathBuf],
        may_go: impl Fn(usize) -> Result<(), String>,
    ) -> Outcome {
        let all = files.len();
        let mut progress = self.progress(doing(all), 0);
        let whole = files.iter().map(|file| progress.count(file, true)).sum();
        progress.whole = whole;
        let (mut count, mut part) = (Count::default(), false);
        for (index, file) in files.iter().enumerate() {
            let before = progress.done;
            if let Err(why) = may_go(index) {
                count.say(file, &why);
                continue;
            }
            if remove(file, &mut count, &mut progress) {
                count.done += 1;
            } else {
                part |= progress.done > before;
            }
        }
        let words = match (count.done, part) {
            (done, _) if done == all => {
                tr!("Deleted {count} item", "Deleted {count} items", count = all)
            }
            (0, false) => tr!("Nothing deleted").into(),
            (0, true) => tr!(
                "Deleted only a part of {count} item",
                "Deleted only a part of {count} items",
                count = all,
            ),
            (done, false) => tr!(
                "Deleted {done} of {count} item",
                "Deleted {done} of {count} items",
                count = all,
                done = number(done),
            ),
            (done, true) => tr!(
                "Deleted {done} of {count} item and a part of the rest",
                "Deleted {done} of {count} items and a part of the rest",
                count = all,
                done = number(done),
            ),
        };
        Outcome {
            words: count.with_reason(words),
            troubles: count.troubles,
            ..Outcome::default()
        }
    }
}

impl Progress<'_> {
    /// How many files and folders `path` is, with all that is in it. What `deletes`
    /// it takes the links in it too, but leaves a disk that is mounted in it.
    pub(super) fn count(&mut self, path: &Path, deletes: bool) -> u64 {
        let around = path.parent().unwrap_or(path);
        let folder = fs::symlink_metadata(path).is_ok_and(|facts| facts.is_dir());
        let (mut count, mut open) = (1, Vec::new());
        open.extend(folder.then(|| path.to_path_buf()));
        while let Some(folder) = open.pop() {
            if !self.at(0) {
                break;
            }
            // On Windows another disk is behind a link.
            if deletes && !WINDOWS && !is_same_disk(&folder, around) {
                continue;
            }
            for file in fs::read_dir(folder).into_iter().flatten().flatten() {
                let kind = file.file_type().ok();
                let link = kind.is_some_and(|kind| kind.is_symlink());
                count += u64::from(deletes || !link);
                if kind.is_some_and(|kind| kind.is_dir()) {
                    open.push(file.path());
                }
            }
        }
        count
    }
}

/// Deletes a file, a link, or a folder with all that is in it, and returns
/// whether it is gone. What a link leads to stays, and so does a disk that is
/// mounted in the folder. What cannot be deleted does not keep the rest.
pub(super) fn remove(file: &Path, count: &mut Count, progress: &mut Progress) -> bool {
    progress.at(0)
        && organza_files::delete(file, &mut |path, removed| {
            match removed {
                Ok(()) => progress.done += 1,
                Err(error) => count.fail(path, None, &error),
            }
            progress.at(0)
        })
}
