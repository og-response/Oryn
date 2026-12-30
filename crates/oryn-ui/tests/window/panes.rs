//! Two panes: which one is active, and what each keeps for itself.

use organza::style::{Display, LengthPercentage};
use organza::{
    AccessNode, AccessValue, EditCommand, Event, KeyModifiers, NodeId, Point, PointerButton, Role,
    point, size,
};
use oryn_ui::{FileView, Mode, OtherPane, Outcome, Place, Selected, Theme, View, Work};

use crate::stage::{COMMAND, SHIFT, Stage, folder, picture};
use crate::view::press_hidden_key;

/// A window with "/home" in the left pane and "Photos" in the right one, which
/// is active.
fn two(mode: Mode) -> Stage {
    let mut stage = Stage::new(mode);
    toggle(&mut stage);
    stage.key("tab");
    stage.window.visit("/home/Photos");
    stage.settle();
    stage
}

fn toggle(stage: &mut Stage) {
    stage.key_with("\\", COMMAND);
}

/// The side of the active pane, or none when there is one pane.
fn active(stage: &Stage) -> Option<&'static str> {
    let is = |side: &&str| {
        let label = format!("The {side} pane, active");
        stage.node(Role::Group, &label).is_some()
    };
    ["left", "right"].into_iter().find(is)
}

fn names(tiles: Vec<AccessNode>) -> Vec<String> {
    tiles.into_iter().map(|n| n.label).collect()
}

fn tiles(stage: &Stage, side: &str) -> Vec<String> {
    names(stage.tiles_in(&stage.side(side)))
}

fn selected(stage: &Stage, side: &str) -> Vec<String> {
    let mut tiles = stage.tiles_in(&stage.side(side));
    tiles.retain(|n| n.selected);
    names(tiles)
}

fn tile(stage: &Stage, side: &str, name: &str) -> AccessNode {
    let mut tiles = stage.tiles_in(&stage.side(side)).into_iter();
    tiles.find(|n| n.label == name).expect("the file")
}

/// A button in the group of a pane, such as the title of a column.
fn title(stage: &Stage, side: &str, label: &str) -> AccessNode {
    let group = stage.side(side).parent;
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.parent == group && n.label == label)
        .expect("the title")
}

/// The folder in the path at the top.
fn path(stage: &Stage) -> String {
    let path = stage.node(Role::Group, "Path").expect("the path").id;
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.parent == Some(path) && n.label != "Type a path");
    tree.pop().expect("a folder").label
}

fn resize(stage: &mut Stage, width: f32) {
    stage.ui.set_viewport(size(width, 800.), 2.);
    stage.settle();
}

fn made(folder: &str, names: &[&str]) -> Outcome {
    Outcome {
        words: "Copied".into(),
        made: Some(Selected {
            folder: folder.into(),
            names: names.iter().map(|name| name.to_string()).collect(),
        }),
        ..Outcome::default()
    }
}

#[test]
fn the_first_time_the_new_pane_has_the_same_folder_and_view_and_nothing_else() {
    let mut stage = Stage::new(Mode::List);
    assert_eq!(active(&stage), None);
    assert!(stage.window.other().is_none(), "it starts with one pane");
    stage.double_click("Photos");
    stage.click("Back");
    stage.click("Size");
    stage.click("a.jpg");
    stage.key_with("t", COMMAND);
    stage.click("home");
    let before = stage.tiles();
    stage.click("Two panes");
    let button = stage.button("Two panes");
    assert_eq!(button.value, AccessValue::Toggled(true));
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(tiles(&stage, "left"), before);
    assert_eq!(tiles(&stage, "right"), before);
    let (left, right) = (stage.side("left").bounds, stage.side("right").bounds);
    assert!(left.right() <= right.x);
    assert!((left.w - right.w).abs() < 2., "each has half");
    assert_eq!(selected(&stage, "left"), ["a.jpg"]);
    assert!(selected(&stage, "right").is_empty());
    assert!(stage.button("Forward").can_press);
    assert_eq!(stage.window.folders().count(), 3);
    let view = stage.window.file_view();
    assert_eq!(stage.window.other().map(|other| other.files), Some(view));

    stage.key("tab");
    assert_eq!(active(&stage), Some("right"));
    assert!(!stage.button("Back").can_press && !stage.button("Forward").can_press);
    assert!(stage.node(Role::Button, "Close home").is_none(), "one tab");
}

#[test]
fn off_leaves_the_active_pane_and_on_brings_both_back_as_they_were() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.scroll(3000.);
    let left = stage.tiles()[8].clone();
    stage.click(&left);
    toggle(&mut stage);
    stage.key("tab");
    stage.key_with("t", COMMAND);
    stage.scroll(900.);
    let right = stage.tiles()[8].clone();
    stage.click(&right);
    let both = [tiles(&stage, "left"), tiles(&stage, "right")];
    let half = stage.files().bounds.w;

    stage.click("Two panes");
    assert_eq!(active(&stage), None);
    assert_eq!(stage.tiles(), both[1], "it did not scroll");
    assert_eq!(stage.selected(), std::slice::from_ref(&right));
    assert!(stage.files().bounds.w > half + 200.);
    stage.key("down");
    stage.key("up");
    assert_eq!(
        stage.selected(),
        std::slice::from_ref(&right),
        "it has the keyboard"
    );

    // Also when a button that goes had it.
    stage.click("Two panes");
    let button = stage.button("Two panes").id;
    stage.ui.focus_visible(button);
    resize(&mut stage, 800.);
    assert_eq!(stage.ui.focused(), Some(stage.files().id));
    resize(&mut stage, 1200.);
    toggle(&mut stage);

    stage.click("Two panes");
    assert_eq!(active(&stage), Some("right"));
    assert_eq!([tiles(&stage, "left"), tiles(&stage, "right")], both);
    assert_eq!(selected(&stage, "left"), [left]);
    assert_eq!(selected(&stage, "right"), [right]);
    assert!(stage.node(Role::Button, "Close many").is_some(), "its tabs");
}

#[test]
fn each_pane_has_its_own_view_sort_and_search() {
    let mut stage = two(Mode::List);
    stage.key_with("2", COMMAND);
    assert!(stage.node(Role::PopUpButton, "View: Grid").is_some());
    stage.key_with("f", COMMAND);
    stage.type_text("two");
    assert_eq!(tiles(&stage, "right"), ["two.jpg"]);
    assert_eq!(tiles(&stage, "left").len(), 5);
    let below = stage.side("left").bounds;
    stage.click_at(point(below.x + 30., below.bottom() - 20.));
    assert!(stage.node(Role::PopUpButton, "View: List").is_some());
    assert_eq!(stage.window.file_view().mode, Mode::List);
    let search = stage.node(Role::TextField, "Search").expect("the search");
    assert_eq!(search.value, AccessValue::Text(String::new()));
    assert_eq!(path(&stage), "home");
    assert!(stage.has_text("5 items"));
    stage.key("tab");
    assert_eq!(tiles(&stage, "right"), ["two.jpg"]);
    assert_eq!(path(&stage), "Photos");
}

