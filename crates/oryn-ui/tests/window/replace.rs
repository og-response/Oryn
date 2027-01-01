use std::path::PathBuf;

use organza::{AccessValue, KeyModifiers, Role};
use oryn_ui::{Finding, Job, JobRequest, Mode, Print, Rule, Spot, Spotted, Swap, Work};

use crate::sizes::slashes;
use crate::stage::{COMMAND, Stage};

const KEY: KeyModifiers = KeyModifiers {
    shift: true,
    ..COMMAND
};
const DONE: Finding = Finding::Done { left_out: 0 };

fn opened() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("h", KEY);
    stage
}

fn spot(at: usize, line: usize) -> Spot {
    Spot {
        swap: Swap {
            at,
            len: 3,
            text: "cow".into(),
        },
        line,
        before: "the ".into(),
        old: "cat".into(),
        after: " sat".into(),
    }
}

fn file(path: &str, spots: Vec<Spot>) -> Spotted {
    let print = Print {
        len: spots.len() as u64,
        hash: [7; 32],
    };
    Spotted {
        path: path.into(),
        spots: Ok((print, spots)),
    }
}

fn found() -> Finding {
    let locked = Spotted {
        path: "/home/locked.txt".into(),
        spots: Err("This file is read-only".into()),
    };
    let files = vec![
        file("/home/a.txt", vec![spot(4, 1), spot(40, 2)]),
        file("/home/deep/b.md", vec![spot(0, 1_200)]),
        locked,
    ];
    Finding::Spotted { files, more: false }
}

fn search(stage: &mut Stage) -> JobRequest {
    stage.type_text("cat");
    stage.key("enter");
    stage.work_for()
}

fn looked() -> Stage {
    let mut stage = opened();
    let job = search(&mut stage);
    stage.bring(&job, [found(), DONE]);
    stage
}

fn ticks(stage: &mut Stage) -> Vec<(String, bool)> {
    let all = stage.ui.access_tree().into_iter();
    let boxes = all.filter(|node| node.role == Role::CheckBox).skip(2);
    let on = |value| value == AccessValue::Toggled(true);
    boxes.map(|node| (node.label, on(node.value))).collect()
}

fn tick(stage: &mut Stage, start: &str) {
    let all = stage.ui.access_tree().into_iter();
    let mut boxes = all.filter(|node| node.role == Role::CheckBox);
    let node = boxes.find(|node| node.label.starts_with(start));
    let pos = node.expect("a box").bounds.center();
    stage.click_at(pos);
    stage.frame();
}

fn replaced(stage: &mut Stage) -> Vec<(String, Vec<usize>)> {
    let Some(Work::Rewrite(all)) = stage.window.next_work() else {
        panic!("nothing is replaced");
    };
    let places = |swaps: Vec<Swap>| swaps.into_iter().map(|swap| swap.at).collect();
    all.into_iter()
        .map(|file| (slashes(&file.path), places(file.swaps)))
        .collect()
}

#[test]
fn the_text_is_looked_for_in_the_folder_as_it_was_asked() {
    let mut stage = opened();
    stage.type_text("cat");
    stage.key("tab");
    stage.type_text("cow");
    stage.key("tab");
    stage.type_text("*.txt");
    tick(&mut stage, "Match case");
    tick(&mut stage, "Regular expression");
    stage.press_named("Search");
    let job = stage.work_for();
    let rule = Rule {
        find: "cat".into(),
        replace: "cow".into(),
        names: "*.txt".into(),
        case_sensitive: true,
        regex: true,
    };
    let right = Job::FindText {
        folder: PathBuf::from("/home"),
        hidden: false,
        rule,
    };
    assert_eq!(job.job, right);
    stage.bring(&job, [Finding::Seen(3)]);
    assert!(stage.says("Looking at 3 files"));
    let whole = 200;
    stage.bring(&job, [Finding::Read { done: 50, whole }]);
    assert!(stage.says("Reading, 25%"));
}

