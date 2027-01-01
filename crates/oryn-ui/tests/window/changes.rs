use organza::{AccessNode, AccessValue, KeyModifiers, Role};
use oryn_ui::{
    DiffKind, DiffLine, Finding, GitAct, GitChanges, GitDiff, GitFile, GitHead, GitMark, Job,
    JobRequest, Mode, Work,
};

use crate::stage::{COMMAND, Stage};

const KEY: KeyModifiers = KeyModifiers {
    shift: true,
    ..COMMAND
};
const DONE: Finding = Finding::Done { left_out: 0 };
const CHANGED: Option<GitMark> = Some(GitMark::Changed);
const NEW: Option<GitMark> = Some(GitMark::New);

fn file(path: &str, staged: Option<GitMark>, unstaged: Option<GitMark>) -> GitFile {
    GitFile {
        path: path.into(),
        staged,
        unstaged,
    }
}

fn head() -> GitHead {
    GitHead {
        branch: "main".into(),
        upstream: true,
        ahead: 1,
        ..GitHead::default()
    }
}

fn found(files: Vec<GitFile>) -> GitChanges {
    GitChanges {
        top: "/home".into(),
        head: head(),
        branches: vec!["main".into(), "other".into()],
        files,
        ..GitChanges::default()
    }
}

fn two() -> GitChanges {
    found(vec![
        file("a", None, CHANGED),
        file("deep/b", CHANGED, None),
    ])
}

fn act(job: &JobRequest) -> GitAct {
    let Job::Git { folder, act } = &job.job else {
        panic!("{job:?}");
    };
    assert_eq!(folder.to_str(), Some("/home"));
    act.clone()
}

fn next(stage: &mut Stage) -> GitAct {
    act(&stage.work_for())
}

fn bring(stage: &mut Stage, job: &JobRequest, changes: GitChanges) {
    stage.bring(job, [Finding::Changes(changes), DONE]);
}

fn shows(changes: GitChanges) -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("g", KEY);
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Look);
    bring(&mut stage, &job, changes);
    stage
}

fn opened(changes: GitChanges) -> Stage {
    let mut stage = shows(changes);
    let job = stage.work_for();
    assert!(matches!(act(&job), GitAct::Diff { .. }));
    stage.bring(&job, [Finding::Diff(GitDiff::default()), DONE]);
    stage
}

fn find(stage: &Stage, role: Role, start: &str) -> AccessNode {
    let mut tree = stage.ui.access_tree().into_iter();
    let node = tree.find(|node| node.role == role && node.label.starts_with(start));
    node.unwrap_or_else(|| panic!("no {start:?}"))
}

fn click(stage: &mut Stage, role: Role, start: &str) {
    let pos = find(stage, role, start).bounds.center();
    stage.click_at(pos);
    stage.frame();
}

fn is_on(stage: &Stage, start: &str) -> bool {
    !find(stage, Role::Button, start).disabled
}

fn says(stage: &Stage, words: &str) -> bool {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.any(|node| node.label.contains(words))
}