#[test]
fn tab_goes_to_the_other_pane_only_from_the_files_of_two() {
    let mut stage = Stage::new(Mode::List);
    let list = stage.files().id;
    stage.key("tab");
    assert!(stage.ui.focused().is_some_and(|focused| focused != list));

    let mut stage = two(Mode::List);
    for side in ["left", "right"] {
        stage.key("tab");
        assert_eq!(active(&stage), Some(side));
        assert_eq!(stage.ui.focused(), Some(stage.side(side).id));
    }
    // From the search and from a button it goes to the next control.
    stage.key_with("f", COMMAND);
    stage.key("tab");
    assert!(stage.button("New folder").focused);
    stage.key("tab");
    assert!(!stage.button("New folder").focused);
    assert_eq!(active(&stage), Some("right"));
}

/// The controls of the window in their order, without those of the pane on `side`.
fn stops(stage: &Stage, side: &str) -> Vec<NodeId> {
    let passed = stage.side(side).parent;
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.focusable && !n.disabled && n.parent != passed);
    tree.into_iter().map(|n| n.id).collect()
}

#[test]
fn tab_and_shift_tab_pass_the_pane_that_is_not_active() {
    for (side, other) in [("left", "right"), ("right", "left")] {
        let mut stage = two(Mode::List);
        if side == "left" {
            stage.key("tab");
        }
        let list = stage.files().id;
        let mut round = stops(&stage, other);
        let at = round.iter().position(|&id| id == list).expect("the files");
        assert!(title(&stage, side, "Size").id == round[at - 1]);
        // From the control after the files, all the way round to them.
        round.rotate_left(at + 1);
        stage.ui.focus_visible(round[0]);
        for &stop in &round[1..] {
            stage.key("tab");
            assert_eq!(stage.ui.focused(), Some(stop), "{side}");
        }
        assert_eq!(active(&stage), Some(side));
        // And back again.
        for &stop in round[..round.len() - 1].iter().rev() {
            stage.key_with("tab", SHIFT);
            assert_eq!(stage.ui.focused(), Some(stop), "{side}");
        }
        assert_eq!(active(&stage), Some(side));
        stage.key_with("tab", SHIFT);
        assert_eq!(stage.ui.focused(), Some(list));
        // The files that have the focus are those that the keys are for.
        stage.key("down");
        assert_eq!(selected(&stage, side).len(), 1);
        assert!(selected(&stage, other).is_empty());
    }
}

#[test]
fn a_focus_that_is_lost_comes_back_to_the_active_pane() {
    let mut stage = two(Mode::List);
    stage.key("tab");
    // As when the control that had it goes.
    stage.ui.blur();
    stage.settle();
    stage.key_with("tab", SHIFT);
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(stage.ui.focused(), Some(title(&stage, "left", "Size").id));
}

#[test]
fn a_pane_that_was_passed_takes_a_click() {
    let mut stage = two(Mode::List);
    stage.key_with("tab", SHIFT);
    stage.click_at(tile(&stage, "left", "b.txt").bounds.center());
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(selected(&stage, "left"), ["b.txt"]);
}

#[test]
fn passing_a_pane_leaves_its_scroll() {
    let mut stage = Stage::at(Mode::List, "/many");
    toggle(&mut stage);
    stage.scroll(3000.);
    let seen = tiles(&stage, "left");
    stage.key("tab");
    for _ in 0..40 {
        stage.key_with("tab", SHIFT);
    }
    assert_eq!(tiles(&stage, "left"), seen);
    assert_eq!(active(&stage), Some("right"));
}

#[test]
fn the_focus_of_a_screen_reader_makes_a_pane_active() {
    let mut stage = two(Mode::List);
    let list = stage.side("left").id;
    stage.ui.focus(list);
    stage.settle();
    assert_eq!(active(&stage), Some("left"));
    let name = title(&stage, "right", "Name").id;
    stage.ui.focus(name);
    // At once, with no frame between.
    stage.send_key("f7");
    stage.settle();
    assert_eq!(active(&stage), None, "a dialog is open");
    stage.key("escape");
    assert_eq!(active(&stage), Some("right"));
}

#[test]
fn a_press_in_the_other_pane_makes_it_active_and_then_acts() {
    let mut stage = two(Mode::List);
    stage.click_at(tile(&stage, "left", "b.txt").bounds.center());
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(selected(&stage, "left"), ["b.txt"]);
    assert_eq!(path(&stage), "home");
    let fill = |stage: &Stage| {
        let file = tile(stage, "left", "b.txt").id;
        stage.ui.paint(file).expect("its look").bg
    };
    let strong = fill(&stage);

    // An empty place takes the selection away in its own pane alone.
    let right = stage.side("right").bounds;
    let below = point(right.x + 40., right.bottom() - 40.);
    stage.click_at(below);
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(selected(&stage, "left"), ["b.txt"]);
    assert_ne!(fill(&stage), strong, "the keys are not for this one");

    // The title of a column sorts its own pane, and so it does from the keyboard.
    stage.click_at(title(&stage, "left", "Size").bounds.center());
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(tiles(&stage, "left")[2..], ["b.txt", "a.jpg", "c.pdf"]);
    assert_eq!(tiles(&stage, "right"), ["one.jpg", "two.jpg"]);
    let other = title(&stage, "right", "Name").id;
    stage.ui.focus_visible(other);
    stage.key("space");
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(tiles(&stage, "right"), ["two.jpg", "one.jpg"]);
    assert_eq!(stage.ui.focused(), Some(other), "it goes on from there");

    // Beside the titles.
    let size = title(&stage, "left", "Size").bounds;
    stage.click_at(point(size.right() + 10., size.center().y));
    assert_eq!(active(&stage), Some("left"));

    let one = tile(&stage, "right", "one.jpg").bounds.center();
    stage.press_with(PointerButton::Secondary, one);
    assert!(stage.node(Role::Menu, "Selected files").is_some());
    stage.key("escape");
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(selected(&stage, "right"), ["one.jpg"]);
}

#[test]
fn a_screen_reader_can_press_a_file_of_the_other_pane() {
    let mut stage = two(Mode::Grid);
    let file = tile(&stage, "left", "b.txt").id;
    assert!(stage.ui.access_press(file));
    stage.settle();
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(selected(&stage, "left"), ["b.txt"]);
    stage.key("down");
    assert_eq!(active(&stage), Some("left"));
}

