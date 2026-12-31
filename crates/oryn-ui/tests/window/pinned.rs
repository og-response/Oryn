use organza::{PointerButton, Role};
use oryn_ui::{Mode, Work};

use crate::closed::{new_tab, press};
use crate::search::{tabs, works};
use crate::stage::{COMMAND, Stage};

fn menu(stage: &mut Stage, tab: &str, item: &str) {
    let at = stage.button(tab).bounds.center();
    stage.press_with(PointerButton::Secondary, at);
    stage.settle();
    let item = stage.node(Role::MenuItem, item).expect("in the menu");
    stage.click_at(item.bounds.center());
    stage.settle();
}

fn items(stage: &mut Stage, tab: &str) -> Vec<String> {
    let at = stage.button(tab).bounds.center();
    stage.press_with(PointerButton::Secondary, at);
    stage.settle();
    let mut nodes = stage.ui.access_tree();
    nodes.retain(|n| n.role == Role::MenuItem);
    stage.key("escape");
    stage.settle();
    nodes.into_iter().map(|n| n.label).collect()
}

fn kept(stage: &mut Stage) -> [Vec<String>; 2] {
    match &works(stage)[..] {
        [Work::KeepPins(pins)] => pins.clone(),
        other => panic!("{other:?}"),
    }
}

fn sides(left: &[&str], right: &[&str]) -> [Vec<String>; 2] {
    [left, right].map(|side| side.iter().map(|path| path.to_string()).collect())
}

fn three() -> Stage {
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/home/Work");
    new_tab(&mut stage, "/home/Photos");
    works(&mut stage);
    stage
}

#[test]
fn a_pinned_tab_goes_to_the_front_and_cannot_be_closed() {
    let mut stage = three();
    menu(&mut stage, "Photos", "Pin the tab");
    assert_eq!(tabs(&stage), ["Photos, pinned", "home", "Work"]);
    assert_eq!(kept(&mut stage), sides(&["/home/Photos"], &[]));
    assert!(stage.node(Role::Button, "Close Photos").is_none());
    press(&mut stage, "cmd-w");
    assert_eq!(tabs(&stage).len(), 3);
    assert!(stage.has_text("This tab is pinned. Unpin it to close it."));
    menu(&mut stage, "Work", "Pin the tab");
    assert_eq!(tabs(&stage), ["Photos, pinned", "Work, pinned", "home"]);
    assert_eq!(stage.tiles().len(), 2, "the tab in front is the same");
    works(&mut stage);
    menu(&mut stage, "Photos, pinned", "Unpin the tab");
    assert_eq!(tabs(&stage), ["Work, pinned", "Photos", "home"]);
    assert_eq!(kept(&mut stage), sides(&["/home/Work"], &[]));
}

#[test]
fn the_menu_of_a_tab_has_what_can_be_done_with_it() {
    let mut stage = Stage::new(Mode::List);
    assert_eq!(items(&mut stage, "home"), ["Pin the tab"]);
    new_tab(&mut stage, "/home/Work");
    let all = [
        "Pin the tab",
        "Close the tab",
        "Close the other tabs",
        "Close the tabs to the right",
    ];
    assert_eq!(items(&mut stage, "home"), all);
    assert_eq!(items(&mut stage, "Work"), all[..3]);
    menu(&mut stage, "home", "Pin the tab");
    let pinned = [
        "Unpin the tab",
        "Close the other tabs",
        "Close the tabs to the right",
    ];
    assert_eq!(items(&mut stage, "home, pinned"), pinned);
    menu(&mut stage, "Work", "Close the tab");
    let last = ["Unpin the tab", "Reopen closed tab"];
    assert_eq!(items(&mut stage, "home, pinned"), last);
}

#[test]
fn closing_the_other_tabs_leaves_the_pinned_ones() {
    let mut stage = three();
    menu(&mut stage, "Photos", "Pin the tab");
    new_tab(&mut stage, "/many");
    assert_eq!(tabs(&stage), ["Photos, pinned", "many", "home", "Work"]);
    menu(&mut stage, "home", "Close the other tabs");
    assert_eq!(tabs(&stage), ["Photos, pinned", "home"]);
    assert_eq!(stage.tiles().len(), 5, "it came to the front");
    press(&mut stage, "cmd-shift-t");
    press(&mut stage, "cmd-shift-t");
    assert_eq!(tabs(&stage), ["Photos, pinned", "many", "home", "Work"]);
}

