//! Files that are dragged: what goes, where it goes, and what is shown meanwhile.

use std::path::PathBuf;

use organza::style::{Display, LengthPercentage, Position};
use organza::{AccessValue, Event, Point, Rect, Role, point};
use oryn_ui::{FoundPath, Mode, Outcome, Place, Settings, ToolbarPlace, Work};

use crate::stage::{COMMAND, SHIFT, Stage};

/// Takes hold of the file with the mouse and brings it to `to`, but does not let go.
pub fn drag(stage: &mut Stage, from: Point, to: Point) {
    stage.press(from);
    stage.settle();
    for pos in [point(from.x + 3., from.y + 6.), to] {
        stage.ui.dispatch(Event::MouseMove { pos });
        stage.settle();
    }
}

pub fn let_go(stage: &mut Stage, pos: Point) {
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.settle();
}

/// Drags the file to `to` and lets go of it. Returns what the host is asked for.
fn drop_at(stage: &mut Stage, file: &str, to: Point) -> Option<Work> {
    let from = stage.middle(file);
    drag(stage, from, to);
    let_go(stage, to);
    assert_eq!((label(stage), framed(stage)), (None, None), "it is over");
    asked(stage)
}

pub fn asked(stage: &mut Stage) -> Option<Work> {
    let work = stage.window.next_work();
    assert_eq!(stage.window.next_work(), None);
    work
}

pub fn put(files: &[&str], to: Place, moves: bool) -> Option<Work> {
    let files = files.iter().map(PathBuf::from).collect();
    Some(Work::Put { files, to, moves })
}

pub fn inside(parent: &str, name: &str) -> Place {
    Place::Inside {
        parent: parent.into(),
        name: name.into(),
    }
}

/// The words at the pointer.
pub fn label(stage: &Stage) -> Option<String> {
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.role == Role::Text);
    let words = tree.into_iter().map(|n| n.label);
    let mut words = words.filter(|w| w.starts_with("Copy ") || w.starts_with("Move "));
    words.next()
}

/// The part of the window in the frame.
pub fn framed(stage: &Stage) -> Option<Rect> {
    let root = stage.ui.children(stage.ui.root())[0];
    let mut above = stage.ui.children(root).into_iter();
    let frame = above.find(|&node| {
        stage.ui.style(node).is_some_and(|s| {
            s.position == Position::Absolute
                && s.display != Display::None
                && s.border.left == LengthPercentage::Length(2.)
        })
    });
    stage.ui.bounds(frame?)
}

#[test]
fn a_file_goes_to_the_folder_it_is_let_go_on() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        let (from, to) = (stage.middle("b.txt"), stage.middle("Photos"));
        drag(&mut stage, from, to);
        assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Photos"));
        assert_eq!(framed(&stage), Some(stage.tile("Photos").bounds));
        assert_eq!(stage.selected(), ["b.txt"]);
        assert_eq!(asked(&mut stage), None, "not yet");
        let_go(&mut stage, to);
        assert_eq!((label(&stage), framed(&stage)), (None, None));
        let right = put(&["/home/b.txt"], inside("/home", "Photos"), false);
        assert_eq!(asked(&mut stage), right);
        assert_eq!(stage.selected(), ["b.txt"]);
        assert_eq!(stage.window.path(), Some("/home"), "it did not open");
    }
}

#[test]
fn with_shift_it_moves_as_long_as_the_key_is_down() {
    let mut stage = Stage::new(Mode::List);
    let (from, to) = (stage.middle("b.txt"), stage.middle("Work"));
    drag(&mut stage, from, to);
    stage.ui.set_modifiers(SHIFT);
    stage.frame();
    assert_eq!(label(&stage).as_deref(), Some("Move b.txt to Work"));
    stage.ui.set_modifiers(Default::default());
    stage.frame();
    assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Work"));
    stage.ui.set_modifiers(SHIFT);
    let_go(&mut stage, to);
    let right = put(&["/home/b.txt"], inside("/home", "Work"), true);
    assert_eq!(asked(&mut stage), right);
}