#[test]
fn a_folder_that_comes_late_to_the_other_pane_changes_that_pane_alone() {
    let mut stage = two(Mode::List);
    stage.window.visit("/many");
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    stage.key_with("f", COMMAND);
    stage.type_text("b");
    let many: Vec<String> = (0..1000).map(|i| format!("file {i}.txt")).collect();
    let many = folder("/many", &many);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(many));
    stage.frame();
    assert_eq!(tiles(&stage, "right")[0], "file 0.txt");
    assert_eq!(active(&stage), Some("left"));
    assert_eq!(path(&stage), "home");
    assert!(stage.ui.focused_input().is_some(), "the search goes on");
    stage.type_text(".txt");
    assert_eq!(tiles(&stage, "left"), ["b.txt"]);

    // One that does not open is told where it was asked for.
    stage.key("escape");
    stage.window.visit("/gone");
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    let gone = Err("No such folder".into());
    stage.window.listed(&mut stage.ui, late.ticket, gone);
    stage.settle();
    assert!(!stage.has_text("No such folder"));
    stage.key("tab");
    assert!(stage.has_text("No such folder"));
}

#[test]
fn a_late_folder_leaves_the_scroll_of_the_active_pane() {
    let mut stage = two(Mode::List);
    stage.window.visit("/home/Work");
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    stage.window.visit("/many");
    stage.settle();
    stage.scroll(3000.);
    let seen = stage.tiles();
    let work = folder("/home/Work", &[]);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(work));
    stage.settle();
    assert_eq!(stage.tiles(), seen);
    assert!(tiles(&stage, "right").is_empty());
}

#[test]
fn a_folder_that_comes_to_a_hidden_pane_is_there_when_it_comes_back() {
    let mut stage = two(Mode::List);
    stage.window.visit("/many");
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    toggle(&mut stage);
    let names: Vec<String> = (0..50).map(|i| format!("file {i}.txt")).collect();
    let many = folder("/many", &names);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(many));
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
    toggle(&mut stage);
    assert_eq!(tiles(&stage, "right")[0], "file 0.txt");

    // The way back leads to where it was left.
    let mut stage = two(Mode::List);
    stage.window.visit("/many");
    stage.settle();
    stage.scroll(3000.);
    let seen = stage.tiles();
    stage.window.visit("/home/Work");
    stage.settle();
    stage.send_key("cmd-[");
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    toggle(&mut stage);
    let many = folder("/many", &stage.disk[4].1);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(many));
    stage.settle();
    toggle(&mut stage);
    assert_eq!(tiles(&stage, "right"), seen);
}

#[test]
fn both_panes_show_what_changes_and_a_hidden_one_does_when_it_comes_back() {
    let mut stage = two(Mode::List);
    stage.change("/home", |names| names.push("d.txt".into()));
    assert!(tiles(&stage, "left").contains(&"d.txt".into()));
    stage.change("/home/Photos", |names| names.push("three.jpg".into()));
    assert_eq!(tiles(&stage, "right").len(), 3);
    assert_eq!(active(&stage), Some("right"));

    toggle(&mut stage);
    let folders: Vec<_> = stage.window.folders().collect();
    assert_eq!(folders, ["/home/Photos"], "nobody sees the other");
    stage.disk[1].1.push("e.txt".into());
    stage.window.changed("/home");
    assert!(stage.window.next_list().is_none());
    toggle(&mut stage);
    assert!(tiles(&stage, "left").contains(&"e.txt".into()));
}