fn paths(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn the_files_are_listed_and_the_first_one_shows_its_changes() {
    let mut stage = shows(two());
    let job = stage.work_for();
    let diff = GitAct::Diff {
        path: "a".into(),
        new: false,
        first: false,
    };
    assert_eq!(act(&job), diff);
    let line = |kind, text: &str| DiffLine {
        kind,
        old: None,
        new: Some(1),
        text: text.into(),
    };
    let lines = vec![
        line(DiffKind::Part, "@@ -1 +1 @@"),
        line(DiffKind::Removed, "old"),
        line(DiffKind::Added, "new"),
    ];
    let diff = GitDiff {
        lines,
        ..GitDiff::default()
    };
    stage.bring(&job, [Finding::Diff(diff), DONE]);
    assert!(says(&stage, "Added: new") && says(&stage, "Removed: old"));
    assert!(says(&stage, "+1 −1") && says(&stage, "2 changed files"));
    let ticks = ["All files", "a", "b"].map(|name| find(&stage, Role::CheckBox, name).value);
    let right = [false, false, true].map(AccessValue::Toggled);
    assert_eq!(ticks, right);

    click(&mut stage, Role::Button, "deep/b. Git: changed");
    let job = stage.work_for();
    assert!(matches!(act(&job), GitAct::Diff { path, .. } if path == "deep/b"));
    let binary = GitDiff {
        binary: true,
        ..GitDiff::default()
    };
    stage.bring(&job, [Finding::Diff(binary), DONE]);
    assert!(says(&stage, "This file is no text"));
}

#[test]
fn a_tick_stages_and_the_next_waits_for_it() {
    let mut stage = opened(two());
    click(&mut stage, Role::CheckBox, "a");
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Stage(paths(&["a"])));
    click(&mut stage, Role::CheckBox, "b");
    assert!(stage.window.next_job().is_none());
    bring(&mut stage, &job, two());
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Unstage(paths(&["deep/b"])));
    let both = found(vec![file("a", CHANGED, None), file("deep/b", CHANGED, NEW)]);
    bring(&mut stage, &job, both.clone());
    let job = stage.work_for();
    assert!(matches!(act(&job), GitAct::Diff { .. }));

    click(&mut stage, Role::CheckBox, "All files");
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Stage(paths(&["deep/b"])));
    let whole = found(vec![
        file("a", CHANGED, None),
        file("deep/b", CHANGED, None),
    ]);
    bring(&mut stage, &job, whole);
    stage.work_for();
    click(&mut stage, Role::CheckBox, "All files");
    assert_eq!(next(&mut stage), GitAct::Unstage(paths(&["a", "deep/b"])));
}

#[test]
fn a_commit_takes_a_message_and_empties_the_field() {
    let mut stage = opened(two());
    assert!(!is_on(&stage, "Commit 1 file"));
    stage.type_text("Why");
    stage.frame();
    stage.press_named("Commit 1 file");
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Commit("Why".into()));
    assert!(says(&stage, "Committing"));
    assert!(!is_on(&stage, "Push") && !is_on(&stage, "Pull"));
    let refused = "Tests are red\nsee the log";
    let findings = [
        Finding::Refused(refused.into()),
        Finding::Changes(two()),
        DONE,
    ];
    stage.bring(&job, findings);
    assert!(says(&stage, "Git said") && says(&stage, "see the log"));
    assert!(stage.window.next_job().is_none());

    stage.press_named("Commit 1 file");
    let job = stage.work_for();
    bring(&mut stage, &job, found(vec![file("a", None, CHANGED)]));
    assert!(says(&stage, "Committed") && !is_on(&stage, "Commit"));
    let field = find(&stage, Role::TextArea, "Message");
    assert_eq!(field.value, AccessValue::Text(String::new()));
}

#[test]
fn discard_asks_first_and_new_files_go_to_the_trash() {
    let files = vec![file("a", None, CHANGED), file("deep/new/", None, NEW)];
    let mut stage = opened(found(files.clone()));
    click(&mut stage, Role::Button, "Discard the changes in “a”");
    assert!(stage.window.next_job().is_none());
    assert!(says(&stage, "Discard the changes in “a”? Nothing"));
    stage.key("escape");
    assert!(!says(&stage, "Nothing brings them back"));
    click(&mut stage, Role::Button, "Discard the changes in “a”");
    stage.press_named("Discard");
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Discard("a".into()));
    bring(&mut stage, &job, found(files[1..].to_vec()));
    stage.work_for();

    click(&mut stage, Role::Button, "Move “new/” to");
    let Some(Work::Trash(gone)) = stage.window.next_work() else {
        panic!("nothing goes");
    };
    assert_eq!(gone.folder.to_string().replace('\\', "/"), "/home/deep");
    assert_eq!(gone.names, ["new"]);
    stage.window.worked(&mut stage.ui, Default::default());
    assert_eq!(next(&mut stage), GitAct::Look);
}

