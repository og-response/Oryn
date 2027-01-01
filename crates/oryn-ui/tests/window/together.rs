use organza::Role;
use oryn_ui::{Mode, Work};

use crate::search::{tabs, works};
use crate::stage::{COMMAND, Stage};

fn two() -> Stage {
    let mut stage = Stage::new(Mode::List);
    for path in [
        "/copy",
        "/copy/Photos",
        "/copy/Photos/Old",
        "/home/Photos/Old",
    ] {
        stage.disk.push((path, vec!["here.txt".into()]));
    }
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.key("tab");
    stage.window.visit("/copy");
    stage.settle();
    stage.key("tab");
    works(&mut stage);
    stage
}

fn go(stage: &mut Stage, path: &str) {
    stage.window.visit(path);
    stage.settle();
    stage.settle();
}

fn both(stage: &Stage) -> Vec<String> {
    let mut paths: Vec<String> = stage.window.folders().map(String::from).collect();
    paths.sort();
    paths
}

fn command(stage: &mut Stage, words: &str) {
    stage.send_key("cmd-p");
    stage.type_text(words);
    stage.key("enter");
    stage.settle();
}

fn sync(stage: &mut Stage) {
    command(stage, "browse both panes");
}

fn left(stage: &Stage) -> Vec<String> {
    let tiles = stage.tiles_in(&stage.side("left"));
    tiles.into_iter().map(|n| n.label).collect()
}

#[test]
fn panes_change_places_with_their_tabs_and_pins() {
    let mut stage = two();
    command(&mut stage, "pin this tab");
    works(&mut stage);
    assert_eq!(left(&stage).len(), 5);
    stage.send_key("cmd-u");
    stage.settle();
    assert_eq!(left(&stage), ["here.txt"]);
    assert_eq!(tabs(&stage), ["copy"]);
    assert!(stage.node(Role::Group, "The left pane, active").is_some());
    let pins = [vec![], vec!["/home".to_string()]];
    assert_eq!(works(&mut stage), [Work::KeepPins(pins)]);
    stage.key("tab");
    assert_eq!(tabs(&stage), ["home, pinned"]);
    stage.send_key("cmd-u");
    stage.settle();
    assert_eq!(left(&stage).len(), 5);
    stage.double_click("here.txt");
    let opened = works(&mut stage);
    assert!(
        opened
            .iter()
            .any(|work| matches!(work, Work::Open(files) if files.folder.here() == Some("/copy")))
    );
}

#[test]
fn one_pane_has_nothing_to_change_places_with() {
    let mut stage = Stage::new(Mode::List);
    stage.send_key("cmd-u");
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
    assert_eq!(works(&mut stage), []);
}

#[test]
fn the_other_pane_goes_along_and_back() {
    let mut stage = two();
    sync(&mut stage);
    assert!(stage.has_text("The other pane goes along with this one now"));
    go(&mut stage, "/home/Photos/Old");
    assert_eq!(both(&stage), ["/copy/Photos/Old", "/home/Photos/Old"]);
    stage.click("Back");
    stage.settle();
    stage.settle();
    assert_eq!(both(&stage), ["/copy", "/home"]);
    stage.key("tab");
    stage.frame();
    go(&mut stage, "/copy/Photos");
    assert_eq!(both(&stage), ["/copy/Photos", "/home/Photos"]);
    sync(&mut stage);
    assert!(stage.has_text("Each pane goes its own way again"));
    go(&mut stage, "/copy");
    assert_eq!(both(&stage), ["/copy", "/home/Photos"]);
}

#[test]
fn a_folder_that_is_not_on_the_other_side_is_told_and_that_pane_stays() {
    let mut stage = two();
    sync(&mut stage);
    go(&mut stage, "/home/Work");
    assert_eq!(both(&stage), ["/copy", "/home/Work"]);
    assert!(stage.has_text("The other pane has no folder Work"));
    go(&mut stage, "/home/Photos");
    assert_eq!(both(&stage), ["/copy/Photos", "/home/Photos"]);
}

#[test]
fn going_outside_or_to_one_pane_ends_it() {
    let mut stage = two();
    sync(&mut stage);
    go(&mut stage, "/many");
    assert!(stage.has_text("This folder is outside. Each pane goes its own way again"));
    go(&mut stage, "/home/Photos");
    assert_eq!(both(&stage), ["/copy", "/home/Photos"]);
    go(&mut stage, "/home");
    sync(&mut stage);
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.key_with("\\", COMMAND);
    stage.settle();
    go(&mut stage, "/home/Photos");
    assert_eq!(both(&stage), ["/copy", "/home/Photos"]);
}

#[test]
fn panes_that_change_places_still_go_together() {
    let mut stage = two();
    sync(&mut stage);
    stage.send_key("cmd-u");
    stage.settle();
    go(&mut stage, "/copy/Photos");
    assert_eq!(both(&stage), ["/copy/Photos", "/home/Photos"]);
    assert_eq!(left(&stage), ["here.txt"]);
}