#[test]
fn what_is_copied_into_the_other_pane_is_selected_there() {
    let mut stage = two(Mode::List);
    stage.click("one.jpg");
    stage.disk[1].1.push("one.jpg".into());
    let outcome = made("/home", &["one.jpg"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert_eq!(selected(&stage, "left"), ["one.jpg"]);
    assert_eq!(selected(&stage, "right"), ["one.jpg"]);
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(path(&stage), "Photos");
    assert!(stage.has_text("Copied"));
    // Those that were there already are found without a change.
    let outcome = made("/home", &["b.txt"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert_eq!(selected(&stage, "left"), ["b.txt"]);
}

#[test]
fn two_panes_on_one_folder_keep_their_own_selection() {
    let mut stage = Stage::new(Mode::List);
    toggle(&mut stage);
    stage.click_at(tile(&stage, "right", "b.txt").bounds.center());
    assert!(selected(&stage, "left").is_empty());
    stage.change("/home", |names| names.push("d.txt".into()));
    assert_eq!(tiles(&stage, "left"), tiles(&stage, "right"));
    assert_eq!(tiles(&stage, "left").len(), 6);
    // New files are selected in the active one, whichever is listed first.
    stage.disk[1].1.push("e.txt".into());
    let outcome = made("/home", &["e.txt"]);
    stage.window.worked(&mut stage.ui, outcome);
    let asked: Vec<_> = std::iter::from_fn(|| stage.window.next_list()).collect();
    assert_eq!(asked.len(), 2);
    for request in asked.iter().rev() {
        let home = folder("/home", &stage.disk[1].1);
        stage.window.listed(&mut stage.ui, request.ticket, Ok(home));
        stage.frame();
    }
    assert_eq!(selected(&stage, "right"), ["e.txt"]);
    assert!(selected(&stage, "left").is_empty());
}

#[test]
fn a_narrow_window_shows_the_active_pane_and_a_wide_one_both() {
    let mut stage = two(Mode::List);
    stage.click("two.jpg");
    let shown =
        |stage: &Stage| ["Places", "Details"].map(|label| stage.node(Role::Group, label).is_some());
    for (width, two, beside) in [
        (1440., true, [true, true]),
        (1200., true, [true, false]),
        (1000., true, [false, false]),
        (860., false, [true, false]),
        (640., false, [false, false]),
        (1440., true, [true, true]),
    ] {
        resize(&mut stage, width);
        assert_eq!(active(&stage), two.then_some("right"), "at {width}");
        assert_eq!(shown(&stage), beside, "at {width}");
        assert_eq!(stage.selected(), ["two.jpg"], "at {width}");
        if two {
            for side in ["left", "right"] {
                assert!(stage.side(side).bounds.w >= 430., "at {width}");
            }
        }
        let button = stage.node(Role::Button, "Two panes");
        assert_eq!(button.is_some(), two, "at {width}");
        let details = stage.node(Role::Button, "Details");
        assert_eq!(details.is_some(), beside[1], "at {width}");
    }
    // There they can be turned off, but not on.
    let narrow = "The window is too narrow for two panes";
    resize(&mut stage, 700.);
    toggle(&mut stage);
    assert!(!stage.has_text(narrow));
    assert_eq!(stage.window.other().map(|other| other.shown), Some(false));
    toggle(&mut stage);
    assert!(stage.has_text(narrow));
    resize(&mut stage, 1440.);
    assert_eq!(active(&stage), None);
}

#[test]
fn another_theme_keeps_both_panes_as_they_are() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.scroll(3000.);
    toggle(&mut stage);
    stage.key("tab");
    stage.scroll(900.);
    let name = stage.tiles()[10].clone();
    stage.click(&name);
    let both = [tiles(&stage, "left"), tiles(&stage, "right")];
    let light = View {
        theme: Theme::Light,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, light);
    stage.settle();
    assert_eq!(active(&stage), Some("right"));
    assert_eq!([tiles(&stage, "left"), tiles(&stage, "right")], both);
    assert_eq!(selected(&stage, "right"), std::slice::from_ref(&name));
    // Also while one is hidden.
    toggle(&mut stage);
    let view = stage.window.view();
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert_eq!(stage.selected(), [name]);
    toggle(&mut stage);
    assert_eq!([tiles(&stage, "left"), tiles(&stage, "right")], both);
    stage.key("tab");
    assert_eq!(active(&stage), Some("left"));
}

#[test]
fn escape_is_for_the_active_pane() {
    let mut stage = two(Mode::List);
    stage.click("one.jpg");
    stage.click_at(tile(&stage, "left", "b.txt").bounds.center());
    stage.key_with("f", COMMAND);
    stage.type_text("b");
    stage.key("escape");
    assert_eq!(tiles(&stage, "left").len(), 5);
    assert_eq!(stage.ui.focused(), Some(stage.side("left").id));
    stage.key("down");
    stage.key("escape");
    assert!(selected(&stage, "left").is_empty());
    assert_eq!(selected(&stage, "right"), ["one.jpg"]);

    // Right after a press in the other pane, with no frame between.
    let pos = tile(&stage, "right", "two.jpg").bounds.center();
    stage.press(pos);
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.key("escape");
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(stage.ui.focused(), Some(stage.side("right").id));
    assert!(selected(&stage, "right").is_empty());

    // A press on a control leaves the keyboard with the active pane.
    stage.click("Two panes");
    stage.click("Two panes");
    assert_eq!(stage.ui.focused(), Some(stage.side("right").id));
}

#[test]
fn what_is_typed_before_a_press_in_the_other_pane_is_for_the_pane_before() {
    let mut stage = two(Mode::List);
    stage.key_with("f", COMMAND);
    stage.ui.edit(EditCommand::Insert("two".into()));
    stage.press(tile(&stage, "left", "b.txt").bounds.center());
    stage.settle();
    assert_eq!(tiles(&stage, "right"), ["two.jpg"]);
    assert_eq!(selected(&stage, "left"), ["b.txt"]);
}

#[test]
fn closing_goes_through_the_tabs_of_the_active_pane_alone() {
    let mut stage = two(Mode::List);
    stage.key_with("t", COMMAND);
    stage.key("tab");
    stage.key_with("t", COMMAND);
    stage.key_with("t", COMMAND);
    assert_eq!(stage.window.folders().count(), 5);
    stage.key("tab");
    assert!(!stage.closes_the_window());
    stage.settle();
    assert_eq!(stage.window.folders().count(), 4);
    assert!(stage.closes_the_window(), "the last tab of the active pane");
    assert_eq!(stage.window.folders().count(), 4);
    // With one pane the tabs of the hidden one are out of reach.
    toggle(&mut stage);
    assert!(stage.closes_the_window());
    toggle(&mut stage);
    assert_eq!(stage.window.folders().count(), 4);
}

#[test]
fn both_panes_have_pictures_and_the_preview_goes_with_the_active_one() {
    let mut stage = two(Mode::Grid);
    resize(&mut stage, 1440.);
    stage.click("one.jpg");
    let mut made = stage.make_pictures();
    made.sort();
    let right = ["a.jpg 224x152", "one.jpg 224x152", "one.jpg 454x302"];
    assert_eq!(made, [&right[..], &["two.jpg 224x152"]].concat());
    assert_eq!(stage.pictures(), 4);
    stage.key("tab");
    assert_eq!(stage.pictures(), 3, "nothing is selected here");
    assert!(stage.node(Role::Heading, "one.jpg").is_none());
    stage.click_at(tile(&stage, "left", "a.jpg").bounds.center());
    assert_eq!(stage.make_pictures(), ["a.jpg 454x302"]);

    // The file with the same number in the other folder is another one.
    stage
        .disk
        .push(("/more", vec!["x.jpg".into(), "y.jpg".into()]));
    stage.window.visit("/more");
    stage.settle();
    stage.key("down");
    stage.make_pictures();
    stage.click("one.jpg");
    assert_eq!(stage.make_pictures(), ["one.jpg 454x302"]);
    stage.click("x.jpg");
    assert_eq!(stage.make_pictures(), ["x.jpg 454x302"]);

    // Another screen has those of both made again.
    stage.ui.set_viewport(stage.ui.viewport(), 1.);
    stage.settle();
    assert_eq!(stage.make_pictures().len(), 5);

    // A picture that comes for a pane that is hidden by then is dropped.
    stage.change("/home/Photos", |names| names.push("three.jpg".into()));
    let asked = stage.window.next_picture().expect("the new file");
    toggle(&mut stage);
    let ui = &mut stage.ui;
    stage.window.pictured(ui, asked.ticket, picture());
    assert_eq!(stage.pictures(), 3);
}

#[test]
fn two_panes_ask_for_no_frame_at_rest() {
    let mut stage = two(Mode::Grid);
    stage.frame();
    assert!(!stage.ui.wants_frame());
}

#[test]
fn copy_and_move_start_in_the_folder_of_the_other_pane_while_it_is_shown() {
    let mut stage = two(Mode::List);
    stage.click("one.jpg");
    let starts = |stage: &mut Stage, key: &str| {
        stage.key(key);
        let start = crate::send::path(stage);
        stage.key("escape");
        start
    };
    assert_eq!(starts(&mut stage, "f5"), "/home");
    assert_eq!(starts(&mut stage, "f6"), "/home");
    toggle(&mut stage);
    assert_eq!(starts(&mut stage, "f5"), "/home/Photos", "it is hidden");
    toggle(&mut stage);
    resize(&mut stage, 700.);
    assert_eq!(starts(&mut stage, "f6"), "/home/Photos", "it has no room");
    resize(&mut stage, 1200.);
    // Nothing can be put into a folder that is gone.
    stage.disk.retain(|(path, _)| *path != "/home");
    stage.window.changed("/home");
    stage.settle();
    assert_eq!(starts(&mut stage, "f5"), "/home/Photos");
}

/// What the dialog for a copy has in its field.
fn copy_start(stage: &mut Stage) -> String {
    stage.send_key("f5");
    stage.frame();
    let start = crate::send::path(stage);
    stage.send_key("escape");
    stage.frame();
    start
}

#[test]
fn copy_starts_in_the_folder_that_the_other_pane_is_still_opening() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    let other = |path: &str| OtherPane {
        shown: true,
        right: true,
        files: FileView::default(),
        folder: Some(path.into()),
    };
    stage.window.open_other(&mut stage.ui, other("/home/Work"));
    stage.frame();
    let late = stage.window.next_list().expect("asked");
    assert_eq!(copy_start(&mut stage), "/home/Work");
    let work = folder("/home/Work", &[]);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(work));
    stage.settle();
    assert_eq!(copy_start(&mut stage), "/home/Work");

    // One that did not open is no place for files.
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.window.open_other(&mut stage.ui, other("/usb"));
    stage.frame();
    assert_eq!(copy_start(&mut stage), "/usb");
    stage.settle();
    assert_eq!(copy_start(&mut stage), "/home");
}

#[test]
fn copy_starts_in_the_folder_that_the_other_pane_goes_to() {
    let mut stage = two(Mode::List);
    stage.window.visit("/many");
    stage.key("tab");
    // The first answer has come by now.
    assert_eq!(tiles(&stage, "right")[0], "file 0.txt");
    stage.click("b.txt");
    for (path, after) in [("/home/Work", "/home/Work"), ("/gone", "/home/Work")] {
        stage.key("tab");
        stage.window.visit(path);
        let late = stage.window.next_list().expect("asked");
        stage.key("tab");
        assert_eq!(copy_start(&mut stage), path, "it is on its way");
        let there = path != "/gone";
        let answer = there.then(|| folder(path, &[]));
        let answer = answer.ok_or("No such folder".into());
        stage.window.listed(&mut stage.ui, late.ticket, answer);
        stage.settle();
        assert_eq!(copy_start(&mut stage), after);
    }

    // The way into a folder of the list, and the way back.
    let mut stage = two(Mode::List);
    stage.click("one.jpg");
    stage.key("tab");
    stage.click("Photos");
    stage.send_key("enter");
    stage.frame();
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    let photos = std::path::Path::new("/home").join("Photos");
    assert_eq!(copy_start(&mut stage), photos.to_string_lossy());
    let photos = folder("/home/Photos", &["one.jpg".into()]);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(photos));
    stage.settle();
    stage.key("tab");
    stage.send_key("cmd-[");
    stage.window.next_list().expect("asked");
    stage.key("tab");
    assert_eq!(copy_start(&mut stage), "/home");

    // A folder that is gone is left for one that may be there.
    let mut stage = two(Mode::List);
    stage.click("one.jpg");
    stage.disk.retain(|(path, _)| *path != "/home");
    stage.window.changed("/home");
    stage.settle();
    stage.key("tab");
    stage.window.visit("/home/Work");
    stage.window.next_list().expect("asked");
    stage.key("tab");
    assert_eq!(copy_start(&mut stage), "/home/Work");
}

