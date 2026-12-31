use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use oryn_core::git::folder::{Mark, Repository};
use oryn_ui::host::Repositories;
use oryn_ui::{GitMark, GitState};

pub struct DiskRepositories;

impl Repositories for DiskRepositories {
    fn find(&self, folder: &Path) -> Vec<PathBuf> {
        let repository = Repository::of(folder);
        repository.map_or_else(Vec::new, |found| found.places())
    }

    fn look(&self, folder: &Path, stop: &AtomicBool) -> Option<GitState> {
        let state = Repository::of(folder)?.state(folder, stop)?;
        let state = state.with_both_spellings();
        let marks = state.marks.into_iter();
        Some(GitState {
            branch: state.branch,
            detached: state.detached,
            ahead: state.ahead as usize,
            behind: state.behind as usize,
            marks: marks.map(|(name, mark)| (name, shown(mark))).collect(),
            all_new: state.all_new,
            ignored: state.ignored,
        })
    }
}

fn shown(mark: Mark) -> GitMark {
    match mark {
        Mark::New => GitMark::New,
        Mark::Added => GitMark::Added,
        Mark::Changed => GitMark::Changed,
        Mark::Deleted => GitMark::Deleted,
        Mark::Conflict => GitMark::Conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_without_a_repository_is_not_looked_at() {
        let folder = tempfile::tempdir().expect("a folder");
        let stop = AtomicBool::new(false);
        assert_eq!(DiskRepositories.find(folder.path()), [] as [PathBuf; 0]);
        assert_eq!(DiskRepositories.look(folder.path(), &stop), None);
    }

    #[test]
    fn each_mark_has_its_own() {
        let marks = [
            (Mark::New, GitMark::New),
            (Mark::Added, GitMark::Added),
            (Mark::Changed, GitMark::Changed),
            (Mark::Deleted, GitMark::Deleted),
            (Mark::Conflict, GitMark::Conflict),
        ];
        for (mark, right) in marks {
            assert_eq!(shown(mark), right);
        }
    }

    #[test]
    fn a_repository_is_found_and_looked_at() {
        let room = tempfile::tempdir().expect("a folder");
        let folder = room.path().canonicalize().expect("its path");
        let mut init = std::process::Command::new("git");
        oryn_core::git::freed(&mut init)
            .args(["init", "-q", "-b", "main"])
            .current_dir(room.path());
        assert!(init.status().expect("Git").success());
        std::fs::write(folder.join("a"), "").expect("a file");
        let stop = AtomicBool::new(false);
        let found = DiskRepositories.find(&folder);
        assert_eq!(found[0], folder.join(".git"));
        let state = DiskRepositories.look(&folder, &stop).expect("its state");
        assert_eq!(state.branch, "main");
        assert_eq!(state.marks.get("a"), Some(&GitMark::New));
    }
}