#[test]
fn all_selected_files_go_together_and_a_click_on_one_selects_it_alone() {
    let mut stage = Stage::new(Mode::List);
    stage.click("c.pdf");
    stage.click_with("a.jpg", COMMAND);
    let (from, to) = (stage.middle("c.pdf"), stage.middle("Work"));
    drag(&mut stage, from, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy 2 items to Work"));
    let_go(&mut stage, to);
    let both = put(
        &["/home/a.jpg", "/home/c.pdf"],
        inside("/home", "Work"),
        false,
    );
    assert_eq!(asked(&mut stage), both);
    assert_eq!(stage.selected(), ["a.jpg", "c.pdf"]);

    stage.press(from);
    stage.settle();
    assert_eq!(stage.selected(), ["a.jpg", "c.pdf"], "they may be dragged");
    let_go(&mut stage, from);
    assert_eq!(stage.selected(), ["c.pdf"]);

    stage.click_with("Photos", COMMAND);
    stage.double_click("Photos");
    assert_eq!(stage.window.path(), Some("/home/Photos"));
}

#[test]
fn a_drag_right_after_a_click_with_a_key_opens_nothing() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    stage.click_with("b.txt", COMMAND);
    let to = stage.middle("Work");
    let both = put(
        &["/home/a.jpg", "/home/b.txt"],
        inside("/home", "Work"),
        false,
    );
    for again in [false, true] {
        assert_eq!(drop_at(&mut stage, "b.txt", to), both, "again: {again}");
    }
    let from = stage.middle("b.txt");
    stage.click_at(from);
    assert_eq!(
        (asked(&mut stage), stage.selected()),
        (None, vec!["b.txt".into()])
    );
}

#[test]
fn two_plain_clicks_open_a_file_once_whatever_came_right_before() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    stage.click_with("b.txt", COMMAND);
    let at = stage.middle("b.txt");
    let opens = [false, true, false, true];
    for (click, opens) in opens.into_iter().enumerate() {
        stage.click_at(at);
        let opened = matches!(asked(&mut stage), Some(Work::Open(_)));
        assert_eq!(opened, opens, "click {click}");
    }
    assert_eq!(stage.selected(), ["b.txt"]);
}

#[test]
fn a_screen_reader_selects_one_of_several_files_at_once() {
    let mut stage = Stage::new(Mode::List);
    stage.click("c.pdf");
    stage.click_with("a.jpg", COMMAND);
    let tile = stage.tile("a.jpg").id;
    assert!(stage.ui.access_press(tile));
    stage.settle();
    assert_eq!(stage.selected(), ["a.jpg"]);
}

#[test]
fn a_file_that_was_not_selected_goes_alone_whatever_key_is_down() {
    for held in [Default::default(), SHIFT, COMMAND] {
        let mut stage = Stage::new(Mode::List);
        stage.click("a.jpg");
        let (from, to) = (stage.middle("c.pdf"), stage.middle("Work"));
        stage.ui.set_modifiers(held);
        drag(&mut stage, from, to);
        assert_eq!(stage.selected(), ["c.pdf"], "{held:?}");
        let_go(&mut stage, to);
        let right = put(&["/home/c.pdf"], inside("/home", "Work"), held.shift);
        assert_eq!(asked(&mut stage), right, "{held:?}");
        assert_eq!(stage.selected(), ["c.pdf"], "{held:?}");
    }
}

#[test]
fn files_do_not_go_where_they_are() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Photos");
    stage.click_with("b.txt", COMMAND);
    let files = stage.files().bounds;
    let places = [
        ("itself", stage.middle("Photos")),
        ("a file", stage.middle("c.pdf")),
        (
            "beside the files",
            point(files.x + 60., files.bottom() - 60.),
        ),
        ("the open folder", stage.button("home").bounds.center()),
        ("its place", stage.button("Home").bounds.center()),
        ("no folder", stage.button("Settings").bounds.center()),
        ("outside", point(-20., 300.)),
    ];
    let from = stage.middle("b.txt");
    for (place, to) in places {
        drag(&mut stage, from, to);
        assert_eq!((label(&stage), framed(&stage)), (None, None), "{place}");
        assert_eq!(stage.has_text("2 items"), place != "outside", "{place}");
        let_go(&mut stage, to);
        assert!(!stage.has_text("2 items"), "{place}");
        assert_eq!(asked(&mut stage), None, "{place}");
        assert_eq!(stage.selected(), ["Photos", "b.txt"], "{place}");
    }
}