#[test]
fn nothing_is_looked_for_without_a_text() {
    let mut stage = opened();
    stage.key("enter");
    assert!(stage.window.next_job().is_none() && stage.is_asked());
}

#[test]
fn each_place_is_shown_and_what_is_ticked_is_replaced() {
    let mut stage = looked();
    assert!(stage.says("3 places, 2 files"));
    assert!(stage.says("In 2 files") && stage.says("This file is read-only"));
    let place = "Line 1: the\u{a0}cat\u{a0}sat becomes the\u{a0}cow\u{a0}sat";
    let all = ticks(&mut stage);
    assert_eq!(all.len(), 5);
    assert!(all.iter().all(|(_, on)| *on));
    assert_eq!((&*all[0].0, &*all[1].0), ("a.txt", place));
    tick(&mut stage, "Line 1:");
    let on: Vec<_> = ticks(&mut stage).into_iter().map(|(_, on)| on).collect();
    assert_eq!(on, [false, false, true, true, true]);
    stage.press_named("Replace 2 places");
    let right = [
        ("/home/a.txt".into(), vec![40]),
        ("/home/deep/b.md".into(), vec![0]),
    ];
    assert_eq!(replaced(&mut stage), right);
    assert!(!stage.is_asked());
}

#[test]
fn a_whole_file_can_be_left_out_and_taken_back() {
    let mut stage = looked();
    tick(&mut stage, "a.txt");
    assert!(stage.says("In 1 file"));
    tick(&mut stage, "b.md");
    assert!(stage.says("Tick what should be replaced"));
    stage.press_named("Replace");
    assert!(stage.is_asked());
    tick(&mut stage, "a.txt");
    stage.press_named("Replace 2 places");
    assert_eq!(replaced(&mut stage), [("/home/a.txt".into(), vec![4, 40])]);
}

#[test]
fn a_second_enter_in_the_field_does_not_replace_yet() {
    let mut stage = looked();
    stage.key("enter");
    assert!(stage.is_asked() && stage.window.next_work().is_none());
    stage.key("enter");
    assert!(!stage.is_asked());
    assert_eq!(replaced(&mut stage).len(), 2);
}

#[test]
fn another_text_takes_the_places_away_and_ends_the_search() {
    let mut stage = looked();
    stage.type_text("s");
    assert!(!stage.says("3 places, 2 files") && ticks(&mut stage).is_empty());
    stage.key("enter");
    let job = stage.work_for();
    tick(&mut stage, "Match case");
    assert!(job.stop.load(std::sync::atomic::Ordering::Relaxed));
    stage.bring(&job, [found(), DONE]);
    assert!(ticks(&mut stage).is_empty());
}

#[test]
fn a_file_can_be_opened_from_the_list() {
    let mut stage = looked();
    stage.press_named("Open");
    let Some(Work::Open(files)) = stage.window.next_work() else {
        panic!("no file");
    };
    let path = files.folder.local().expect("a path").join(&files.names[0]);
    assert_eq!(slashes(&path), "/home/a.txt");
    assert!(stage.is_asked());
}

#[test]
fn what_was_left_out_and_what_went_wrong_is_told() {
    let mut stage = opened();
    let job = search(&mut stage);
    let files = vec![file("/home/a.txt", vec![spot(0, 1)])];
    let some = Finding::Spotted { files, more: true };
    stage.bring(&job, [some, Finding::Done { left_out: 2 }]);
    let words = "1 place, 1 file. There are more. Replace these, then search again. 2 items could not be read";
    assert!(stage.says(words));
    stage.type_text("(");
    stage.key("enter");
    let job = stage.work_for();
    stage.bring(&job, [Finding::Failed("unclosed group".into())]);
    assert!(stage.says("unclosed group"));
    stage.key("enter");
    let job = stage.work_for();
    let none = Finding::Spotted {
        files: Vec::new(),
        more: false,
    };
    stage.bring(&job, [none, DONE]);
    assert!(stage.says("This text is in none of the files"));
}