#[test]
fn a_press_in_a_pane_that_goes_in_the_same_frame_does_nothing_in_the_other() {
    let click = |stage: &mut Stage, pos| {
        stage.press(pos);
        stage.ui.dispatch(Event::MouseUp { pos });
    };
    let narrow = |stage: &mut Stage| stage.ui.set_viewport(size(800., 800.), 2.);
    let turn_off = |stage: &mut Stage| click(stage, stage.middle("Two panes"));
    for by_button in [true, false] {
        for tiles in [true, false] {
            let mut stage = two(Mode::List);
            stage.key("tab");
            stage.key("down");
            let right = stage.side("right").bounds;
            let pos = match tiles {
                true => tile(&stage, "right", "two.jpg").bounds.center(),
                false => point(right.x + 40., right.bottom() - 40.),
            };
            if by_button {
                turn_off(&mut stage);
            }
            click(&mut stage, pos);
            if !by_button {
                narrow(&mut stage);
                stage.frame();
            }
            stage.send_key("f8");
            let Some(Work::Trash(files)) = stage.window.next_work() else {
                panic!("the selection is as it was");
            };
            assert_eq!(files.folder, "/home");
            assert_eq!(files.names, ["Photos"]);
        }
        // A title of it sorts nothing.
        let mut stage = two(Mode::List);
        stage.key("tab");
        let before = stage.tiles();
        let pos = title(&stage, "right", "Name").bounds.center();
        if by_button {
            turn_off(&mut stage);
        }
        click(&mut stage, pos);
        if !by_button {
            narrow(&mut stage);
        }
        stage.settle();
        assert_eq!(stage.tiles(), before);
    }
}

#[test]
fn a_press_right_after_tab_is_for_what_was_on_the_screen() {
    let click = |stage: &mut Stage, pos| {
        stage.press(pos);
        stage.ui.dispatch(Event::MouseUp { pos });
        stage.settle();
    };
    // The left pane has the tabs "home" and "Work", the right one "Photos" and "many".
    let tabs = || {
        let mut stage = two(Mode::List);
        stage.key_with("t", COMMAND);
        stage.window.visit("/many");
        stage.key("tab");
        stage.key_with("t", COMMAND);
        stage.window.visit("/home/Work");
        stage.settle();
        stage
    };
    let mut stage = tabs();
    let close = stage.button("Close Work").bounds.center();
    stage.send_key("tab");
    click(&mut stage, close);
    let folders: Vec<_> = stage.window.folders().collect();
    assert_eq!(folders, ["/home", "/home/Photos", "/many"]);
    assert_eq!(active(&stage), Some("left"));

    let mut stage = tabs();
    let pick = stage.middle("home");
    stage.send_key("tab");
    click(&mut stage, pick);
    assert_eq!(path(&stage), "home");
    stage.key("tab");
    assert_eq!(path(&stage), "many", "its tab is as it was");

    // Beside the titles.
    let mut stage = tabs();
    let size = title(&stage, "left", "Size").bounds;
    stage.send_key("tab");
    click(&mut stage, point(size.right() + 10., size.center().y));
    assert_eq!(active(&stage), Some("left"));
}

#[test]
fn a_pane_says_which_folder_it_was_asked_for_until_one_has_come() {
    let mut stage = Stage::new(Mode::List);
    let other = OtherPane {
        shown: true,
        right: true,
        files: FileView::default(),
        folder: Some("/usb".into()),
    };
    stage.window.open_other(&mut stage.ui, other.clone());
    assert_eq!(
        stage.window.other(),
        Some(other.clone()),
        "it is on its way"
    );
    stage.settle();
    assert_eq!(stage.window.other(), Some(other), "it did not open");
    stage.key("tab");
    assert_eq!(stage.window.path(), Some("/usb"));
    // From then on it is the one that is shown.
    stage.window.visit("/home/Work");
    stage.settle();
    stage.window.visit("/usb");
    assert_eq!(stage.window.path(), Some("/home/Work"));
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work"));
}

#[test]
fn without_an_open_folder_two_panes_say_why_they_do_not_come() {
    let mut stage = Stage::at(Mode::List, "/gone");
    stage.click("Two panes");
    assert_eq!(active(&stage), None);
    assert!(stage.has_text("Two panes need an open folder"));
    stage.window.visit("/home");
    stage.settle();
    toggle(&mut stage);
    assert_eq!(active(&stage), Some("left"));
}