#[test]
fn files_go_to_the_folder_of_the_other_pane_and_to_those_in_it() {
    let mut stage = Stage::at(Mode::List, "/home/Photos");
    stage.key_with("\\", COMMAND);
    let beside = |stage: &Stage, side: &str| {
        let files = stage.side(side).bounds;
        point(files.x + 60., files.bottom() - 60.)
    };
    let (from, to) = (stage.middle("one.jpg"), beside(&stage, "right"));
    drag(&mut stage, from, to);
    assert_eq!(
        (label(&stage), framed(&stage)),
        (None, None),
        "it is the same folder"
    );
    let_go(&mut stage, to);
    assert_eq!(asked(&mut stage), None);

    stage.key("tab");
    stage.window.visit("/home");
    stage.settle();
    stage.key("tab");
    let to = beside(&stage, "right");
    drag(&mut stage, from, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy one.jpg to home"));
    let frame = framed(&stage).expect("a frame");
    assert!(frame.contains(to) && !frame.contains(from));
    let_go(&mut stage, to);
    let right = put(&["/home/Photos/one.jpg"], Place::At("/home".into()), false);
    assert_eq!(asked(&mut stage), right);
    assert_eq!(
        stage.selected(),
        ["one.jpg"],
        "the left pane is still active"
    );

    let there = stage.middle("Work");
    let right = put(&["/home/Photos/one.jpg"], inside("/home", "Work"), false);
    assert_eq!(drop_at(&mut stage, "one.jpg", there), right);
    let there = stage.middle("c.pdf");
    let right = put(&["/home/Photos/one.jpg"], Place::At("/home".into()), false);
    assert_eq!(drop_at(&mut stage, "one.jpg", there), right, "on a file");
    let there = stage.middle("Photos");
    assert_eq!(drop_at(&mut stage, "one.jpg", there), None, "it is there");
}

#[test]
fn a_folder_does_not_go_into_itself_by_a_path_in_other_letters() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    stage.window.visit("/home/Photos");
    stage.settle();
    stage.key("tab");
    for file in stage.disk.iter_mut().filter(|(path, _)| *path == "/home") {
        file.1 = vec!["photos/".into()];
    }
    stage.window.changed("/home");
    stage.settle();
    let files = stage.side("right").bounds;
    let to = point(files.x + 60., files.bottom() - 60.);
    // On Linux they are two folders.
    let other = put(&["/home/photos"], Place::At("/home/Photos".into()), false);
    let right = other.filter(|_| cfg!(target_os = "linux"));
    assert_eq!(drop_at(&mut stage, "photos", to), right);
}

#[test]
fn a_release_after_tab_leaves_the_files_of_the_other_pane() {
    let mut stage = Stage::new(Mode::List);
    stage.click("c.pdf");
    stage.click_with("a.jpg", COMMAND);
    stage.key_with("\\", COMMAND);
    let at = stage.middle("c.pdf");
    stage.press(at);
    stage.settle();
    stage.key("tab");
    let before = stage.selected();
    let_go(&mut stage, at);
    assert_eq!(stage.selected(), before);
}

#[test]
fn files_go_to_a_place_in_the_sidebar_and_to_a_folder_of_the_path() {
    let mut stage = Stage::at(Mode::List, "/home/Photos");
    let from = stage.middle("two.jpg");
    for (name, path) in [("My work", "/home/Work/"), ("home", "/home")] {
        let button = stage.button(name).bounds;
        drag(&mut stage, from, button.center());
        let words = format!("Copy two.jpg to {name}");
        assert_eq!(label(&stage), Some(words));
        assert_eq!(framed(&stage), Some(button));
        let_go(&mut stage, button.center());
        let right = put(&["/home/Photos/two.jpg"], Place::At(path.into()), false);
        assert_eq!(asked(&mut stage), right);
        assert_eq!(stage.window.path(), Some("/home/Photos"), "it is no click");
    }
}

