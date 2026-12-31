use std::path::Path;

use organza::{AccessNode, KeyModifiers, Role};
use oryn_ui::{
    DiffKind, DiffLine, Finding, GitCommit, GitDiff, GitLines, GitPast, GitState, Job, JobRequest,
    Mode, PastAct,
};

use crate::stage::{COMMAND, Stage};

const KEY: KeyModifiers = KeyModifiers {
    shift: true,
    ..COMMAND
};
const DONE: Finding = Finding::Done { left_out: 0 };

fn commit(id: &str, subject: &str) -> GitCommit {
    GitCommit {
        id: id.into(),
        author: "Anna".into(),
        time: 1_700_000_000,
        subject: subject.into(),
        path: "a".into(),
    }
}

fn diff(text: &str) -> GitDiff {
    let line = DiffLine {
        kind: DiffKind::Added,
        old: None,
        new: Some(1),
        text: text.into(),
    };
    GitDiff {
        lines: vec![line],
        ..GitDiff::default()
    }
}

fn past() -> GitPast {
    GitPast {
        open: diff("open words"),
        commits: vec![commit("2", "Second"), commit("1", "First")],
        more: false,
    }
}

fn name(stage: &Stage) -> String {
    stage.tiles().pop().expect("a file")
}

fn act(name: &str, job: &JobRequest) -> PastAct {
    let Job::Past { file, act } = &job.job else {
        panic!("{job:?}");
    };
    assert_eq!(file, &Path::new("/home").join(name));
    act.clone()
}

fn asked(stage: &mut Stage) -> JobRequest {
    stage.window.next_job().expect("a job")
}

fn known(mode: Mode) -> Stage {
    let mut stage = Stage::new(mode);
    let state = Some(GitState::default());
    stage.window.set_git(&mut stage.ui, "/home", state);
    stage.frame();
    stage
}

fn opened(past: GitPast) -> Stage {
    let mut stage = known(Mode::List);
    let name = name(&stage);
    stage.click(&name);
    stage.key_with("l", KEY);
    let job = asked(&mut stage);
    assert_eq!(act(&name, &job), PastAct::Commits);
    assert!(says(&stage, "Looking"));
    stage.bring(&job, [Finding::Past(past), DONE]);
    stage
}

pub fn says(stage: &Stage, words: &str) -> bool {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.any(|node| node.label.contains(words))
}

fn row(stage: &Stage, start: &str) -> AccessNode {
    let mut tree = stage.ui.access_tree().into_iter();
    let node = tree.find(|n| n.role == Role::ListItem && n.label.starts_with(start));
    node.unwrap_or_else(|| panic!("no {start:?}"))
}

fn press(stage: &mut Stage, start: &str) {
    let pos = row(stage, start).bounds.center();
    stage.click_at(pos);
    stage.frame();
}

fn is_change(job: &JobRequest, wanted: &str) -> bool {
    matches!(&job.job, Job::Past { act: PastAct::Change(commit), .. } if commit.id == wanted)
}

#[test]
fn the_commits_of_a_file_show_what_they_changed() {
    let mut stage = opened(past());
    assert!(says(&stage, "2 commits") && says(&stage, "Added: open words"));
    assert!(row(&stage, "Not committed yet").selected);
    assert!(stage.window.next_job().is_none());
    press(&mut stage, "Second. Anna · ");
    let late = asked(&mut stage);
    assert!(is_change(&late, "2"));
    press(&mut stage, "First");
    let job = asked(&mut stage);
    assert!(is_change(&job, "1"));
    stage.bring(&late, [Finding::Diff(diff("late")), DONE]);
    assert!(!says(&stage, "Added: "));
    stage.bring(&job, [Finding::Diff(diff("first words")), DONE]);
    assert!(says(&stage, "Added: first words"));
    assert!(stage.window.next_job().is_none());
    press(&mut stage, "Second");
    let late = asked(&mut stage);
    press(&mut stage, "Not committed yet");
    stage.bring(&late, [Finding::Diff(diff("late")), DONE]);
    assert!(says(&stage, "Added: open words"));
    stage.click("Close");
    assert!(!says(&stage, "2 commits"));
}

#[test]
fn each_line_leads_to_its_commit() {
    let mut stage = opened(past());
    stage.click("Who wrote each line");
    let job = asked(&mut stage);
    let is_lines = matches!(
        &job.job,
        Job::Past {
            act: PastAct::Lines,
            ..
        }
    );
    assert!(is_lines);
    let lines = GitLines {
        commits: vec![Some(commit("1", "First")), None],
        lines: vec![(0, "one".into()), (0, "two".into()), (1, "three".into())],
        more: true,
    };
    stage.bring(&job, [Finding::Lines(lines), DONE]);
    assert!(says(&stage, "Only the start is shown"));
    row(&stage, "three. Not committed yet");
    press(&mut stage, "two. Anna");
    let job = asked(&mut stage);
    assert!(is_change(&job, "1") && row(&stage, "First").selected);
    stage.click("Who wrote each line");
    assert!(stage.window.next_job().is_none());
    press(&mut stage, "three");
    assert!(row(&stage, "Not committed yet").selected);
    assert!(stage.window.next_job().is_none());
}

#[test]
fn a_change_that_did_not_come_is_asked_for_again() {
    let mut stage = opened(GitPast {
        open: GitDiff::default(),
        ..past()
    });
    let job = asked(&mut stage);
    assert!(is_change(&job, "2"));
    stage.click("Who wrote each line");
    asked(&mut stage);
    stage.click("Commits");
    assert!(is_change(&asked(&mut stage), "2"));
    press(&mut stage, "First");
    let job = asked(&mut stage);
    stage.bring(&job, [Finding::Failed("It broke".into())]);
    assert!(says(&stage, "It broke") && stage.window.next_job().is_none());
    press(&mut stage, "First");
    assert!(is_change(&asked(&mut stage), "1") && !says(&stage, "It broke"));
}

#[test]
fn a_file_without_commits_says_so() {
    let mut stage = opened(GitPast::default());
    assert!(says(&stage, "There is no commit of this file yet"));
    stage.click("Who wrote each line");
    assert!(stage.window.next_job().is_none());
    assert!(says(&stage, "There is no commit of this file yet"));
}

#[test]
fn only_a_single_file_of_a_repository_has_a_history() {
    let mut stage = Stage::new(Mode::List);
    let file = name(&stage);
    stage.click(&file);
    stage.key_with("l", KEY);
    assert!(stage.window.next_job().is_none());
    let mut stage = known(Mode::List);
    let folder = stage.tiles().remove(0);
    stage.click(&folder);
    stage.key_with("l", KEY);
    assert!(stage.window.next_job().is_none());
    let words = "Select one file of a Git repository first";
    assert!(says(&stage, words));
}
