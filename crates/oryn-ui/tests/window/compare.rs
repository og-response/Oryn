use std::path::PathBuf;

use organza::{AccessNode, AccessValue, KeyModifiers, NodeId, Role};
use oryn_ui::{
    Bring, Couple, Finding, Half, Job, JobRequest, Match, Mode, Place, Seen, Shape, Work,
};

use crate::sizes::slashes;
use crate::stage::{COMMAND, Stage};

const KEY: KeyModifiers = KeyModifiers {
    shift: true,
    ..COMMAND
};
const DAY: i128 = 86_400_000_000_000;

fn two() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    stage.window.visit("/home/Photos");
    stage.settle();
    stage
}

fn seen(shape: Shape, size: u64) -> Seen {
    Seen {
        shape,
        size,
        modified: DAY * 19_000,
        inside: 0,
    }
}

fn couple(path: &str, is: Match, shape: Shape) -> Couple {
    let half = |size| Half {
        path: path.into(),
        seen: seen(shape, size),
    };
    Couple {
        left: (is != Match::RightOnly).then(|| half(1_000)),
        right: (is != Match::LeftOnly).then(|| half(2_000)),
        beside: None,
        is,
    }
}

fn found() -> Finding {
    Finding::Compared(vec![
        couple("deep/new", Match::LeftNewer, Shape::File),
        couple("differs", Match::Differs, Shape::Link),
        couple("left", Match::LeftOnly, Shape::Folder),
        couple("old", Match::RightNewer, Shape::File),
        couple("right", Match::RightOnly, Shape::File),
        couple("same", Match::Same, Shape::File),
    ])
}

fn begin(stage: &mut Stage) -> JobRequest {
    stage.key_with("d", KEY);
    stage.work_for()
}

fn compared() -> Stage {
    let mut stage = two();
    let job = begin(&mut stage);
    stage.bring(&job, [found(), Finding::Done { left_out: 0 }]);
    stage
}

fn rows(stage: &Stage) -> Vec<AccessNode> {
    let tree = stage.ui.access_tree().into_iter();
    let ticks = tree.filter(|n| n.role == Role::CheckBox && n.bounds.w < 40.);
    let mut ticks: Vec<_> = ticks.collect();
    ticks.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
    ticks
}

fn tick(stage: &mut Stage, label: &str) {
    let node = stage.node(Role::CheckBox, label).expect(label);
    stage.click_at(node.bounds.center());
    stage.frame();
}

fn ticked(stage: &Stage) -> Vec<String> {
    let on = |n: &AccessNode| n.value == AccessValue::Toggled(true);
    let rows = rows(stage).into_iter().filter(on);
    rows.map(|n| n.label).collect()
}

fn sync(stage: &mut Stage, count: usize) -> Vec<(Option<String>, String)> {
    let label = match count {
        1 => "Sync 1 item".to_string(),
        _ => format!("Sync {count} items"),
    };
    stage.press_named(&label);
    assert!(!stage.is_asked());
    let Some(Work::Sync(all)) = stage.window.next_work() else {
        panic!("no sync");
    };
    let bring = |bring: Bring| {
        let missing = bring.missing.map(|path| slashes(&path));
        let from = bring.from.map(|half| slashes(&half.path));
        assert_eq!(from.is_none(), missing.is_some());
        if let Some(missing) = missing {
            assert_ne!(missing, slashes(&bring.to));
            assert!(["/home/right", "/home/Photos/gone"].contains(&&*missing));
        }
        (from, slashes(&bring.to))
    };
    all.into_iter().map(bring).collect()
}

fn went(from: &str, to: &str) -> (Option<String>, String) {
    ((!from.is_empty()).then(|| from.into()), to.into())
}

fn field(stage: &Stage, side: &str) -> NodeId {
    stage.node(Role::TextField, side).expect(side).id
}

fn select(stage: &mut Stage) {
    let field = stage.ui.focused().expect("a field");
    let end = stage.ui.input_text(field).unwrap_or_default().len();
    stage.ui.set_input_selection(field, 0..end);
}

fn paths(stage: &Stage) -> [String; 2] {
    let text = |side| stage.ui.input_text(field(stage, side)).unwrap_or_default();
    ["Left", "Right"].map(|side| text(side).to_string())
}

fn looks_for(stage: &mut Stage, right: &str) -> u32 {
    let Some(Work::FindFolder { ticket, path, .. }) = stage.window.next_work() else {
        panic!("it does not look for {right}");
    };
    assert_eq!(path, right);
    ticket
}

fn chooses(stage: &mut Stage, side: usize, right: &str, from: &str) -> u32 {
    let tree = stage.ui.access_tree().into_iter();
    let mut buttons: Vec<_> = tree.filter(|n| n.label == "Choose…").collect();
    buttons.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
    stage.click_at(buttons[side].bounds.center());
    stage.frame();
    let Some(Work::ChooseFolder {
        ticket,
        title,
        start,
        ..
    }) = stage.window.next_work()
    else {
        panic!("it does not ask the system");
    };
    assert_eq!((&title[..], start), (right, from.into()));
    ticket
}