#[test]
fn the_path_takes_files_wherever_the_buttons_of_the_toolbar_are() {
    for toolbar in [
        ToolbarPlace::Bottom,
        ToolbarPlace::Left,
        ToolbarPlace::Right,
    ] {
        let mut stage = Stage::at(Mode::List, "/home/Photos");
        let settings = Settings {
            toolbar,
            shortcuts: true,
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        stage.settle();
        let home = stage.middle("home");
        let right = put(&["/home/Photos/two.jpg"], Place::At("/home".into()), false);
        assert_eq!(drop_at(&mut stage, "two.jpg", home), right);
        // A button takes none.
        let button = stage.middle("New folder");
        assert_eq!(drop_at(&mut stage, "two.jpg", button), None);
        assert!(stage.node(Role::Dialog, "New folder").is_none());
    }
}

/// A place beside the window.
pub const OUTSIDE: Point = Point { x: -40., y: 300. };

/// The files that the system is asked to drag now.
fn gone_out(stage: &mut Stage) -> Option<Vec<PathBuf>> {
    stage.ui.take_files_out()
}

#[test]
fn files_that_leave_the_window_go_to_other_applications() {
    let mut stage = Stage::new(Mode::List);
    stage.click("c.pdf");
    stage.click_with("a.jpg", COMMAND);
    let (from, folder) = (stage.middle("c.pdf"), stage.middle("Work"));
    drag(&mut stage, from, folder);
    assert_eq!(gone_out(&mut stage), None, "they are over the window");
    stage.ui.dispatch(Event::MouseMove { pos: OUTSIDE });
    stage.settle();
    let both = ["/home/a.jpg", "/home/c.pdf"].map(PathBuf::from);
    assert_eq!(gone_out(&mut stage).as_deref(), Some(&both[..]));
    assert_eq!((label(&stage), framed(&stage)), (None, None));
    assert!(!stage.ui.wants_frame(), "nothing moves in the window");

    stage.ui.files_out_ended();
    stage.settle();
    assert_eq!(asked(&mut stage), None, "Oryn does nothing to them");
    assert_eq!(stage.selected(), ["a.jpg", "c.pdf"]);
    stage.click("b.txt");
    assert_eq!(stage.selected(), ["b.txt"]);
}

#[test]
fn files_that_come_back_go_on_as_before() {
    for ends_in in ["the other pane", "nothing"] {
        let mut stage = Stage::new(Mode::List);
        stage.key_with("\\", COMMAND);
        let right = stage.side("right");
        let tiles = stage.tiles_in(&right);
        let folder = tiles.iter().find(|n| n.label == "Work").expect("it");
        let to = folder.bounds.center();
        let left = stage.tiles_in(&stage.side("left"));
        let file = left.iter().find(|n| n.label == "b.txt").expect("it");
        let from = file.bounds.center();
        drag(&mut stage, from, OUTSIDE);
        let files = gone_out(&mut stage).expect("they go out");

        stage.ui.files_over(to, &files);
        stage.settle();
        assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Work"));
        stage.ui.set_modifiers(SHIFT);
        stage.settle();
        assert_eq!(label(&stage).as_deref(), Some("Move b.txt to Work"));
        let work = if ends_in == "nothing" {
            stage.ui.files_exit();
            None
        } else {
            assert!(stage.ui.files_drop(to, files));
            put(&["/home/b.txt"], inside("/home", "Work"), true)
        };
        stage.ui.files_out_ended();
        stage.settle();
        assert_eq!((label(&stage), framed(&stage)), (None, None));
        assert_eq!(asked(&mut stage), work, "{ends_in}");
    }
}

#[test]
fn escape_outside_of_the_window_ends_the_drag() {
    let mut stage = Stage::new(Mode::Grid);
    let from = stage.middle("b.txt");
    drag(&mut stage, from, OUTSIDE);
    assert!(gone_out(&mut stage).is_some());
    stage.ui.files_out_ended();
    stage.settle();
    assert_eq!(stage.ui.dragged(), None);
    let to = stage.middle("Work");
    stage.ui.dispatch(Event::MouseMove { pos: to });
    let_go(&mut stage, to);
    assert_eq!((label(&stage), asked(&mut stage)), (None, None));
}

#[test]
fn escape_ends_the_drag_and_leaves_the_files() {
    let mut stage = Stage::new(Mode::List);
    let (from, to) = (stage.middle("b.txt"), stage.middle("Photos"));
    drag(&mut stage, from, to);
    stage.key("escape");
    assert_eq!((label(&stage), framed(&stage)), (None, None));
    stage.ui.dispatch(Event::MouseMove { pos: to });
    stage.settle();
    assert_eq!(label(&stage), None);
    let_go(&mut stage, to);
    assert_eq!(asked(&mut stage), None);
    assert_eq!(stage.selected(), ["b.txt"]);
}

#[test]
fn what_the_press_took_goes_though_the_selection_and_the_files_change() {
    let mut stage = Stage::new(Mode::List);
    let (from, to) = (stage.middle("b.txt"), stage.middle("Photos"));
    drag(&mut stage, from, to);
    stage.key_with("a", COMMAND);
    assert_eq!(stage.selected().len(), 5);
    assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Photos"));
    // Now another folder is under the pointer.
    stage.change("/home", |names| names.retain(|name| name != "Photos/"));
    assert_eq!(stage.middle("Work"), to);
    stage.frame();
    assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Work"));
    let_go(&mut stage, to);
    let right = put(&["/home/b.txt"], inside("/home", "Work"), false);
    assert_eq!(asked(&mut stage), right);
}

#[test]
fn the_wheel_scrolls_to_a_folder_while_files_are_dragged() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        let files = (0..500).map(|i| format!("file {i}.txt"));
        let names = std::iter::once("First/".into()).chain(files).collect();
        stage.disk.push(("/long", names));
        stage.window.visit("/long");
        stage.settle();
        stage.scroll(90_000.);
        let at = stage.middle("file 499.txt");
        drag(&mut stage, at, point(at.x, at.y - 30.));
        for _ in 0..30 {
            stage.scroll(-3000.);
        }
        let to = stage.middle("First");
        stage.ui.dispatch(Event::MouseMove { pos: to });
        stage.settle();
        let words = "Copy file 499.txt to First";
        assert_eq!(label(&stage).as_deref(), Some(words), "{mode:?}");
        let_go(&mut stage, to);
        let right = put(&["/long/file 499.txt"], inside("/long", "First"), false);
        assert_eq!(asked(&mut stage), right, "{mode:?}");
    }
}