#[test]
fn closing_the_tabs_to_the_right_keeps_the_tab_in_front_if_it_stays() {
    let mut stage = three();
    stage.click("home");
    stage.settle();
    menu(&mut stage, "Work", "Close the tabs to the right");
    assert_eq!(tabs(&stage), ["home", "Work"]);
    assert_eq!(stage.tiles().len(), 5);
    stage.click("Work");
    stage.settle();
    menu(&mut stage, "home", "Close the tabs to the right");
    assert_eq!(tabs(&stage), ["home"]);
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn a_pinned_tab_goes_elsewhere_and_back_to_its_folder() {
    let mut stage = three();
    menu(&mut stage, "home", "Pin the tab");
    stage.click("home, pinned");
    stage.settle();
    stage.double_click("Work");
    assert_eq!(tabs(&stage)[0], "home, pinned", "it keeps its name");
    stage.click("Photos");
    stage.settle();
    menu(&mut stage, "home, pinned", "Back to the pinned folder");
    assert_eq!(stage.tiles().len(), 5);
    assert!(!items(&mut stage, "home, pinned").contains(&"Back to the pinned folder".into()));
}

#[test]
fn pinned_tabs_come_back_and_are_listed_only_when_they_are_picked() {
    let mut stage = Stage::new(Mode::List);
    let pins = sides(&["/home/Work", "/home/Photos"], &["/many"]);
    stage.window.open_pins(&mut stage.ui, pins);
    stage.frame();
    assert!(stage.window.next_list().is_none());
    assert_eq!(tabs(&stage), ["Work, pinned", "Photos, pinned", "home"]);
    assert_eq!(stage.tiles().len(), 5, "the folder of before is in front");
    stage.click("Photos, pinned");
    stage.settle();
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
    assert!(!stage.button("Forward").can_press);
    works(&mut stage);
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.key("tab");
    assert_eq!(tabs(&stage)[0], "many, pinned");
    assert_eq!(works(&mut stage), []);
}

#[test]
fn the_pins_of_a_pane_that_is_not_open_are_kept() {
    let mut stage = Stage::new(Mode::List);
    let pins = sides(&[], &["/many"]);
    stage.window.open_pins(&mut stage.ui, pins);
    stage.frame();
    menu(&mut stage, "home", "Pin the tab");
    assert_eq!(kept(&mut stage), sides(&["/home"], &["/many"]));
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.key("tab");
    menu(&mut stage, "home", "Pin the tab");
    assert_eq!(kept(&mut stage), sides(&["/home"], &["/many", "/home"]));
}

#[test]
fn the_folder_of_before_is_not_open_twice_when_it_is_pinned() {
    let mut stage = Stage::new(Mode::List);
    let pins = sides(&["/home/Work", "/home"], &[]);
    stage.window.open_pins(&mut stage.ui, pins);
    stage.frame();
    assert_eq!(tabs(&stage), ["Work, pinned", "home, pinned"]);
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn a_pinned_folder_that_is_gone_opens_the_nearest_one_and_stays_pinned() {
    let mut stage = Stage::new(Mode::List);
    let pins = sides(&["/home/Gone"], &[]);
    stage.window.open_pins(&mut stage.ui, pins);
    stage.frame();
    stage.click("Gone, pinned");
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
    let told = "Gone cannot be opened any more. This is the nearest folder.";
    assert!(stage.has_text(told));
    menu(&mut stage, "home", "Pin the tab");
    assert_eq!(kept(&mut stage), sides(&["/home/Gone", "/home"], &[]));
}

#[test]
fn a_tab_that_was_never_shown_can_be_closed_and_comes_back() {
    let mut stage = Stage::new(Mode::List);
    let pins = sides(&["/home/Photos"], &[]);
    stage.window.open_pins(&mut stage.ui, pins);
    stage.frame();
    menu(&mut stage, "Photos, pinned", "Unpin the tab");
    let names = tabs(&stage);
    assert_eq!(
        names,
        ["Photos", "home"],
        "it has a name before it is listed"
    );
    stage.click("Close Photos");
    stage.settle();
    press(&mut stage, "cmd-shift-t");
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn a_new_tab_from_a_pinned_one_comes_after_all_that_are_pinned() {
    let mut stage = three();
    menu(&mut stage, "home", "Pin the tab");
    menu(&mut stage, "Work", "Pin the tab");
    stage.click("home, pinned");
    stage.settle();
    new_tab(&mut stage, "/many");
    let all = ["home, pinned", "Work, pinned", "many", "Photos"];
    assert_eq!(tabs(&stage), all);
}
