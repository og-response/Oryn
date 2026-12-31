use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use oryn_core::git::folder::{Mark, Repository};
use oryn_ui::host::Repositories;
use oryn_ui::{GitMark, GitState};

pub struct DiskRepositories;

impl Repositories for DiskRepositories {
    fn find(&self, folder: &Path) -> Option<PathBuf> {
        Some(Repository::of(folder)?.git)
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
        assert_eq!(DiskRepositories.find(folder.path()), None);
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
}
