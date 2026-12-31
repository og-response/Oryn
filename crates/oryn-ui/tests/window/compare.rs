use std::path::PathBuf;

use organza::{AccessNode, AccessValue, KeyModifiers, Role};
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

#[test]
fn it_takes_two_folders() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("d", KEY);
    assert!(!stage.is_asked());
    assert!(stage.window.next_job().is_none());
    assert!(stage.says("Open a folder in each of the two panes to compare them"));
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
        Place::At(path) => path.replace('\\', "/"),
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
