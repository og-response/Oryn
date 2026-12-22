//! Going from folder to folder, tabs, and what changes in an open folder.

use std::time::{Duration, Instant};

use organza::{
    AccessNode, App, EditCommand, Event, FrameInfo, PointerButton, Rect, Role, point, size,
};
use oryn_ui::Mode;

use crate::stage::{COMMAND, SHIFT, Stage, folder};

/// A window with 25 tabs, of which those of `paths` come after the first and
/// the last is that of "Work".
fn many_tabs(paths: &[&str]) -> Stage {
    let mut stage = Stage::new(Mode::List);
    for path in paths {
        stage.key_with("t", COMMAND);
        stage.window.visit(*path);
        stage.settle();
    }
    for _ in paths.len()..24 {
        stage.key_with("t", COMMAND);
    }
    stage.window.visit("/home/Work");
    stage.settle();
    stage
}

/// Where the tabs are.
fn strip(stage: &Stage) -> Rect {
    stage.node(Role::Group, "Tabs").expect("the tabs").bounds
}

/// The tabs with this label that are in view.
fn tabs(stage: &Stage, label: &str) -> Vec<AccessNode> {
    let (mut nodes, room) = (stage.ui.access_tree(), strip(stage));
    let id = nodes.iter().find(|n| n.label == "Tabs").map(|n| n.id);
    nodes.retain(|n| n.parent == id && n.label == label);
    nodes.retain(|n| n.bounds.x >= room.x && n.bounds.right() <= room.right());
    nodes
}

#[test]
fn a_double_click_opens_a_folder_and_selects_nothing_in_it() {
    let mut stage = Stage::new(Mode::Grid);
    stage.double_click("Photos");
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
    assert!(stage.selected().is_empty());
}

#[test]
fn back_and_forward_go_through_the_folders_and_select_where_one_came_from() {
    let mut stage = Stage::new(Mode::List);
    assert!(!stage.button("Back").can_press, "there is no way back yet");
    stage.double_click("Work");
    stage.click("Back");
    assert_eq!(stage.selected(), ["Work"]);
    stage.click("Forward");
    assert!(stage.has_text("This folder is empty"));
    stage.press_with(PointerButton::Back, point(700., 400.));
    assert_eq!(stage.selected(), ["Work"]);
    stage.double_click("Photos");
    assert!(!stage.button("Forward").can_press, "another way was taken");
}

#[test]
fn the_way_up_selects_the_folder_it_came_from() {
    let mut stage = Stage::at(Mode::List, "/home/Photos");
    stage.key_with("up", COMMAND);
    assert_eq!(stage.selected(), ["Photos"]);
    stage.click("Disk");
    assert_eq!(stage.selected(), ["home"]);
    stage.window.visit("/home/Photos");
    stage.settle();
    stage.click("Disk");
    assert_eq!(stage.selected(), ["home"], "two folders up at once");

    // The path of a neighbour starts with that of this folder.
    stage.disk.push(("/home/Photos2", Vec::new()));
    stage.disk[2].1.push("2".into());
    for path in ["/home/Photos2", "/home/Photos"] {
        stage.window.visit(path);
        stage.settle();
    }
    assert!(stage.selected().is_empty());
}

#[test]
fn a_folder_that_does_not_open_leaves_the_window_where_it_is_and_says_why() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/gone");
    stage.settle();
    assert!(stage.has_text("No such folder"));
    assert_eq!(stage.tiles().len(), 5);
    assert!(!stage.button("Back").can_press);
    for control in ["Work", "Size", "Hide sidebar"] {
        stage.window.visit("/gone");
        stage.settle();
        stage.click(control);
        assert!(!stage.has_text("No such folder"), "after {control}");
    }
    for path in ["/gone", "/home"] {
        stage.window.visit(path);
        stage.settle();
    }
    assert!(!stage.has_text("No such folder"), "after a visit");
}

#[test]
fn an_answer_that_was_overtaken_by_another_is_not_shown() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/home/Photos");
    let slow = stage.window.next_list().expect("asked");
    stage.window.visit("/home/Work");
    stage.settle();
    let late = folder("/home/Photos", &["one.jpg".into()]);
    stage.window.listed(&mut stage.ui, slow.ticket, Ok(late));
    stage.settle();
    assert!(stage.has_text("This folder is empty"));
}

#[test]
fn a_tab_keeps_its_folder_its_selection_and_its_place() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.scroll(900.);
    let seen = stage.tiles();
    stage.click(&seen[10]);
    stage.key_with("t", COMMAND);
    stage.window.visit("/home");
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
    stage.click("many");
    assert_eq!(stage.tiles(), seen);
    assert_eq!(stage.selected(), [seen[10].clone()]);
    stage.click("Close home");
    assert!(
        stage.node(Role::Button, "Close many").is_none(),
        "the last tab stays"
    );
}

