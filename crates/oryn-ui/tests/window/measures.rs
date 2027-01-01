use std::sync::atomic::Ordering;
use std::time::Duration;

use organza::{PointerButton, Role, size};
use oryn_ui::{Fact, Finding, Job, JobRequest, Measure, Mode};

use crate::sizes::slashes;
use crate::stage::{COMMAND, Stage};

const DONE: Finding = Finding::Done { left_out: 0 };

const PICTURE: Measure = Measure {
    pixels: Some((4032, 3024)),
    length: None,
};

const FILM: Measure = Measure {
    pixels: Some((1920, 1080)),
    length: Some(Duration::from_secs(3725)),
};

fn stage(path: &str) -> Stage {
    let mut stage = Stage::new(Mode::List);
    let names = ["clips/", "a.jpg", "film.mp4", "звук.mp3", "text.txt"];
    let names = names.map(String::from).to_vec();
    stage.disk.push(("/media", names));
    let many = (0..5000).map(|i| format!("{i:04}.jpg")).collect();
    stage.disk.push(("/pictures", many));
    stage.window.visit(path);
    stage.settle();
    stage
}

fn turn(stage: &mut Stage, column: &str) {
    let at = stage.middle("Name");
    stage.press_with(PointerButton::Secondary, at);
    stage.frame();
    let item = stage.node(Role::MenuItem, column).expect(column);
    stage.click_at(item.bounds.center());
    stage.settle();
}

fn asked(stage: &mut Stage) -> Option<(JobRequest, Vec<String>)> {
    let job = stage.window.next_job()?;
    let Job::MeasureEach(paths) = &job.job else {
        panic!("not measures: {:?}", job.job);
    };
    let paths = paths.iter().map(|path| slashes(path)).collect();
    Some((job, paths))
}

#[test]
fn a_chosen_column_is_filled_for_the_files_that_have_it() {
    let mut stage = stage("/media");
    assert!(asked(&mut stage).is_none());
    assert!(!stage.has_text("Dimensions"));
    turn(&mut stage, "Dimensions");
    let (job, paths) = asked(&mut stage).expect("measures");
    assert_eq!(paths, ["/media/a.jpg", "/media/film.mp4"]);
    assert!(stage.has_text("Dimensions") && !stage.has_text("Length"));
    let found = vec![(0, PICTURE), (1, FILM)];
    stage.bring(&job, [Finding::Measured(found), DONE]);
    assert!(stage.says("4032 × 3024") && stage.says("1920 × 1080"));
    assert!(!stage.says("1:02:05"));
    turn(&mut stage, "Length");
    assert!(stage.says("1:02:05"));
    let (job, paths) = asked(&mut stage).expect("the sound");
    assert_eq!(paths, ["/media/звук.mp3"]);
    stage.bring(&job, [DONE]);
    assert!(asked(&mut stage).is_none(), "it is not asked again");
}

#[test]
fn columns_are_hidden_and_come_back() {
    let mut stage = stage("/media");
    turn(&mut stage, "Modified");
    turn(&mut stage, "Size");
    assert!(!stage.has_text("Modified") && !stage.has_text("Size"));
    let facts = stage.window.file_view().facts;
    assert!(!facts.has(Fact::Modified) && !facts.has(Fact::Size));
    turn(&mut stage, "Size");
    assert!(stage.has_text("Size"));
}

#[test]
fn a_narrow_pane_leaves_room_for_the_names() {
    let mut stage = stage("/media");
    turn(&mut stage, "Dimensions");
    turn(&mut stage, "Length");
    let mut shown = |width: f32| {
        stage.ui.set_viewport(size(width, 800.), 2.);
        stage.settle();
        ["Modified", "Dimensions", "Length", "Size"].map(|title| stage.has_text(title))
    };
    assert_eq!(shown(1200.), [true; 4]);
    let narrow = shown(660.);
    assert_eq!(narrow, [true, false, true, true]);
    assert_eq!(shown(1200.), [true; 4]);
}

#[test]
fn only_the_pictures_in_view_are_measured() {
    let mut stage = stage("/pictures");
    turn(&mut stage, "Dimensions");
    let (job, paths) = asked(&mut stage).expect("measures");
    assert!(paths.len() < 200, "{}", paths.len());
    stage.scroll(20_000.);
    stage.settle();
    assert!(asked(&mut stage).is_none(), "one at a time");
    stage.bring(&job, [DONE]);
    let (_, next) = asked(&mut stage).expect("those in view now");
    assert!(next.iter().all(|path| !paths.contains(path)));
}

#[test]
fn what_is_measured_stays_when_the_folder_changes() {
    let mut stage = stage("/media");
    turn(&mut stage, "Dimensions");
    let (job, _) = asked(&mut stage).expect("measures");
    stage.change("/media", |names| names.insert(0, "new.png".into()));
    stage.settle();
    stage.bring(&job, [Finding::Measured(vec![(1, FILM)]), DONE]);
    let (_, paths) = asked(&mut stage).expect("the rest");
    assert!(paths.contains(&"/media/new.png".into()));
}

#[test]
fn a_folder_that_is_left_stops_its_measures() {
    let mut stage = stage("/media");
    turn(&mut stage, "Dimensions");
    let (job, _) = asked(&mut stage).expect("measures");
    stage.window.visit("/home/Work");
    stage.settle();
    assert!(job.stop.load(Ordering::Relaxed));
}

#[test]
fn the_list_of_commands_opens_the_choice_where_there_are_columns() {
    let mut stage = stage("/media");
    let command = "Choose the columns of the list";
    stage.key_with("p", COMMAND);
    stage.type_text(command);
    stage.settle();
    stage.click(command);
    stage.settle();
    assert!(stage.node(Role::MenuItem, "Length").is_some());
}