#[test]
fn how_the_last_work_went_stays_in_sight_while_files_are_dragged() {
    let mut stage = Stage::new(Mode::List);
    let (from, to) = (stage.middle("b.txt"), stage.middle("Photos"));
    drag(&mut stage, from, to);
    let words = "Copied 1 of 2 items to Work. x: it is not there any more";
    let outcome = Outcome {
        words: words.into(),
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    let away = stage.middle("c.pdf");
    stage.ui.dispatch(Event::MouseMove { pos: away });
    stage.settle();
    assert!(stage.has_text(words));
    let_go(&mut stage, to);
    assert!(!stage.has_text(words), "the user has gone on");
}

#[test]
fn files_from_another_application_are_copied_to_where_they_are_let_go() {
    let files = vec![PathBuf::from("/other/x.txt"), PathBuf::from("/other/y")];
    let names = ["/other/x.txt", "/other/y"];
    let mut stage = Stage::new(Mode::List);
    let list = stage.files().bounds;
    let places = [
        (stage.middle("Photos"), inside("/home", "Photos")),
        (stage.middle("c.pdf"), Place::At("/home".into())),
        (
            point(list.x + 60., list.bottom() - 60.),
            Place::At("/home".into()),
        ),
        (
            stage.button("My work").bounds.center(),
            Place::At("/home/Work/".into()),
        ),
    ];
    // The key is of this window, and the pointer of the system says that it copies.
    stage.ui.set_modifiers(SHIFT);
    for (at, to) in places {
        assert!(stage.ui.files_over(at, &files));
        stage.settle();
        assert!(framed(&stage).is_some_and(|frame| frame.contains(at)));
        assert_eq!(label(&stage), None, "the system has its own");
        assert!(stage.ui.files_drop(at, files.clone()));
        stage.settle();
        assert_eq!(framed(&stage), None);
        assert_eq!(asked(&mut stage), put(&names, to, false));
    }
    let at = stage.middle("Photos");
    stage.ui.files_over(at, &files);
    stage.settle();
    stage.ui.files_exit();
    stage.settle();
    assert_eq!((framed(&stage), asked(&mut stage)), (None, None));
}

#[test]
fn a_folder_that_is_gone_takes_no_files_and_says_so() {
    let mut stage = Stage::new(Mode::List);
    stage.disk.retain(|(path, _)| *path != "/home");
    stage.window.changed("/home");
    stage.settle();
    let list = stage.files().bounds;
    let at = point(list.x + 60., list.bottom() - 60.);
    stage.ui.files_over(at, &["/other/x.txt".into()]);
    stage.settle();
    assert_eq!(framed(&stage), None);
    stage.ui.files_drop(at, vec!["/other/x.txt".into()]);
    stage.settle();
    assert_eq!(asked(&mut stage), None);
    assert!(stage.has_text("Files cannot be put here"));
}

#[test]
fn the_dialog_for_copy_and_move_lets_no_files_through() {
    let files = vec![PathBuf::from("/other/x.txt")];
    for key in ["f5", "f6"] {
        let mut stage = Stage::new(Mode::List);
        let (from, to) = (stage.middle("b.txt"), stage.middle("Photos"));
        // The key may also come while files are dragged.
        drag(&mut stage, from, to);
        stage.key(key);
        let field = stage.ui.focused();
        let middle = stage.button("Choose…").bounds.center();
        // Without a move of the pointer.
        let_go(&mut stage, to);
        assert_eq!((label(&stage), framed(&stage)), (None, None));
        assert_eq!(asked(&mut stage), None);
        for at in [to, middle] {
            assert!(!stage.ui.files_over(at, &files));
            stage.settle();
            assert_eq!(framed(&stage), None);
            assert!(!stage.ui.files_drop(at, files.clone()));
            stage.settle();
            assert_eq!(asked(&mut stage), None);
        }
        assert_eq!(stage.ui.overlays().len(), 1);
        assert_eq!(stage.ui.focused(), field);
        stage.key("enter");
        assert!(matches!(asked(&mut stage), Some(Work::FindFolder { .. })));
    }
}

/// The text in the field for a path, while it is open.
fn typed(stage: &Stage) -> Option<AccessValue> {
    stage.node(Role::TextField, "Path").map(|n| n.value)
}

#[test]
fn a_press_on_a_file_brings_the_path_back_to_take_it() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("l", COMMAND);
    stage.type_text("/home/Photos");
    stage.key("enter");
    let Some(Work::FindFolder { ticket, .. }) = asked(&mut stage) else {
        panic!("it does not look");
    };
    let from = stage.middle("b.txt");
    stage.press(from);
    stage.settle();
    assert_eq!(typed(&stage), None);
    let to = stage.button("Disk").bounds.center();
    for pos in [point(from.x + 3., from.y + 6.), to] {
        stage.ui.dispatch(Event::MouseMove { pos });
        stage.settle();
    }
    // The pane does not go away under the files.
    let found = FoundPath::from(PathBuf::from("/home/Photos"));
    stage.window.found(&mut stage.ui, ticket, Ok(found));
    assert_eq!(stage.window.next_list(), None);
    assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Disk"));
    let_go(&mut stage, to);
    let right = put(&["/home/b.txt"], Place::At("/".into()), false);
    assert_eq!(asked(&mut stage), right);
    assert_eq!(stage.window.path(), Some("/home"));
}