#[test]
fn what_changes_in_a_folder_is_shown_and_the_rest_stays_as_it_was() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.scroll(900.);
    let seen = stage.tiles();
    stage.click(&seen[10]);
    stage.click_with(&seen[12], COMMAND);
    assert!(stage.window.folders().eq(["/many"]));
    stage.window.changed("/home");
    assert!(stage.window.next_list().is_none(), "it is not open");
    stage.change("/many", |names| {
        names.retain(|name| *name != seen[12]);
        names.push("a new one.txt".into());
    });
    assert_eq!(stage.selected(), [seen[10].clone()]);
    assert!(stage.has_text("1 of 1,000 selected, 38 KB"));
    let now = stage.tiles();
    assert!(!now.contains(&seen[12]));
    assert_eq!(now[1..11], seen[..10], "it did not scroll");

    stage.disk.retain(|(path, _)| *path != "/many");
    stage.window.changed("/many");
    stage.settle();
    assert!(stage.tiles().is_empty());
    assert!(stage.has_text("This folder cannot be read any more"));
    assert!(stage.has_text("No such folder"));
}

#[test]
fn a_change_out_of_sight_draws_nothing() {
    let mut stage = Stage::at(Mode::Grid, "/many");
    stage.window.changed("/many");
    let request = stage.window.next_list().expect("it is read again");
    assert!(request.again);
    let mut names = stage.disk.pop().expect("it is the last one").1;
    names[999] = "file 1000.txt".into();
    let again = folder("/many", &names);
    stage
        .window
        .listed(&mut stage.ui, request.ticket, Ok(again));
    let info = FrameInfo {
        frame: 1,
        time: Instant::now(),
    };
    stage.window.frame(&mut stage.ui, &info);
    assert!(!stage.ui.wants_frame());
}

#[test]
fn a_folder_in_a_tab_behind_is_listed_again_only_when_the_tab_is_in_front() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("t", COMMAND);
    stage.window.visit("/many");
    stage.settle();
    stage.disk[1].1.push("d.txt".into());
    stage.window.changed("/home");
    assert!(stage.window.next_list().is_none());
    stage.click("home");
    assert!(stage.tiles().contains(&"d.txt".to_string()));
}

#[test]
fn the_folder_that_is_open_again_is_no_step() {
    let mut stage = Stage::new(Mode::List);
    stage.double_click("Work");
    stage.click("Back");
    stage.click("a.jpg");
    stage.click("Home");
    assert!(stage.button("Forward").can_press);
    assert_eq!(stage.selected(), ["a.jpg"]);
    stage.window.visit("/home");
    let request = stage.window.next_list().expect("asked");
    assert!(!request.again, "the user asked for it");
}

#[test]
fn back_gets_past_a_folder_that_is_gone() {
    let mut stage = Stage::new(Mode::List);
    stage.double_click("Photos");
    stage.window.visit("/home/Work");
    stage.settle();
    stage.disk.retain(|(path, _)| *path != "/home/Photos");
    stage.click("Back");
    assert!(stage.has_text("No such folder"));
    stage.click("Back");
    assert!(stage.window.folders().eq(["/home"]));
    assert!(!stage.button("Back").can_press);

    // The same the other way, and with one step alone.
    stage.double_click("Work");
    stage.click("Back");
    stage.disk.retain(|(path, _)| *path != "/home/Work");
    stage.click("Forward");
    assert!(!stage.button("Forward").can_press);
    stage.window.visit("/many");
    stage.settle();
    stage.disk.retain(|(path, _)| *path != "/home");
    stage.click("Back");
    assert!(!stage.button("Back").can_press);
}

#[test]
fn what_is_done_before_a_folder_comes_is_meant_for_the_one_on_the_screen() {
    let mut stage = Stage::new(Mode::List);
    let mut names = stage.disk[1].1.clone();
    names.push("Archive/".into());
    stage.window.changed("/home");
    let request = stage.window.next_list().expect("it is read again");
    stage.press(stage.middle("Work"));
    let home = folder("/home", &names);
    stage.window.listed(&mut stage.ui, request.ticket, Ok(home));
    stage.settle();
    assert_eq!(stage.tiles()[0], "Archive", "every row has moved");
    assert_eq!(stage.selected(), ["Work"]);

    stage.window.visit("/home/Photos");
    let request = stage.window.next_list().expect("asked");
    stage.key_with("f", COMMAND);
    stage.ui.edit(EditCommand::Insert("x".into()));
    let photos = folder("/home/Photos", &["one.jpg".into()]);
    stage
        .window
        .listed(&mut stage.ui, request.ticket, Ok(photos));
    stage.settle();
    assert_eq!(stage.tiles(), ["one.jpg"], "the search is over");
}

