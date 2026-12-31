use organza::{AccessNode, Event, PointerButton, Role};
use oryn_ui::Mode;

use crate::closed::press;
use crate::stage::Stage;

fn walk(paths: &[&str]) -> Stage {
    let mut stage = Stage::new(Mode::List);
    for path in paths {
        stage.window.visit(*path);
        stage.settle();
    }
    stage
}

fn items(stage: &Stage) -> Vec<AccessNode> {
    let mut nodes = stage.ui.access_tree();
    nodes.retain(|n| n.role == Role::MenuItem);
    nodes
}

fn labels(stage: &Stage) -> Vec<String> {
    items(stage).into_iter().map(|n| n.label).collect()
}

fn list(stage: &mut Stage, button: &str) -> Vec<String> {
    let at = stage.button(button).bounds.center();
    stage.press_with(PointerButton::Secondary, at);
    stage.settle();
    labels(stage)
}

fn choose(stage: &mut Stage, index: usize) {
    let at = items(stage)[index].bounds.center();
    stage.click_at(at);
    stage.settle();
}

#[test]
fn a_right_click_on_back_lists_the_folders_and_goes_many_steps() {
    let mut stage = walk(&["/home/Photos", "/many", "/home/Work"]);
    assert_eq!(list(&mut stage, "Back"), ["many", "Photos", "home"]);
    choose(&mut stage, 1);
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
    assert_eq!(list(&mut stage, "Forward"), ["many", "Work"]);
    choose(&mut stage, 1);
    assert!(stage.tiles().is_empty());
    assert_eq!(list(&mut stage, "Back"), ["many", "Photos", "home"]);
}

#[test]
fn a_long_press_lists_the_folders_and_the_release_goes_nowhere() {
    let mut stage = walk(&["/home/Photos", "/many"]);
    let pos = stage.button("Back").bounds.center();
    stage.ui.dispatch(Event::MouseMove { pos });
    stage.ui.dispatch(Event::MouseDown { pos });
    stage.wait(100);
    assert!(items(&stage).is_empty());
    stage.wait(600);
    assert_eq!(labels(&stage), ["Photos", "home"]);
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.settle();
    assert_eq!(labels(&stage).len(), 2, "it stays open");
    choose(&mut stage, 1);
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn a_short_press_goes_one_step_and_lists_nothing() {
    let mut stage = walk(&["/home/Photos", "/many"]);
    stage.click("Back");
    stage.wait(1000);
    assert!(items(&stage).is_empty());
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn folders_of_one_name_say_where_they_are() {
    let mut stage = Stage::new(Mode::List);
    stage.disk.push(("/many/Photos", Vec::new()));
    for path in ["/home/Photos", "/many/Photos", "/"] {
        stage.window.visit(path);
        stage.settle();
    }
    let all = ["Photos (many)", "Photos (home)", "home"];
    assert_eq!(list(&mut stage, "Back"), all);
}

#[test]
fn a_folder_far_back_that_is_gone_leaves_the_list_and_the_others_stay() {
    let mut stage = walk(&["/home/Photos", "/many", "/home/Work"]);
    stage.disk.retain(|(path, _)| *path != "/home/Photos");
    list(&mut stage, "Back");
    choose(&mut stage, 1);
    assert!(stage.has_text("No such folder"));
    assert_eq!(list(&mut stage, "Back"), ["many", "home"]);
    stage.key("escape");
    stage.settle();
    stage.click("Back");
    stage.settle();
    assert_eq!(list(&mut stage, "Forward"), ["Work"]);
    choose(&mut stage, 0);
    stage.disk.retain(|(path, _)| *path != "/many");
    press(&mut stage, "alt-left");
    assert_eq!(list(&mut stage, "Back"), ["home"]);
    choose(&mut stage, 0);
    assert_eq!(list(&mut stage, "Forward"), ["Work"]);
    stage.disk.retain(|(path, _)| *path != "/home/Work");
    choose(&mut stage, 0);
    assert!(!stage.button("Forward").can_press);
}

#[test]
fn a_button_with_nowhere_to_go_lists_nothing_and_a_list_has_fifteen_at_most() {
    let mut stage = Stage::new(Mode::List);
    assert!(list(&mut stage, "Back").is_empty());
    for _ in 0..10 {
        stage.window.visit("/many");
        stage.settle();
        stage.window.visit("/home");
        stage.settle();
    }
    assert_eq!(list(&mut stage, "Back").len(), 15);
}