#[test]
fn files_that_only_pass_leave_the_field_for_a_path() {
    let files = vec![PathBuf::from("/other/x.txt")];
    let mut stage = Stage::new(Mode::List);
    let to = stage.middle("Photos");
    stage.key_with("l", COMMAND);
    stage.type_text("/home/W");
    let text = typed(&stage);
    let stays = |stage: &Stage| {
        assert!(text.is_some() && typed(stage) == text);
        let field = stage.node(Role::TextField, "Path").map(|n| n.id);
        assert_eq!(stage.ui.focused(), field);
    };
    assert!(stage.ui.files_over(to, &files));
    stage.settle();
    assert!(framed(&stage).is_some());
    stays(&stage);
    // The field is no folder.
    let field = stage.node(Role::TextField, "Path").expect("the field");
    let field = field.bounds.center();
    assert!(!stage.ui.files_over(field, &files));
    stage.settle();
    assert!(!stage.ui.files_drop(field, files.clone()));
    stage.settle();
    assert_eq!((framed(&stage), asked(&mut stage)), (None, None));
    stays(&stage);
    // Files that are let go elsewhere end it, as a click does.
    assert!(stage.ui.files_drop(to, files));
    stage.settle();
    let right = put(&["/other/x.txt"], inside("/home", "Photos"), false);
    assert_eq!(asked(&mut stage), right);
    assert_eq!(typed(&stage), None);
}