#[test]
fn new_files_are_selected_in_the_other_pane_when_its_folder_comes_after_them() {
    let mut stage = two(Mode::List);
    stage.key("tab");
    stage.window.visit("/home/Work");
    let late = stage.window.next_list().expect("asked");
    stage.key("tab");
    let outcome = made("/home/Work", &["new.txt"]);
    stage.disk[3].1.push("new.txt".into());
    stage.window.worked(&mut stage.ui, outcome);
    let before = folder("/home/Work", &[]);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(before));
    stage.settle();
    assert_eq!(selected(&stage, "left"), ["new.txt"]);
    assert_eq!(active(&stage), Some("right"));
}

#[test]
fn new_files_are_selected_beside_a_pane_that_is_on_its_way_elsewhere() {
    let mut stage = Stage::new(Mode::List);
    toggle(&mut stage);
    stage.window.visit("/many");
    let late = stage.window.next_list().expect("asked");
    stage.disk[1].1.push("d.txt".into());
    let outcome = made("/home", &["d.txt"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert_eq!(selected(&stage, "right"), ["d.txt"]);
    let many = folder("/many", &stage.disk[4].1);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(many));
    stage.settle();
    assert_eq!(path(&stage), "many");
    assert_eq!(selected(&stage, "right"), ["d.txt"]);
}

#[test]
fn the_sidebar_is_offered_when_there_is_room_for_it() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Hide sidebar");
    toggle(&mut stage);
    let offered = |stage: &Stage| stage.node(Role::Button, "Show sidebar").is_some();
    for (width, room) in [(1200., true), (1103., false), (1104., true), (900., false)] {
        resize(&mut stage, width);
        assert_eq!(offered(&stage), room, "at {width}");
    }
    toggle(&mut stage);
    assert!(offered(&stage), "one pane leaves room");
    stage.click("Show sidebar");
    assert!(stage.node(Role::Group, "Places").is_some());
}

#[test]
fn the_button_leaves_the_path_its_room() {
    let mut stage = Stage::new(Mode::List);
    for sidebar in ["shown", "hidden"] {
        if sidebar == "hidden" {
            stage.click("Hide sidebar");
        }
        for width in (880..=1440).step_by(10) {
            resize(&mut stage, width as f32);
            let path = stage.node(Role::Group, "Path").expect("the path").bounds;
            assert!(path.w >= 230., "{} at {width}, {sidebar}", path.w);
            let button = stage.button("Two panes").bounds.w;
            let word = sidebar == "shown" && width >= 1264;
            assert_eq!(button > 60., word, "at {width}, {sidebar}");
        }
    }
}

#[test]
fn beside_another_pane_the_dates_are_narrower_and_the_names_have_more_room() {
    let mut stage = Stage::new(Mode::List);
    // From the date to the end of the size, by the titles and by a file.
    let widths = |stage: &Stage| {
        let title = |label| {
            let mut tree = stage.ui.access_tree().into_iter();
            tree.find(|n| n.label == label && n.parent == stage.files().parent)
                .expect("the title")
                .bounds
        };
        let last = stage.tile_nodes().pop().expect("a file");
        let parts = stage.ui.children(last.id);
        let part = |i: usize| stage.ui.bounds(parts[i]).expect("it is laid out");
        assert_eq!(part(1).x, title("Modified").x);
        [
            title("Size").right() - title("Modified").x,
            part(2).right() - part(1).x,
        ]
    };
    let alone = widths(&stage);
    toggle(&mut stage);
    for _ in 0..2 {
        assert_eq!(widths(&stage), alone.map(|width| width - 24.));
        // Rows that come later have it too.
        stage.window.visit("/many");
        stage.settle();
        assert_eq!(widths(&stage), alone.map(|width| width - 24.));
        stage.key("tab");
    }
    toggle(&mut stage);
    assert_eq!(widths(&stage), alone);
}

#[test]
fn each_list_says_which_folder_it_shows_and_where() {
    let lists = |stage: &Stage| {
        let mut tree = stage.ui.access_tree();
        tree.retain(|n| n.role == Role::List);
        names(tree)
    };
    let mut stage = Stage::new(Mode::List);
    assert_eq!(lists(&stage), ["Files"]);
    stage.key_with("\\", COMMAND);
    assert_eq!(
        lists(&stage),
        ["home, files on the left", "home, files on the right"]
    );
    stage.window.visit("/home/Photos");
    stage.settle();
    stage.key("tab");
    stage.key_with("t", COMMAND);
    stage.window.visit("/many");
    stage.settle();
    assert_eq!(
        lists(&stage),
        ["Photos, files on the left", "many, files on the right"]
    );
    stage.click("home");
    assert_eq!(lists(&stage)[1], "home, files on the right");
    toggle(&mut stage);
    stage.window.visit("/home/Work");
    stage.settle();
    assert_eq!(lists(&stage), ["Files"]);

    // Before its folder has come.
    let mut stage = Stage::new(Mode::List);
    let other = OtherPane {
        shown: true,
        right: true,
        folder: Some("/home/Work".into()),
        ..OtherPane::default()
    };
    stage.window.open_other(&mut stage.ui, other);
    stage.frame();
    assert_eq!(lists(&stage)[1], "Files on the right");
}

/// All nodes on the screen.
fn shown(stage: &Stage) -> Vec<NodeId> {
    let (mut found, mut nodes) = (Vec::new(), vec![stage.ui.root()]);
    while let Some(node) = nodes.pop() {
        let style = stage.ui.style(node).expect("it is there");
        if style.display != Display::None {
            found.push(node);
            nodes.extend(stage.ui.children(node));
        }
    }
    found
}

#[test]
fn a_line_is_over_the_active_pane_and_one_is_between_the_two() {
    let mut stage = Stage::new(Mode::List);
    let over = |stage: &Stage| {
        let mut found = shown(stage).into_iter();
        let drawn = |&node: &NodeId| {
            let bounds = stage.ui.bounds(node).expect("it is laid out");
            let color = stage.ui.paint(node).expect("its look").bg;
            bounds.h == 2. && color.a == 1.
        };
        let line = found.find(drawn);
        assert!(found.all(|node| !drawn(&node)), "one line");
        line.and_then(|line| stage.ui.bounds(line))
    };
    let pane = |stage: &Stage, side: &str| {
        let group = stage.side(side).parent.expect("its pane");
        let (style, paint) = (stage.ui.style(group), stage.ui.paint(group));
        let edge = style.expect("it is there").border.left;
        let color = paint.expect("its look").border_color;
        let bounds = stage.ui.bounds(group).expect("it is laid out");
        (bounds, edge == LengthPercentage::Length(1.) && color.a > 0.)
    };
    assert_eq!(over(&stage), None);
    toggle(&mut stage);
    for side in ["left", "right", "left"] {
        assert_eq!(active(&stage), Some(side));
        let line = over(&stage).expect("a line");
        let (bounds, _) = pane(&stage, side);
        assert_eq!(line.y, bounds.y);
        assert!(line.x >= bounds.x && line.right() == bounds.right());
        assert!(line.w >= bounds.w - 1.);
        assert!(!pane(&stage, "left").1 && pane(&stage, "right").1);
        stage.key("tab");
    }
    toggle(&mut stage);
    assert_eq!(over(&stage), None);
    let alone = stage.files().parent;
    let edge = |node| stage.ui.style(node).expect("it is there").border.left;
    assert!(alone.is_none_or(|node| edge(node) == LengthPercentage::Length(0.)));
}