fn answer(stage: &mut Stage, ticket: u32, found: Result<&str, &str>) {
    let found = found.map(|path| PathBuf::from(path).into());
    stage
        .window
        .found(&mut stage.ui, ticket, found.map_err(String::from));
    stage.settle();
}

fn compares(stage: &mut Stage) -> [String; 2] {
    match stage.work_for().job {
        Job::CompareFolders { folders, .. } => folders.map(|folder| slashes(&folder)),
        job => panic!("{job:?}"),
    }
}

#[test]
fn one_pane_leaves_the_right_side_to_be_typed() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("d", KEY);
    assert!(stage.is_asked() && stage.window.next_job().is_none());
    assert_eq!(paths(&stage), ["/home", ""]);
    assert!(stage.says("Choose a folder on each side"));
    let right = field(&stage, "Right");
    assert_eq!(stage.ui.focused(), Some(right));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None);
    stage.type_text("~/Photos");
    stage.key("enter");
    let ticket = looks_for(&mut stage, "~/Photos");
    assert!(stage.says("Looking for the folder…"));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None, "it looks already");
    answer(&mut stage, ticket, Err("There is no such folder."));
    assert!(stage.says("There is no such folder."));
    stage.type_text("2");
    assert!(!stage.says("There is no such folder."));
    stage.key("enter");
    let ticket = looks_for(&mut stage, "~/Photos2");
    answer(&mut stage, ticket, Ok("/home/Photos2"));
    assert_eq!(compares(&mut stage), ["/home", "/home/Photos2"]);
    assert_eq!(paths(&stage), ["/home", "/home/Photos2"]);
}

#[test]
fn two_panes_with_one_folder_leave_the_other_side_to_be_chosen() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.key_with("d", KEY);
    assert_eq!(paths(&stage), ["/home", ""]);
    assert!(stage.window.next_job().is_none());
    stage.key("escape");
    stage.key("tab");
    stage.key_with("d", KEY);
    assert_eq!(paths(&stage), ["", "/home"]);
}

#[test]
fn another_folder_is_chosen_and_compared_from_the_start() {
    let mut stage = compared();
    stage.press_named("To the right");
    assert!(stage.node(Role::Button, "Sync 2 items").is_some());
    let ticket = chooses(&mut stage, 1, "Folder on the right", "/home/Photos");
    answer(&mut stage, ticket, Err(""));
    assert!(stage.node(Role::Button, "Sync 2 items").is_some());
    let ticket = chooses(&mut stage, 0, "Folder on the left", "/home");
    answer(&mut stage, ticket, Ok("/work"));
    let job = stage.work_for();
    assert!(matches!(&job.job, Job::CompareFolders { folders, .. }
        if folders.each_ref().map(|f| slashes(f)) == ["/work", "/home/Photos"]));
    stage.bring(&job, [found(), Finding::Done { left_out: 0 }]);
    assert!(stage.says("Choose where the files go"));
    stage.press_named("To the right");
    let went = sync(&mut stage, 2);
    assert!(
        went.iter()
            .all(|(from, _)| from.as_ref().unwrap().starts_with("/work/"))
    );
}

#[test]
fn nothing_is_synced_while_the_folders_are_not_those_compared() {
    let mut stage = compared();
    stage.press_named("To the right");
    let [left, right] = ["Left", "Right"].map(|side| field(&stage, side));
    for (field, text) in [(left, "/a"), (right, "/b")] {
        stage.ui.focus(field);
        select(&mut stage);
        stage.type_text(text);
    }
    assert!(stage.node(Role::Button, "Sync 2 items").is_none());
    stage.key("enter");
    let ticket = looks_for(&mut stage, "/a");
    answer(&mut stage, ticket, Ok("/a"));
    let ticket = looks_for(&mut stage, "/b");
    answer(&mut stage, ticket, Err("There is no such folder."));
    stage.ui.focus(right);
    select(&mut stage);
    stage.type_text("/home/Photos");
    assert!(stage.node(Role::Button, "To the right").is_none());
    stage.key("enter");
    assert_eq!(compares(&mut stage), ["/a", "/home/Photos"]);
}

#[test]
fn an_answer_for_a_path_typed_before_is_of_no_use() {
    let mut stage = compared();
    stage.ui.focus(field(&stage, "Left"));
    stage.type_text("x");
    stage.key("enter");
    let Some(Work::FindFolder { ticket, .. }) = stage.window.next_work() else {
        panic!("it does not look");
    };
    stage.type_text("y");
    answer(&mut stage, ticket, Ok("/x"));
    assert!(stage.window.next_job().is_none());
    assert!(paths(&stage)[0].contains('y'));
}