#[test]
fn a_file_that_is_gone_is_not_asked_about_any_more() {
    let mut stage = opened(two());
    click(&mut stage, Role::Button, "Discard the changes in “a”");
    stage.window.worked(&mut stage.ui, Default::default());
    let job = stage.work_for();
    bring(&mut stage, &job, found(Vec::new()));
    assert!(!says(&stage, "Nothing brings them back"));
    assert!(says(&stage, "Nothing has changed"));
}

#[test]
fn commits_are_pulled_and_pushed() {
    let mut stage = opened(two());
    stage.press_named("Pull");
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Pull);
    bring(&mut stage, &job, two());
    assert!(says(&stage, "Pulled"));
    stage.work_for();
    stage.press_named("Push");
    let job = stage.work_for();
    assert_eq!(act(&job), GitAct::Push { upstream: true });
    let mut changes = two();
    changes.head.ahead = 0;
    bring(&mut stage, &job, changes.clone());
    assert!(says(&stage, "Pushed") && !is_on(&stage, "Push"));

    changes.head.upstream = false;
    let mut stage = opened(changes.clone());
    assert!(!is_on(&stage, "Pull"));
    stage.press_named("Push");
    assert_eq!(next(&mut stage), GitAct::Push { upstream: false });
    changes.head.detached = true;
    assert!(!is_on(&opened(changes), "Push"));
}

#[test]
fn branches_are_changed_and_made() {
    let mut stage = opened(two());
    let branch = |branch: &str, create| GitAct::Switch {
        branch: branch.into(),
        create,
    };
    click(&mut stage, Role::PopUpButton, "Git branch main");
    click(&mut stage, Role::MenuItem, "other");
    let job = stage.work_for();
    assert_eq!(act(&job), branch("other", false));
    bring(&mut stage, &job, two());
    stage.work_for();
    click(&mut stage, Role::PopUpButton, "Git branch main");
    click(&mut stage, Role::MenuItem, "main");
    assert!(stage.window.next_job().is_none());

    click(&mut stage, Role::PopUpButton, "Git branch main");
    click(&mut stage, Role::MenuItem, "New branch…");
    stage.key("escape");
    assert!(!says(&stage, "Name of the new branch"));
    click(&mut stage, Role::PopUpButton, "Git branch main");
    click(&mut stage, Role::MenuItem, "New branch…");
    stage.type_text("work ");
    stage.key("enter");
    let job = stage.work_for();
    assert_eq!(act(&job), branch("work", true));
    bring(&mut stage, &job, two());
    assert!(!says(&stage, "Name of the new branch"));
}

#[test]
fn a_conflict_keeps_a_commit_back() {
    let conflict = Some(GitMark::Conflict);
    let files = vec![file("a", conflict, conflict), file("b", CHANGED, None)];
    let mut stage = opened(found(files));
    stage.type_text("Why");
    stage.frame();
    assert!(!is_on(&stage, "Commit 2 files"));
    assert!(says(&stage, "There are conflicts"));
    click(&mut stage, Role::CheckBox, "a");
    assert!(stage.window.next_job().is_none());
    assert!(says(&stage, "Oryn does not solve conflicts"));
}

#[test]
fn a_folder_that_git_cannot_read_says_why() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("g", KEY);
    let job = stage.work_for();
    stage.bring(&job, [Finding::Failed("Git is not installed".into())]);
    assert!(says(&stage, "Git is not installed") && !says(&stage, "Looking"));
    assert!(!is_on(&stage, "Pull"));
    let changes = GitChanges {
        more: true,
        left_out: 2,
        ..two()
    };
    let stage = opened(changes);
    assert!(says(
        &stage,
        "The first 2 changed files. 2 items have names"
    ));
}