#[test]
fn another_theme_keeps_each_pane_on_its_side() {
    for right_is_active in [true, false] {
        let mut stage = two(Mode::List);
        if !right_is_active {
            stage.key("tab");
        }
        for theme in [Theme::Light, Theme::Dark] {
            let view = View {
                theme,
                ..stage.window.view()
            };
            stage.window.set_view(&mut stage.ui, view);
            stage.settle();
            assert!(stage.side("left").bounds.right() <= stage.side("right").bounds.x);
            let b = tile(&stage, "left", "b.txt").bounds;
            assert!(b.right() <= tile(&stage, "right", "one.jpg").bounds.x);
        }
    }
}

#[test]
fn the_tab_in_front_is_in_view_when_its_pane_gets_active() {
    let mut stage = two(Mode::List);
    for _ in 0..12 {
        stage.key_with("t", COMMAND);
    }
    let in_view = |stage: &Stage| {
        let tabs = stage.node(Role::Group, "Tabs").expect("the tabs");
        let mut tree = stage.ui.access_tree();
        tree.retain(|n| n.parent == Some(tabs.id) && n.value == AccessValue::Toggled(true));
        let front = tree.pop().expect("the tab in front").bounds;
        front.x >= tabs.bounds.x - 1. && front.right() <= tabs.bounds.right() + 1.
    };
    assert!(in_view(&stage));
    stage.key("tab");
    assert!(in_view(&stage));
    stage.key("tab");
    assert!(in_view(&stage), "the last one of many");
}

#[test]
fn a_hidden_pane_lets_go_of_its_pictures() {
    let mut stage = two(Mode::Grid);
    stage.key("tab");
    stage.make_pictures();
    let right = stage.side("right").bounds;
    let mut pictures = shown(&stage).into_iter().filter_map(|node| {
        let beside = stage.ui.bounds(node)?.x >= right.x;
        let picture = stage.ui.paint(node)?.image?.id;
        beside.then_some(picture)
    });
    let picture = pictures.next().expect("the picture of a file");
    assert!(stage.ui.image(picture).is_some());
    toggle(&mut stage);
    assert!(stage.ui.image(picture).is_none(), "it takes memory");
    toggle(&mut stage);
    assert_eq!(stage.make_pictures().len(), 2, "they are made again");
}

/// Opens the menu of what is at `pos` and chooses an item of it.
fn choose(stage: &mut Stage, pos: Point, title: &str) {
    stage.press_with(PointerButton::Secondary, pos);
    let item = stage.node(Role::MenuItem, title).expect(title);
    stage.click_at(item.bounds.center());
}

/// An empty place below the files of a pane.
fn below(stage: &Stage, side: &str) -> Point {
    let list = stage.side(side).bounds;
    point(list.x + 40., list.bottom() - 40.)
}

/// Whether each pane shows hidden files, first the left one. The right one is active.
fn hidden(stage: &Stage) -> [bool; 2] {
    let other = stage.window.other().expect("the other pane");
    assert!(!other.right);
    [other.files.hidden, stage.window.file_view().hidden]
}

#[test]
fn each_pane_shows_hidden_files_or_not_and_keeps_to_it_when_they_change() {
    let mut stage = two(Mode::List);
    stage.change("/home", |names| names.push(".env".into()));
    stage.window.visit("/home");
    stage.settle();
    let usual = ["Photos", "Work", "a.jpg", "b.txt", "c.pdf"];
    let all = ["Photos", "Work", ".env", "a.jpg", "b.txt", "c.pdf"];
    press_hidden_key(&mut stage);
    assert_eq!(tiles(&stage, "left"), usual);
    assert_eq!(tiles(&stage, "right"), all);
    assert_eq!(hidden(&stage), [false, true]);
    assert_eq!(tile(&stage, "right", ".env").help, "Hidden");

    // The one that is not active keeps to its own choice too, both ways.
    let change = |stage: &mut Stage, name: &str| {
        stage.change("/home", |names| names.push(name.into()));
    };
    change(&mut stage, ".git/");
    assert_eq!(tiles(&stage, "left"), usual);
    assert!(tiles(&stage, "right").contains(&".git".into()));
    stage.key("tab");
    change(&mut stage, ".new");
    assert_eq!(tiles(&stage, "left"), usual);
    assert!(tiles(&stage, "right").contains(&".new".into()));

    // The key is for the active one, and the selection of the other stays.
    stage.click_at(tile(&stage, "right", ".env").bounds.center());
    stage.key("tab");
    press_hidden_key(&mut stage);
    assert_eq!(tiles(&stage, "left"), tiles(&stage, "right"));
    press_hidden_key(&mut stage);
    assert_eq!(tiles(&stage, "left"), usual);
    assert_eq!(selected(&stage, "right"), [".env"]);
}

#[test]
fn a_new_pane_shows_hidden_files_as_the_first_one_does_and_a_hidden_pane_keeps_its_choice() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| names.push(".env".into()));
    press_hidden_key(&mut stage);
    toggle(&mut stage);
    assert!(tiles(&stage, "right").contains(&".env".into()));
    // What changes in the one that stays is not for the one that is away.
    toggle(&mut stage);
    press_hidden_key(&mut stage);
    stage.change("/home", |names| names.push(".new".into()));
    toggle(&mut stage);
    assert_eq!(tiles(&stage, "left").len(), 5);
    let right = tiles(&stage, "right");
    assert!(right.contains(&".env".into()) && right.contains(&".new".into()));
}

#[test]
fn a_tab_behind_in_the_other_pane_comes_back_with_the_choice_of_its_pane() {
    let mut stage = two(Mode::List);
    stage.change("/home/Photos", |names| names.push(".thumbs".into()));
    stage.key_with("t", COMMAND);
    press_hidden_key(&mut stage);
    assert_eq!(tiles(&stage, "right").len(), 3);
    stage.key("tab");
    stage.key("tab");
    stage.key_with("w", COMMAND);
    assert_eq!(tiles(&stage, "right").len(), 3, "the tab that was behind");
    assert_eq!(hidden(&stage), [false, true]);
}

