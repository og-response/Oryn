use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use oryn_core::git::diff::{Diff, Kind};
use oryn_core::git::folder::{Head, Mark, Repository};
use oryn_core::git::usual;
use oryn_core::git::work::{Change, Trouble};
use oryn_ui::host::Repositories;
use oryn_ui::{
    DiffKind, DiffLine, Finding, GitAct, GitChanges, GitDiff, GitFile, GitHead, GitMark, GitState,
};
use oryn_words::tr;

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
            head: known_head(state.head),
            marks: marks.map(|(name, mark)| (name, shown(mark))).collect(),
            all_new: state.all_new,
            ignored: state.ignored,
        })
    }
}

pub fn run(
    folder: &Path,
    act: &GitAct,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(Finding),
) -> io::Result<usize> {
    let Some(repository) = Repository::of(folder) else {
        return Err(io::Error::other(tr!("This folder is in no Git repository")));
    };
    let done = match act {
        GitAct::Look => Ok(()),
        GitAct::Diff { path, new, first } => {
            let diff = match new {
                true => repository.new_file(path),
                false => repository.diff(path, *first, stop),
            };
            tell(match diff {
                Ok(diff) => Finding::Diff(shown_diff(diff)),
                Err(trouble) => Finding::Refused(words(trouble)),
            });
            return Ok(0);
        }
        GitAct::Stage(paths) => repository.stage(paths),
        GitAct::Unstage(paths) => repository.unstage(paths),
        GitAct::Discard(path) => repository.discard(path),
        GitAct::Commit(message) => repository.commit(message),
        GitAct::Switch { branch, create } => repository.switch(branch, *create),
        GitAct::Pull => repository.pull(stop),
        GitAct::Push { upstream } => repository.push(*upstream, stop),
    };
    if let Err(trouble) = done {
        tell(Finding::Refused(words(trouble)));
    }
    let changes = repository.changes(stop);
    let changes = changes.map_err(|trouble| io::Error::other(words(trouble)))?;
    tell(Finding::Changes(GitChanges {
        top: usual(&repository.top),
        head: known_head(changes.head),
        branches: changes.branches,
        files: changes.files.into_iter().map(shown_file).collect(),
        left_out: changes.left_out,
        more: changes.more,
    }));
    Ok(0)
}

fn words(trouble: Trouble) -> String {
    match trouble {
        Trouble::NoGit => tr!("Git is not installed").into(),
        Trouble::Stopped => tr!("It was stopped").into(),
        Trouble::Unread => tr!("Git cannot read this repository").into(),
        Trouble::NoRemote => tr!("There is no other repository to push to").into(),
        Trouble::Said(said) => said,
    }
}

fn known_head(head: Head) -> GitHead {
    GitHead {
        branch: head.branch,
        detached: head.detached,
        first: head.first,
        upstream: head.upstream,
        ahead: head.ahead as usize,
        behind: head.behind as usize,
    }
}

fn shown_file(file: Change) -> GitFile {
    GitFile {
        path: file.path,
        staged: file.staged.map(shown),
        unstaged: file.unstaged.map(shown),
    }
}

fn shown_diff(diff: Diff) -> GitDiff {
    let lines = diff.lines.into_iter().map(|line| DiffLine {
        kind: match line.kind {
            Kind::Part => DiffKind::Part,
            Kind::Same => DiffKind::Same,
            Kind::Added => DiffKind::Added,
            Kind::Removed => DiffKind::Removed,
        },
        old: line.old,
        new: line.new,
        text: line.text,
    });
    GitDiff {
        lines: lines.collect(),
        binary: diff.binary,
        more: diff.more,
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

    fn git(folder: &Path, args: &[&str]) {
        let mut command = std::process::Command::new("git");
        oryn_core::git::freed(&mut command)
            .current_dir(folder)
            .args(args);
        let done = command.status().expect("Git");
        assert!(done.success(), "{args:?}");
    }

    fn told(folder: &Path, act: GitAct) -> Vec<Finding> {
        let mut told = Vec::new();
        let stop = AtomicBool::new(false);
        run(folder, &act, &stop, &mut |finding| told.push(finding)).expect("it is done");
        told
    }

    #[test]
    fn each_act_is_done_and_the_changes_are_told() {
        let folder = tempfile::tempdir().expect("a folder");
        let folder = folder.path();
        git(folder, &["init", "-q", "-b", "main"]);
        for (name, value) in [
            ("user.name", "A"),
            ("user.email", "a@example.com"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(folder, &["config", name, value]);
        }
        let write = |text| std::fs::write(folder.join("a"), text).expect("a file");
        let one = || vec!["a".to_string()];
        let files = |act| match &told(folder, act)[..] {
            [Finding::Changes(changes)] => changes.files.clone(),
            other => panic!("{other:?}"),
        };
        let file = |staged, unstaged| {
            vec![GitFile {
                path: "a".into(),
                staged,
                unstaged,
            }]
        };
        let new = file(None, Some(GitMark::New));
        write("one\n");
        assert_eq!(files(GitAct::Look), new);
        assert_eq!(
            files(GitAct::Stage(one())),
            file(Some(GitMark::Added), None)
        );
        assert_eq!(files(GitAct::Unstage(one())), new);
        files(GitAct::Stage(one()));
        assert_eq!(files(GitAct::Commit("One".into())), []);
        write("two\n");
        let diff = |new| GitAct::Diff {
            path: "a".into(),
            new,
            first: false,
        };
        for (new, count) in [(false, 3), (true, 1)] {
            let [Finding::Diff(shown)] = &told(folder, diff(new))[..] else {
                panic!("no diff");
            };
            assert_eq!(shown.lines.len(), count);
        }
        assert_eq!(files(GitAct::Discard("a".into())), []);
        let branch = "work".to_string();
        files(GitAct::Switch {
            branch,
            create: true,
        });
        for act in [GitAct::Pull, GitAct::Push { upstream: false }] {
            let told = told(folder, act);
            let [Finding::Refused(_), Finding::Changes(changes)] = &told[..] else {
                panic!("{told:?}");
            };
            assert_eq!(changes.head.branch, "work");
        }
    }

    #[test]
    fn a_folder_of_no_repository_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let stop = AtomicBool::new(false);
        let done = run(folder.path(), &GitAct::Look, &stop, &mut |_| {});
        assert!(done.is_err());
        for trouble in [Trouble::NoGit, Trouble::Stopped, Trouble::Unread] {
            assert!(!words(trouble).is_empty());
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
        assert_eq!(state.head.branch, "main");
        assert_eq!(state.marks.get("a"), Some(&GitMark::New));
    }
}
