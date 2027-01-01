use oryn_ui::Mode;

use crate::search::{begin, bring, end, hit, tabs, works};
use crate::stage::{COMMAND, Stage};

pub fn new_tab(stage: &mut Stage, path: &str) {
    stage.send_key("cmd-t");
    stage.window.visit(path);
    stage.settle();
}

pub fn press(stage: &mut Stage, key: &str) {
    stage.send_key(key);
    stage.settle();
}

#[test]
fn closed_tabs_come_back_one_by_one_to_their_places() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/home/Work");
    new_tab(&mut stage, "/home/Photos");
    assert_eq!(tabs(&stage), ["home", "Work", "Photos"]);
    stage.click("Close Work");
    stage.settle();
    stage.click("Close home");
    stage.settle();
    assert_eq!(tabs(&stage), ["Photos"]);
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["home", "Photos"]);
    assert_eq!(stage.tiles().len(), 5, "it is in front");
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["home", "Work", "Photos"]);
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage).len(), 3, "there are no more");
}

#[test]
fn a_tab_comes_back_with_its_history_and_its_file() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/home");
    stage.double_click("Work");
    stage.click("Back");
    stage.settle();
    stage.window.visit("/home/Photos");
    stage.settle();
    stage.click("two.jpg");
    press(&mut stage, "cmd-w");
    assert_eq!(tabs(&stage), ["home"]);
    press(&mut stage, "cmd-shift-t");
    assert_eq!(stage.selected(), ["two.jpg"]);
    assert!(!stage.button("Forward").can_press);
    stage.click("Back");
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
    stage.click("Forward");
    stage.settle();
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn a_tab_comes_back_scrolled_as_it_was() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/many");
    stage.scroll(4000.);
    stage.settle();
    let first = stage.tiles()[0].clone();
    assert_ne!(first, "file 0.txt");
    press(&mut stage, "cmd-w");
    press(&mut stage, "cmd-shift-t");
    assert_eq!(stage.tiles()[0], first);
}

#[test]
fn a_tab_whose_folder_is_gone_opens_the_nearest_one() {
    let mut stage = Stage::new(Mode::List);
    stage
        .disk
        .push(("/home/Work/Old/Plans", vec!["plan.txt".into()]));
    new_tab(&mut stage, "/home/Work");
    stage.window.visit("/home/Work/Old/Plans");
    stage.settle();
    press(&mut stage, "cmd-w");
    stage
        .disk
        .retain(|(path, _)| *path != "/home/Work/Old/Plans");
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["home", "Work"]);
    let told = "Plans cannot be opened any more. This is the nearest folder.";
    assert!(stage.has_text(told));
    assert!(!stage.button("Back").can_press, "it is there already");
}

#[test]
fn a_tab_with_no_folder_left_says_why_and_stays() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/many");
    press(&mut stage, "cmd-w");
    stage.disk.clear();
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage).len(), 2);
    assert!(stage.has_text("No such folder"));
}

#[test]
fn a_tab_that_goes_elsewhere_meanwhile_looks_for_no_other_folder() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/many");
    press(&mut stage, "cmd-w");
    stage.send_key("cmd-shift-t");
    stage.window.visit("/home/Lost");
    stage.settle();
    assert!(stage.has_text("No such folder"));
    assert!(!stage.has_text("Lost cannot be opened any more. This is the nearest folder."));
}

#[test]
fn a_tab_closed_before_its_folder_came_opens_that_folder() {
    let mut stage = Stage::new(Mode::List);
    stage.send_key("cmd-t");
    stage.window.visit("/home/Photos");
    stage.send_key("cmd-w");
    stage.settle();
    press(&mut stage, "cmd-shift-t");
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn each_pane_has_its_own_closed_tabs() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/home/Work");
    press(&mut stage, "cmd-w");
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.key("tab");
    stage.window.visit("/home/Photos");
    stage.settle();
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["Photos"], "nothing was closed here");
    new_tab(&mut stage, "/many");
    press(&mut stage, "cmd-w");
    stage.key("tab");
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["home", "Work"]);
    stage.key("tab");
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["Photos", "many"]);
}

#[test]
fn a_folder_that_is_gone_is_looked_for_in_the_pane_that_was_left() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/home/Photos");
    press(&mut stage, "cmd-w");
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.disk.retain(|(path, _)| *path != "/home/Photos");
    stage.send_key("cmd-shift-t");
    stage.key("tab");
    stage.settle();
    let told = "Photos cannot be opened any more. This is the nearest folder.";
    assert!(stage.has_text(told));
    stage.key("tab");
    assert_eq!(tabs(&stage), ["home", "home"]);
}

#[test]
fn a_closed_search_is_done_again_in_its_place() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, vec![hit("/home/Work", "x.txt", 1)]);
    end(&mut stage, ticket, false, 0);
    new_tab(&mut stage, "/many");
    assert_eq!(tabs(&stage).len(), 3);
    let label = tabs(&stage)[1].clone();
    stage.click(&format!("Close {label}"));
    stage.settle();
    works(&mut stage);
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage).len(), 2, "it waits until the search begins");
    let asked = works(&mut stage);
    let [oryn_ui::Work::Search { ticket, search }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (&search.name[..], search.folder.here()),
        ("x", Some("/home"))
    );
    stage.window.search_begins(&mut stage.ui, *ticket, Ok(0));
    bring(&mut stage, *ticket, vec![hit("/home/Work", "x.txt", 1)]);
    assert_eq!(tabs(&stage)[1], label);
    assert_eq!(stage.tiles(), ["x.txt"]);
}

#[test]
fn a_closed_tab_with_a_tag_follows_its_new_name() {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "tag:Red");
    press(&mut stage, "cmd-w");
    stage.window.tag_renamed(&mut stage.ui, "Red", "Hot");
    stage.send_key("cmd-shift-t");
    stage.frame();
    let asked = stage.window.next_list().expect("asked");
    assert_eq!(asked.place, oryn_ui::Place::At("tag:Hot".into()));
}

#[test]
fn only_the_last_twenty_tabs_are_kept() {
    let mut stage = Stage::new(Mode::List);
    for _ in 0..22 {
        new_tab(&mut stage, "/home/Work");
        press(&mut stage, "cmd-w");
    }
    for _ in 0..22 {
        press(&mut stage, "cmd-shift-t");
    }
    assert_eq!(stage.window.folders().count(), 21);
}