#[test]
fn the_view_panel_and_the_menu_say_what_their_pane_does_with_hidden_files() {
    let mut stage = two(Mode::List);
    press_hidden_key(&mut stage);
    // The menu of the pane that was not active.
    let (left, right) = (below(&stage, "left"), below(&stage, "right"));
    choose(&mut stage, left, "Show hidden files");
    assert_eq!(active(&stage), Some("left"));
    assert!(stage.window.file_view().hidden);
    choose(&mut stage, left, "Hide hidden files");
    choose(&mut stage, right, "Hide hidden files");
    assert_eq!(hidden(&stage), [false, false]);

    stage.open_view_panel();
    stage.click("Show");
    assert_eq!(stage.button("Show").value, AccessValue::Toggled(true));
    stage.key("escape");
    assert_eq!(hidden(&stage), [false, true]);
    stage.key("tab");
    stage.open_view_panel();
    assert_eq!(stage.button("Hide").value, AccessValue::Toggled(true));
}

#[test]
fn a_new_name_can_start_with_a_dot_only_in_the_pane_that_shows_hidden_files() {
    let mut stage = two(Mode::List);
    press_hidden_key(&mut stage);
    let trouble = "A name that starts with a dot would hide it.";
    for told in [false, true] {
        stage.key("f7");
        stage.type_text(".new");
        assert_eq!(stage.has_text(trouble), told);
        stage.key("escape");
        stage.key("tab");
    }
}

#[test]
fn the_favourites_get_the_folder_of_the_pane_that_was_asked() {
    let mut stage = two(Mode::List);
    let pin = |folder: Place| Some(Work::Pin { folder, on: true });
    let at = |path: &str| Place::At(path.into());
    let photos = Place::Inside {
        parent: "/home".into(),
        name: "Photos".into(),
    };
    let left = tile(&stage, "left", "Photos").bounds.center();
    stage.click_at(left);
    stage.key("tab");
    stage.key_with("d", COMMAND);
    assert_eq!(stage.window.next_work(), pin(at("/home/Photos")));
    stage.key("tab");
    stage.key_with("d", COMMAND);
    assert_eq!(stage.window.next_work(), pin(photos.clone()));
    // A menu is of the pane it was opened in, active or not.
    let right = below(&stage, "right");
    choose(&mut stage, right, "Add to Favourites");
    assert_eq!(stage.window.next_work(), pin(at("/home/Photos")));
    assert_eq!(active(&stage), Some("right"));
    choose(&mut stage, left, "Add to Favourites");
    assert_eq!(stage.window.next_work(), pin(photos));
    assert_eq!(active(&stage), Some("left"));
}

#[test]
fn a_favourite_in_the_sidebar_leaves_both_panes_as_they_are() {
    let mut stage = two(Mode::List);
    stage.click_at(tile(&stage, "left", "Photos").bounds.center());
    stage.key("tab");
    let place = stage.middle("My work");
    choose(&mut stage, place, "Remove from Favourites");
    let work = Work::Pin {
        folder: Place::At("/home/Work/".into()),
        on: false,
    };
    assert_eq!(stage.window.next_work(), Some(work));
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(selected(&stage, "left"), ["Photos"]);
    // The one that is taken away had the keyboard, which goes to the active pane.
    let button = stage.button("My work").id;
    stage.ui.focus(button);
    stage.window.set_places(&mut stage.ui, Vec::new());
    stage.settle();
    assert_eq!(active(&stage), Some("right"));
    assert_eq!(stage.ui.focused(), Some(stage.side("right").id));
}

#[test]
fn the_settings_give_the_keyboard_back_to_the_pane_that_had_it() {
    let mut stage = two(Mode::List);
    for side in ["right", "left"] {
        assert_eq!(active(&stage), Some(side));
        stage.key_with(",", COMMAND);
        assert!(stage.node(Role::Dialog, "Settings").is_some());
        // Tab stays in the panel, and does not go to the other pane.
        stage.key("tab");
        stage.key("escape");
        assert!(stage.node(Role::Dialog, "Settings").is_none());
        assert_eq!(active(&stage), Some(side));
        assert_eq!(stage.ui.focused(), Some(stage.side(side).id));
        stage.key("tab");
    }
}

/// Whether the menu of a file in a pane offers to compare. It makes the pane active.
fn compares(stage: &mut Stage, side: &str, name: &str) -> bool {
    let at = tile(stage, side, name).bounds.center();
    stage.press_with(PointerButton::Secondary, at);
    let item = stage.node(Role::MenuItem, "Compare files").is_some();
    stage.key("escape");
    item
}

#[test]
fn a_file_in_each_pane_is_compared_with_the_left_one_first() {
    let mut stage = two(Mode::List);
    stage.click_at(tile(&stage, "left", "b.txt").bounds.center());
    let place = |parent: &str, name: &str| Place::Inside {
        parent: parent.into(),
        name: name.into(),
    };
    let left = place("/home", "b.txt");
    let right = place("/home/Photos", "two.jpg");
    let both = Some(Work::Compare([left, right]));
    for (side, name) in [("right", "two.jpg"), ("left", "b.txt")] {
        let at = tile(&stage, side, name).bounds.center();
        choose(&mut stage, at, "Compare files");
        assert_eq!(active(&stage), Some(side));
        assert_eq!(stage.window.next_work(), both);
    }
}

#[test]
fn what_is_selected_in_the_active_pane_comes_before_the_other_pane() {
    let mut stage = two(Mode::List);
    let click = |stage: &mut Stage, side, name, held| {
        let at = tile(stage, side, name).bounds.center();
        stage.ui.set_modifiers(held);
        stage.click_at(at);
        stage.ui.set_modifiers(KeyModifiers::default());
    };
    click(&mut stage, "left", "b.txt", KeyModifiers::default());
    click(&mut stage, "right", "one.jpg", KeyModifiers::default());
    click(&mut stage, "right", "two.jpg", COMMAND);
    let place = |name: &str| Place::Inside {
        parent: "/home/Photos".into(),
        name: name.into(),
    };
    let at = tile(&stage, "right", "two.jpg").bounds.center();
    choose(&mut stage, at, "Compare files");
    let two_there = Work::Compare([place("one.jpg"), place("two.jpg")]);
    assert_eq!(stage.window.next_work(), Some(two_there));
    assert!(
        !compares(&mut stage, "left", "b.txt"),
        "one here, two there"
    );
    click(&mut stage, "right", "one.jpg", KeyModifiers::default());
    assert!(compares(&mut stage, "left", "b.txt"));
    assert!(!compares(&mut stage, "left", "Work"), "a folder");
    click(&mut stage, "left", "b.txt", KeyModifiers::default());
    toggle(&mut stage);
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    let item = stage.node(Role::MenuItem, "Compare files");
    assert!(item.is_none(), "the other pane is hidden");
}