#[test]
fn a_path_can_be_typed_while_files_are_dragged() {
    let mut stage = Stage::new(Mode::List);
    let (from, to) = (stage.middle("b.txt"), stage.middle("Photos"));
    let disk = stage.button("Disk").bounds.center();
    drag(&mut stage, from, disk);
    stage.key_with("l", COMMAND);
    assert_eq!(framed(&stage), None, "the path went");
    stage.ui.dispatch(Event::MouseMove { pos: to });
    stage.settle();
    assert!(typed(&stage).is_some());
    assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Photos"));
    let_go(&mut stage, to);
    let right = put(&["/home/b.txt"], inside("/home", "Photos"), false);
    assert_eq!(asked(&mut stage), right);
    assert_eq!(typed(&stage), None);
}

#[test]
fn files_that_are_let_go_beside_the_path_start_no_typing() {
    let files = vec![PathBuf::from("/other/x.txt")];
    let mut stage = Stage::new(Mode::List);
    let empty = stage.button("Type a path").bounds.center();
    assert_eq!(drop_at(&mut stage, "b.txt", empty), None);
    assert_eq!(typed(&stage), None);
    assert!(!stage.ui.files_over(empty, &files));
    assert!(!stage.ui.files_drop(empty, files));
    stage.settle();
    assert_eq!((typed(&stage), asked(&mut stage)), (None, None));
    // Nor does the release after Escape.
    let from = stage.middle("b.txt");
    drag(&mut stage, from, empty);
    stage.key("escape");
    let_go(&mut stage, empty);
    assert_eq!(typed(&stage), None);
    stage.click_at(empty);
    assert!(typed(&stage).is_some());
}

#[test]
fn the_list_of_a_tag_takes_no_files_but_a_folder_in_it_does() {
    let mut stage = Stage::red(&[("/x", &["sub/", "a.txt"]), ("/y", &["b.txt"])]);
    let list = stage.files().bounds;
    let below = point(list.x + 60., list.bottom() - 60.);
    let mut buttons = stage.ui.access_tree();
    buttons.retain(|n| n.role == Role::Button && n.label == "Red");
    let [tab, crumb] = &buttons[..] else {
        panic!("its name is on the tab and in the path: {buttons:?}");
    };
    assert!(tab.bounds.bottom() <= crumb.bounds.y);
    let crumb = crumb.bounds.center();
    for at in [below, crumb] {
        assert_eq!(drop_at(&mut stage, "b.txt", at), None);
        stage.ui.files_over(at, &["/other/x.txt".into()]);
        stage.settle();
        assert_eq!(framed(&stage), None);
        stage.ui.files_drop(at, vec!["/other/x.txt".into()]);
        stage.settle();
        assert_eq!(asked(&mut stage), None);
        assert!(stage.has_text("Files cannot be put here"));
    }
    let at = stage.middle("sub");
    let right = put(&["/y/b.txt"], inside("/x", "sub"), false);
    assert_eq!(drop_at(&mut stage, "b.txt", at), right);
    // It is in this folder already, though not in the list.
    let mut stage = Stage::red(&[("/x", &["sub/"]), ("/x/sub", &["c.txt"])]);
    let at = stage.middle("sub");
    assert_eq!(drop_at(&mut stage, "c.txt", at), None);
}