#[test]
fn the_folders_of_both_panes_are_compared_and_each_difference_is_told() {
    let mut stage = two();
    let job = begin(&mut stage);
    let folders = ["/home", "/home/Photos"].map(PathBuf::from);
    let right = Job::CompareFolders {
        folders,
        contents: false,
    };
    assert_eq!(job.job, right);
    assert!(stage.node(Role::Button, "Cancel").is_some());
    stage.bring(&job, [Finding::Seen(3)]);
    assert!(stage.says("Looking at 3 items"));
    let whole = 200;
    stage.bring(&job, [Finding::Read { done: 50, whole }]);
    assert!(stage.says("Comparing the files, 25%"));
    stage.bring(&job, [found(), Finding::Done { left_out: 2 }]);
    let summary = "5 differences, 1 the same. 2 items could not be read";
    assert!(stage.says(summary));
    for words in [
        "Newer on the left",
        "Newer on the right",
        "Different",
        "Only on the left",
        "Only on the right",
        "Folder",
        "Link",
        "Choose where the files go",
    ] {
        assert!(stage.says(words), "{words}");
    }
    assert!(!stage.says("The same") && rows(&stage).is_empty());
    tick(&mut stage, "Show the same files");
    assert!(stage.says("The same"));
}

#[test]
fn to_the_right_only_older_files_are_replaced_until_it_is_to_be_the_same() {
    let mut stage = compared();
    stage.press_named("To the right");
    assert_eq!(ticked(&stage), ["new", "left"]);
    assert!(stage.says("1 new, 1 replaced"));
    assert!(stage.says("Goes to the right") && stage.says("Stays as it is"));
    assert!(stage.says("Replaces the one on the right"));
    let trash = if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    };
    tick(
        &mut stage,
        &format!("Make it like the left, extra files go to the {trash}"),
    );
    assert_eq!(ticked(&stage), ["new", "differs", "left", "old", "right"]);
    assert!(stage.says(&format!("1 new, 3 replaced, 1 to the {trash}")));
    let tick = &rows(&stage)[3];
    stage.click_at(tick.bounds.center());
    stage.frame();
    let right = [
        went("/home/deep/new", "/home/Photos/deep/new"),
        went("/home/differs", "/home/Photos/differs"),
        went("/home/left", "/home/Photos/left"),
        went("", "/home/Photos/right"),
    ];
    assert_eq!(sync(&mut stage, 4), right);
}

#[test]
fn both_ways_the_newer_file_goes_and_what_cannot_be_told_stays() {
    let mut stage = compared();
    stage.press_named("Both ways");
    assert_eq!(ticked(&stage), ["new", "left", "old", "right"]);
    let right = [
        went("/home/deep/new", "/home/Photos/deep/new"),
        went("/home/left", "/home/Photos/left"),
        went("/home/Photos/old", "/home/old"),
        went("/home/Photos/right", "/home/right"),
    ];
    assert_eq!(sync(&mut stage, 4), right);
}

#[test]
fn to_the_left_a_file_goes_where_its_folder_is_written_otherwise() {
    let mut stage = two();
    let job = begin(&mut stage);
    let mut only = couple("work/a", Match::RightOnly, Shape::File);
    only.beside = Some("Work/a".into());
    let gone = couple("gone", Match::LeftOnly, Shape::File);
    stage.bring(
        &job,
        [
            Finding::Compared(vec![only, gone]),
            Finding::Done { left_out: 0 },
        ],
    );
    stage.press_named("To the left");
    assert_eq!(ticked(&stage), ["a"]);
    assert!(stage.says("Goes to the left"));
    let trash = if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    };
    tick(
        &mut stage,
        &format!("Make it like the right, extra files go to the {trash}"),
    );
    let right = [
        went("/home/Photos/work/a", "/home/Work/a"),
        went("", "/home/gone"),
    ];
    assert_eq!(sync(&mut stage, 2), right);
}

#[test]
fn contents_are_read_when_asked_and_two_files_can_be_opened() {
    let mut stage = compared();
    stage.press_named("Contents");
    let job = stage.work_for();
    assert!(matches!(
        job.job,
        Job::CompareFolders { contents: true, .. }
    ));
    assert!(!stage.says("Newer on the left"));
    let one = couple("a", Match::Differs, Shape::File);
    let done = Finding::Done { left_out: 0 };
    stage.bring(&job, [Finding::Compared(vec![one]), done.clone()]);
    stage.press_named("To the right");
    assert!(stage.says("Tick what should go there"));
    stage.press_named("Compare");
    let Some(Work::Compare(files)) = stage.window.next_work() else {
        panic!("no files");
    };
    let paths = files.map(|file| match file {
        Place::At(path) => path.to_string().replace('\\', "/"),
        other => panic!("{other:?}"),
    });
    assert_eq!(paths, ["/home/a", "/home/Photos/a"]);
    assert!(stage.is_asked());
    stage.press_named("Size and date");
    let job = stage.work_for();
    let same = couple("a", Match::Same, Shape::File);
    stage.bring(&job, [Finding::Compared(vec![same]), done]);
    assert!(stage.says("The folders are the same"));
    stage.press_named("Close");
    assert!(!stage.is_asked() && stage.window.next_work().is_none());
}

#[test]
fn a_comparison_that_fails_says_why() {
    let mut stage = two();
    let job = begin(&mut stage);
    stage.bring(&job, [Finding::Failed("one folder is in the other".into())]);
    assert!(stage.says("one folder is in the other"));
    tick(&mut stage, "Show the same files");
    assert!(stage.says("one folder is in the other"));
    stage.press_named("Close");
    assert!(!stage.is_asked());
}