#[test]
fn a_new_tab_needs_a_folder_to_open() {
    let mut stage = Stage::new(Mode::List);
    stage.send_key("cmd-t");
    assert!(stage.window.next_list().is_some());
    // The new tab still waits for its folder, so there is nothing to open in another.
    stage.send_key("cmd-t");
    assert!(stage.window.next_list().is_none());
}

#[test]
fn every_tab_can_be_picked_however_many_there_are() {
    let mut stage = many_tabs(&[]);
    assert_eq!(tabs(&stage, "Work").len(), 1, "the tab in front");
    for control in ["Hide sidebar", "Show sidebar"] {
        stage.click(control);
        stage.frame();
        assert_eq!(tabs(&stage, "Work").len(), 1, "after {control}");
    }
    for width in [1200., 640.] {
        stage.ui.set_viewport(size(width, 420.), 2.);
        stage.settle();
        let front = tabs(&stage, "Work").len();
        assert_eq!(front, 1, "the tab in front, in a window {width} wide");
    }
    let others = tabs(&stage, "home");
    assert!(others.len() >= 3);
    stage.click_at(others[0].bounds.center());
    assert_eq!(stage.window.folders().count(), 25, "no tab was closed");
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn tabs_behind_close_one_by_one_at_the_same_place() {
    let mut stage = many_tabs(&["/home/Photos", "/many"]);
    let strip = strip(&stage);
    stage.ui.dispatch(Event::Scroll {
        pos: strip.center(),
        delta: point(-9000., 0.),
    });
    stage.settle();
    let at = stage.button("Close home").bounds.center();
    for closed in ["/home", "/home/Photos"] {
        assert!(stage.window.folders().any(|path| path == closed));
        stage.click_at(at);
        assert!(!stage.window.folders().any(|path| path == closed));
        // The next click is not a double click.
        stage.time += Duration::from_secs(2);
        stage.frame();
    }
}

#[test]
fn a_tab_closed_with_the_keyboard_leaves_the_keyboard_with_the_files() {
    let mut stage = Stage::at(Mode::List, "/home/Work");
    stage.key_with("t", COMMAND);
    stage.window.visit("/home");
    stage.settle();
    let close = stage.button("Close Work").id;
    stage.ui.focus_visible(close);
    stage.key("space");
    assert!(stage.window.folders().eq(["/home"]));
    assert!(stage.ui.focused().is_some());
    assert!(!stage.send_key("cmd-w"), "the last goes with the window");
}

#[test]
fn a_click_right_before_command_w_counts() {
    let mut stage = Stage::new(Mode::List);
    // Clicks, and leaves the next frame to come after the key.
    let click = |stage: &mut Stage, label: &str| {
        let pos = stage.button(label).bounds.center();
        stage.press(pos);
        stage.ui.dispatch(Event::MouseUp { pos });
    };
    click(&mut stage, "New tab");
    assert!(stage.send_key("cmd-w"), "it closes the new tab");
    assert_eq!(stage.window.folders().count(), 1);

    stage.key_with("t", COMMAND);
    stage.settle();
    click(&mut stage, "Close home");
    assert!(!stage.send_key("cmd-w"), "the last goes with the window");
    assert_eq!(stage.window.folders().count(), 1);
}

#[test]
fn the_arrow_keys_go_on_where_files_went() {
    let after = |first: usize, last: usize, key: &str| {
        let mut stage = Stage::at(Mode::List, "/many");
        let name = |i: usize| format!("file {i}.txt");
        stage.click(&name(first));
        stage.click_with(&name(last), SHIFT);
        let gone: Vec<String> = (first..=last).map(name).collect();
        // One after the other, as another program does it.
        for gone in gone {
            stage.change("/many", |names| names.retain(|name| *name != gone));
        }
        assert!(stage.selected().is_empty());
        stage.key(key);
        stage.selected()
    };
    assert_eq!(after(10, 10, "down"), ["file 11.txt"]);
    assert_eq!(after(10, 10, "up"), ["file 9.txt"]);
    assert_eq!(after(3, 7, "down"), ["file 8.txt"]);
    assert_eq!(after(3, 7, "up"), ["file 2.txt"]);
    assert_eq!(after(0, 0, "down"), ["file 1.txt"]);
    assert!(after(0, 0, "up").is_empty(), "nothing is above");
}

#[test]
fn the_arrow_keys_go_on_where_a_file_was_before_it_got_another_name() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.change("/home", |names| {
        for name in names.iter_mut().filter(|name| *name == "b.txt") {
            *name = "0.txt".into();
        }
    });
    stage.key("down");
    assert_eq!(stage.selected(), ["c.pdf"]);
}

#[test]
fn back_selects_nothing_where_the_selected_file_went() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.change("/home", |names| names.retain(|name| name != "b.txt"));
    stage.window.visit("/home/Work");
    stage.settle();
    stage.click("Back");
    assert_eq!(stage.tiles().len(), 4);
    assert!(stage.selected().is_empty());
}
