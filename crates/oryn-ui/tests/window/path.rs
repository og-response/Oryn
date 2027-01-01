//! The field in place of the path, for a folder that the user types.

use std::path::PathBuf;

use organza::{
    AccessValue, Color, EditCommand, Event, NodeId, PointerButton, Role, WindowCommand, point, size,
};
use oryn_ui::{FoundPath, Mode, Outcome, Place, PlaceGroup, Theme, TitleBar, View, Work};

use crate::stage::{COMMAND, SHIFT, Stage, folder};
use crate::work::clashes;

const LOOKING: &str = "Looking for the folder…";
pub const NONE: &str = "There is no such folder or file.";

/// The window with b.txt selected and the field open.
fn typing() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.key_with("l", COMMAND);
    stage
}

fn field(stage: &Stage) -> Option<NodeId> {
    stage.node(Role::TextField, "Path").map(|n| n.id)
}

/// The path in the field.
fn text(stage: &Stage) -> String {
    match stage
        .node(Role::TextField, "Path")
        .expect("the field")
        .value
    {
        AccessValue::Text(path) => path,
        value => panic!("no text: {value:?}"),
    }
}

/// The folders in the path, when it is there and not the field.
fn crumbs(stage: &Stage) -> Vec<String> {
    let path = stage.node(Role::Group, "Path").expect("the path").id;
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.parent == Some(path) && n.role == Role::Button);
    let labels = tree.into_iter().map(|n| n.label);
    labels.filter(|label| label != "Type a path").collect()
}

/// The text of every field in the window, also under a dialog.
fn fields(stage: &Stage) -> Vec<String> {
    let (mut found, mut nodes) = (Vec::new(), vec![stage.ui.root()]);
    while let Some(node) = nodes.pop() {
        found.extend(stage.ui.input_text(node).map(String::from));
        nodes.extend(stage.ui.children(node));
    }
    found
}

/// The colour that the text of the field has instead of its usual one.
fn color(stage: &Stage) -> Option<Color> {
    let id = field(stage).expect("the field");
    stage.ui.paint(id).and_then(|paint| paint.text_color)
}

/// Brings the listing of a folder with one file in it.
fn list(stage: &mut Stage, ticket: u32, path: &str, name: &str) {
    let there = folder(path, &[name.to_string()]);
    stage.window.listed(&mut stage.ui, ticket, Ok(there));
    stage.settle();
}

fn files_have_keys(stage: &Stage) -> bool {
    stage.ui.focused() == Some(stage.files().id)
}

/// Types a path in place of the one that is there, and Enter. Returns the ticket.
pub fn enter(stage: &mut Stage, path: &str) -> u32 {
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text(path);
    stage.key("enter");
    let work = stage.window.next_work();
    let Some(Work::FindFolder {
        ticket,
        path: asked,
        opens: true,
    }) = work
    else {
        panic!("it does not look: {work:?}");
    };
    assert_eq!(asked, path);
    ticket
}

/// Answers with a folder and maybe a file in it, before the folder is listed.
pub fn say(stage: &mut Stage, ticket: u32, folder: &str, file: Option<&str>) {
    let found = FoundPath {
        folder: PathBuf::from(folder),
        file: file.map(Into::into),
    };
    stage.window.found(&mut stage.ui, ticket, Ok(found));
}

pub fn refuse(stage: &mut Stage, ticket: u32, why: &str) {
    stage.window.found(&mut stage.ui, ticket, Err(why.into()));
    stage.settle();
}

/// Opens the folder at `path` by its path.
fn go(stage: &mut Stage, path: &str, file: Option<&str>) {
    stage.key_with("l", COMMAND);
    let ticket = enter(stage, path);
    let folder = file.map_or(path, |file| path.trim_end_matches(file));
    let folder = folder.trim_end_matches('/').to_string();
    say(stage, ticket, &folder, file);
    stage.settle();
}

#[test]
fn a_typed_folder_opens_as_a_visit() {
    let mut stage = typing();
    let id = field(&stage).expect("the field");
    assert_eq!(stage.ui.focused(), Some(id));
    assert_eq!((&text(&stage)[..], crumbs(&stage).len()), ("/home", 0));
    assert_eq!(stage.ui.input_selection(id), Some(0..5));
    let ticket = enter(&mut stage, "/home/Photos");
    assert!(stage.has_text(LOOKING) && field(&stage).is_some());
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None, "it looks once");
    say(&mut stage, ticket, "/home/Photos", None);
    assert!(files_have_keys(&stage), "at once");
    say(&mut stage, ticket, "/home/Photos", None);
    stage.settle();
    assert_eq!(crumbs(&stage), ["Disk", "home", "Photos"]);
    assert_eq!(field(&stage), None);
    assert!(!stage.has_text(LOOKING));
    stage.key("down");
    assert_eq!(stage.selected(), ["one.jpg"]);
    stage.click("Back");
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(stage.selected(), ["b.txt"]);
    assert!(!stage.button("Back").can_press, "it was one step");
}

#[test]
fn a_click_in_the_empty_part_of_the_path_opens_the_field_and_one_on_a_folder_goes_there() {
    let mut stage = Stage::at(Mode::List, "/home/Photos");
    for sidebar in ["shown", "hidden"] {
        if sidebar == "hidden" {
            stage.click("Hide sidebar");
        }
        let empty = stage.button("Type a path");
        let last = stage.middle("Photos");
        assert!(empty.can_press && empty.bounds.x > last.x);
        stage.click("Type a path");
        assert_eq!(text(&stage), "/home/Photos", "{sidebar}");
        assert_eq!(stage.ui.focused(), field(&stage));
        stage.key("escape");
        assert_eq!(crumbs(&stage), ["Disk", "home", "Photos"]);
        assert!(files_have_keys(&stage));
        let home = stage.button("home").bounds;
        // The mark between two folders is no empty part.
        stage.click_at(point(home.right() + 5., home.center().y));
        assert_eq!(field(&stage), None);
        stage.click("home");
        assert_eq!(stage.window.path(), Some("/home"));
        assert_eq!(field(&stage), None);
        stage.click("Back");
    }
    // A screen reader presses it too.
    stage.ui.access_press(stage.button("Type a path").id);
    stage.settle();
    assert_eq!(stage.ui.focused(), field(&stage));
}

#[test]
fn the_empty_part_still_moves_a_window_without_a_title_bar_of_the_system() {
    let mut stage = Stage::new(Mode::List);
    let from = stage.middle("Type a path");
    stage.ui.take_window_commands();
    stage.press(from);
    let pos = point(from.x + 20., from.y + 20.);
    stage.ui.dispatch(Event::MouseMove { pos });
    let moves = stage.ui.take_window_commands();
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.settle();
    let own = TitleBar::HERE != TitleBar::System;
    assert_eq!(moves.contains(&WindowCommand::Move), own);
    if own {
        assert_eq!(field(&stage), None, "a drag is no click");
        stage.click("Type a path");
    }
    // The second press of a double click is in the field.
    stage.click_at(from);
    assert!(field(&stage).is_some());
    assert!(stage.ui.take_window_commands().is_empty());
}

#[test]
fn escape_brings_the_path_and_the_keyboard_back() {
    let mut stage = typing();
    stage.type_text("/nowhere");
    stage.key("escape");
    assert_eq!(crumbs(&stage), ["Disk", "home"]);
    assert_eq!(stage.selected(), ["b.txt"], "it is for the field alone");
    assert!(files_have_keys(&stage));
    stage.key_with("f", COMMAND);
    stage.type_text("o");
    assert_eq!(stage.tiles(), ["Photos", "Work"]);
    stage.key_with("l", COMMAND);
    stage.key("escape");
    stage.type_text("rk");
    assert_eq!(stage.tiles(), ["Work"], "the search goes on");
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn what_does_not_open_leaves_the_field_with_its_text_and_says_why() {
    for theme in [Theme::Dark, Theme::Light] {
        let mut stage = Stage::new(Mode::List);
        let view = View {
            theme,
            ..View::default()
        };
        stage.window.set_view(&mut stage.ui, view);
        stage.settle();
        stage.key_with("l", COMMAND);
        let usual = color(&stage);
        let ticket = enter(&mut stage, "/home/Wrok");
        refuse(&mut stage, ticket, NONE);
        assert!(stage.has_text(NONE));
        assert_eq!(text(&stage), "/home/Wrok");
        assert_eq!(stage.ui.focused(), field(&stage));
        assert_ne!(color(&stage), usual);
        // Work that ends meanwhile does not take the words away.
        stage.window.worked(&mut stage.ui, Outcome::default());
        stage.settle();
        assert!(stage.has_text(NONE));
        stage.ui.edit(EditCommand::Delete(organza::Motion::Left));
        stage.settle();
        assert!(!stage.has_text(NONE));
        assert_eq!(color(&stage), usual);
        let ticket = enter(&mut stage, "/home/Work");
        say(&mut stage, ticket, "/home/Work", None);
        stage.settle();
        assert_eq!(stage.window.path(), Some("/home/Work"));
    }
}

#[test]
fn a_late_answer_does_nothing() {
    type Act = fn(&mut Stage);
    let acts: [(&str, Act, &str); 8] = [
        ("escape", |s| s.key("escape"), "/home"),
        ("more typing", |s| s.type_text("x"), "/home"),
        ("a click in the files", |s| s.click("c.pdf"), "/home"),
        ("a click elsewhere", |s| s.click("Details"), "/home"),
        (
            "another tab",
            |s| {
                s.key_with("t", COMMAND);
            },
            "/home",
        ),
        ("another place", |s| s.click("My work"), "/home/Work"),
        (
            "the way back",
            |s| {
                let pos = s.middle("b.txt");
                s.press_with(PointerButton::Back, pos);
            },
            "/home/Work",
        ),
        (
            "another folder",
            |s| {
                s.window.visit("/home/Work");
                s.settle();
            },
            "/home/Work",
        ),
    ];
    for (name, act, path) in acts {
        let mut stage = Stage::at(Mode::List, "/home/Work");
        stage.disk.push(("/home/Work/", Vec::new()));
        stage.click("home");
        stage.key_with("l", COMMAND);
        let ticket = enter(&mut stage, "/home/Photos");
        act(&mut stage);
        for found in [true, false] {
            if found {
                say(&mut stage, ticket, "/home/Photos", None);
            } else {
                refuse(&mut stage, ticket, NONE);
            }
            assert_eq!(stage.window.next_list(), None, "{name}");
            stage.settle();
        }
        assert_eq!(stage.window.path(), Some(path), "{name}");
        assert!(!stage.has_text(NONE) && !stage.has_text(LOOKING), "{name}");
        assert_eq!(field(&stage).is_some(), name == "more typing", "{name}");
    }
}

#[test]
fn a_file_is_selected_in_its_folder() {
    let mut stage = Stage::new(Mode::Grid);
    go(&mut stage, "/many/file 900.txt", Some("file 900.txt"));
    assert_eq!(stage.window.path(), Some("/many"));
    assert_eq!(stage.selected(), ["file 900.txt"]);
    assert!(stage.in_view("file 900.txt") && files_have_keys(&stage));
    stage.key_with("f", COMMAND);
    stage.type_text("file 1");
    // In the open folder it is no step, and the search does not hide it.
    go(&mut stage, "/many/file 20.txt", Some("file 20.txt"));
    assert_eq!(stage.selected(), ["file 20.txt"]);
    assert!(stage.in_view("file 20.txt"));
    stage.click("Back");
    assert_eq!(stage.window.path(), Some("/home"));
}

#[test]
fn a_file_that_the_system_hides_comes_into_view() {
    let mut stage = Stage::new(Mode::List);
    let photos = stage.disk.iter_mut().find(|(p, _)| *p == "/home/Photos");
    let names = &mut photos.expect("the folder").1;
    names.push(".secret".into());
    go(&mut stage, "/home/Photos/two.jpg", Some("two.jpg"));
    assert!(!stage.window.file_view().hidden);
    assert_eq!(stage.selected(), ["two.jpg"]);
    go(&mut stage, "/home/Photos/.secret", Some(".secret"));
    assert_eq!(stage.selected(), [".secret"]);
    assert!(stage.window.file_view().hidden);
}

#[test]
fn a_folder_that_fails_after_all_forgets_the_file() {
    let mut stage = typing();
    let ticket = enter(&mut stage, "/gone/two.jpg");
    say(&mut stage, ticket, "/gone", Some("two.jpg"));
    stage.settle();
    assert!(stage.has_text("No such folder"));
    assert_eq!(crumbs(&stage), ["Disk", "home"]);
    stage.click("Photos");
    stage.key("enter");
    assert_eq!(stage.window.path(), Some("/home/Photos"));
    assert!(stage.selected().is_empty());
}

#[test]
fn a_folder_that_is_asked_for_after_the_file_has_nothing_selected() {
    let mut stage = typing();
    let ticket = enter(&mut stage, "/home/Photos/two.jpg");
    say(&mut stage, ticket, "/home/Photos", Some("two.jpg"));
    stage.window.visit("/home/Photos");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Photos"));
    assert!(stage.selected().is_empty());
}

#[test]
fn the_path_as_it_was_leads_nowhere() {
    let broken = "/home/two\nlines ";
    let mut stage = Stage::new(Mode::List);
    stage.disk.push((broken, vec!["a.txt".into()]));
    stage.window.visit(broken);
    stage.settle();
    stage.key("down");
    for gone in [false, true] {
        if gone {
            stage.disk.retain(|(path, _)| *path != broken);
            stage.window.changed(broken);
            stage.settle();
        }
        stage.key_with("l", COMMAND);
        assert_eq!(text(&stage), "/home/two lines ");
        stage.key("enter");
        assert_eq!(stage.window.next_work(), None);
        assert_eq!(field(&stage), None);
        assert!(files_have_keys(&stage));
        assert_eq!(stage.window.path(), Some(broken));
        assert_eq!(stage.selected().len(), usize::from(!gone));
    }
    // Typed by the user, it is the path of another folder.
    stage.key_with("l", COMMAND);
    stage.type_text("/");
    enter(&mut stage, "/home/two lines ");
}

#[test]
fn a_window_whose_folder_did_not_open_can_go_to_another() {
    let mut stage = Stage::at(Mode::List, "/gone");
    stage.key_with("l", COMMAND);
    assert_eq!(text(&stage), "/gone");
    let ticket = enter(&mut stage, "/gone");
    refuse(&mut stage, ticket, NONE);
    let ticket = enter(&mut stage, "/home");
    say(&mut stage, ticket, "/home", None);
    stage.settle();
    assert_eq!(crumbs(&stage), ["Disk", "home"]);
}

#[test]
fn the_keys_stay_in_the_field() {
    let mut stage = typing();
    stage.type_text("/home/Photos");
    let command_shift = organza::KeyModifiers {
        shift: true,
        ..COMMAND
    };
    for name in [
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "f2",
        "f5",
        "f6",
        "f7",
        "f8",
        "delete",
        "backspace",
    ] {
        stage.key(name);
        stage.key_with(name, SHIFT);
        stage.key_with(name, COMMAND);
    }
    for name in ["a", "c", "x", "v", "z", "d", "o", "[", "]"] {
        stage.key_with(name, COMMAND);
    }
    stage.key_with("n", command_shift);
    assert_eq!(stage.window.next_work(), None);
    assert_eq!(stage.window.next_list(), None);
    assert_eq!(stage.selected(), ["b.txt"]);
    assert!(stage.ui.overlays().is_empty(), "no dialog");
    assert_eq!(text(&stage), "/home/Photos");
    // The same key selects all of it again.
    let id = field(&stage).expect("the field");
    stage
        .ui
        .edit(EditCommand::Move(organza::Motion::Left, false));
    stage.key_with("l", COMMAND);
    assert_eq!(stage.ui.input_selection(id), Some(0..12));
    // Those of the window work.
    stage.key_with("2", COMMAND);
    assert_eq!(stage.window.file_view().mode, Mode::Grid);
    assert_eq!(text(&stage), "/home/Photos");
    stage.key_with("f", COMMAND);
    assert_eq!(field(&stage), None);
    stage.type_text("a.j");
    assert_eq!(stage.tiles(), ["a.jpg"]);
}

#[test]
fn tab_leaves_the_field_for_the_control_beside_it() {
    for (held, to) in [(Default::default(), "Search"), (SHIFT, "New tab")] {
        let mut stage = Stage::at(Mode::List, "/home/Photos");
        stage.key_with("l", COMMAND);
        stage.key_with("tab", held);
        assert_eq!(field(&stage), None);
        let tree = stage.ui.access_tree();
        let focused = tree.iter().find(|n| n.focused).expect("a control");
        assert_eq!(focused.label, to);
    }
}

#[test]
fn a_dialog_and_a_panel_keep_the_key() {
    type Act = fn(&mut Stage);
    let acts: [(&str, Act); 3] = [
        ("a dialog", |s| s.key("f2")),
        ("the panel", |s| s.open_view_panel()),
        ("the settings", |s| s.open_settings(Some(true))),
    ];
    for (name, open) in acts {
        let mut stage = Stage::new(Mode::List);
        stage.click("b.txt");
        open(&mut stage);
        let before = (fields(&stage), stage.ui.focused());
        stage.key_with("l", COMMAND);
        assert!(!stage.ui.overlays().is_empty(), "{name}");
        assert_eq!((fields(&stage), stage.ui.focused()), before, "{name}");
    }
}

/// Presses a control as a mouse does, or as a screen reader does, which leaves
/// the keyboard where it is.
fn use_control(stage: &mut Stage, label: &str, by_mouse: bool) {
    let mut tree = stage.ui.access_tree().into_iter();
    let control = tree.find(|n| n.label == label && n.can_press);
    let control = control.unwrap_or_else(|| panic!("no {label}"));
    if by_mouse {
        stage.click_at(control.bounds.center());
    } else {
        stage.ui.access_press(control.id);
        stage.settle();
    }
}

/// Whether the window asks the host for the folder that was typed.
fn goes_to_photos(stage: &mut Stage) -> bool {
    let mut asked = std::iter::from_fn(|| stage.window.next_list());
    asked.any(|request| request.place == Place::At("/home/Photos".into()))
}

#[test]
fn what_opens_a_dialog_or_a_panel_ends_the_look_for_the_folder() {
    let trash = if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    };
    for by_mouse in [true, false] {
        for label in [
            "New folder",
            "View: List",
            "Rename",
            trash,
            "Details",
            "Settings",
            "Hide sidebar",
            "Two panes",
        ] {
            // Without a mouse the field stays for it, as with its key.
            if label == "Two panes" && !by_mouse {
                continue;
            }
            let mut stage = typing();
            let ticket = enter(&mut stage, "/home/Photos");
            use_control(&mut stage, label, by_mouse);
            let mut left = fields(&stage);
            left.retain(|text| text == "/home/Photos");
            assert!(left.is_empty(), "{label}");
            say(&mut stage, ticket, "/home/Photos", None);
            assert!(!goes_to_photos(&mut stage), "{label}");
            assert_eq!(stage.window.path(), Some("/home"), "{label}");
        }
    }
    for item in [
        "Copy to…",
        "Move to…",
        "Rename",
        "New folder",
        "Delete permanently…",
    ] {
        let mut stage = typing();
        let ticket = enter(&mut stage, "/home/Photos");
        let on = if item == "New folder" {
            let files = stage.files().bounds;
            point(files.x + 300., files.bottom() - 20.)
        } else {
            stage.middle("b.txt")
        };
        stage.press_with(PointerButton::Secondary, on);
        let node = stage.node(Role::MenuItem, item);
        let node = node.unwrap_or_else(|| panic!("no {item}"));
        stage.click_at(node.bounds.center());
        assert!(!stage.ui.overlays().is_empty(), "{item}");
        say(&mut stage, ticket, "/home/Photos", None);
        assert!(!goes_to_photos(&mut stage), "{item}");
    }
}

#[test]
fn the_key_for_the_settings_ends_the_field_and_they_give_the_keyboard_to_the_files() {
    let mut stage = typing();
    let ticket = enter(&mut stage, "/home/Photos");
    stage.open_settings(Some(true));
    assert!(fields(&stage).iter().all(|text| text != "/home/Photos"));
    say(&mut stage, ticket, "/home/Photos", None);
    assert!(!goes_to_photos(&mut stage));
    stage.key("escape");
    assert!(stage.ui.overlays().is_empty() && files_have_keys(&stage));
    assert_eq!(crumbs(&stage), ["Disk", "home"]);
}

#[test]
fn an_answer_under_a_question_of_the_host_counts() {
    for quit in [false, true] {
        let mut stage = typing();
        let ticket = enter(&mut stage, "/home/Photos");
        if quit {
            assert!(
                stage
                    .window
                    .ask_to_quit(&mut stage.ui, oryn_ui::Unfinished::Work)
            );
        } else {
            stage.window.ask(&mut stage.ui, clashes());
        }
        stage.settle();
        say(&mut stage, ticket, "/home/Photos", None);
        stage.settle();
        assert_eq!(stage.window.path(), Some("/home/Photos"));
        assert!(!stage.ui.overlays().is_empty(), "the question stays");
        stage.key("escape");
        assert!(stage.ui.overlays().is_empty() && files_have_keys(&stage));
        assert_eq!(crumbs(&stage), ["Disk", "home", "Photos"]);
    }
}

#[test]
fn escape_goes_back_to_the_button_that_a_key_pressed() {
    let mut stage = Stage::new(Mode::List);
    stage.ui.focus_visible(stage.button("Type a path").id);
    stage.key("space");
    assert_eq!(stage.ui.focused(), field(&stage));
    stage.key("escape");
    assert!(stage.button("Type a path").focused);
}

#[test]
fn a_folder_that_is_open_already_is_no_step() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "/home/Photos", None);
    stage.click("Back");
    go(&mut stage, "/home/c.pdf", Some("c.pdf"));
    assert_eq!(stage.selected(), ["c.pdf"]);
    go(&mut stage, "/home//", None);
    assert!(!stage.button("Back").can_press);
    stage.click("Forward");
    assert_eq!(stage.window.path(), Some("/home/Photos"));
}

#[test]
fn the_path_as_it_was_ends_the_way_to_another_folder() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/home/Photos");
    let late = stage.window.next_list().expect("a listing").ticket;
    stage.key_with("l", COMMAND);
    stage.key("enter");
    list(&mut stage, late, "/home/Photos", "one.jpg");
    assert_eq!(stage.window.path(), Some("/home"));
    assert!(!stage.button("Back").can_press);
}

#[test]
fn an_open_panel_shows_that_the_hidden_files_came() {
    let mut stage = typing();
    let ticket = enter(&mut stage, "/home/Photos/.secret");
    say(&mut stage, ticket, "/home/Photos", Some(".secret"));
    let ticket = stage.window.next_list().expect("a listing").ticket;
    stage.open_view_panel();
    let shows = |stage: &Stage| stage.button("Hidden files").value;
    assert_eq!(shows(&stage), AccessValue::Toggled(false));
    list(&mut stage, ticket, "/home/Photos", ".secret");
    assert_eq!(shows(&stage), AccessValue::Toggled(true));
}

#[test]
fn hidden_files_that_a_tab_behind_brings_are_counted_in_the_one_in_front() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| names.push(".dot".into()));
    stage.key_with("t", COMMAND);
    stage.key_with("l", COMMAND);
    let ticket = enter(&mut stage, "/home/Photos/.secret");
    say(&mut stage, ticket, "/home/Photos", Some(".secret"));
    let ticket = stage.window.next_list().expect("a listing").ticket;
    stage.click_at(stage.middle("home"));
    assert!(stage.has_text("5 items"));
    list(&mut stage, ticket, "/home/Photos", ".secret");
    assert_eq!(stage.window.path(), Some("/home"));
    assert!(stage.has_text("6 items"));
}

#[test]
fn long_names_leave_a_place_to_click() {
    let mut stage = Stage::new(Mode::List);
    let name = "a folder with a name that is as long as this one";
    let long: &'static str = Box::leak(format!("/{name}/{name}/{name}/{name}").into());
    stage.disk.push((long, Vec::new()));
    stage.window.visit(long);
    for width in [1200., 900., 600.] {
        stage.ui.set_viewport(size(width, 700.), 2.);
        stage.settle();
        let empty = stage.button("Type a path").bounds;
        assert!(empty.w >= 24., "{} at {width}", empty.w);
    }
}

#[test]
fn a_question_of_the_host_gives_the_field_back() {
    let mut stage = typing();
    stage.type_text("/home/Pho");
    stage.window.ask(&mut stage.ui, clashes());
    stage.settle();
    assert_ne!(stage.ui.focused(), field(&stage));
    stage.key("escape");
    assert_eq!(stage.window.next_work(), Some(Work::Settle(None)));
    stage.type_text("tos");
    assert_eq!(text(&stage), "/home/Photos");
}

#[test]
fn a_menu_brings_the_path_back() {
    for label in ["c.pdf", "My work"] {
        let mut stage = typing();
        let at = stage.middle(label);
        stage.press_with(PointerButton::Secondary, at);
        assert_eq!(field(&stage), None, "{label}");
        assert!(!stage.ui.overlays().is_empty());
        stage.key("escape");
        assert!(files_have_keys(&stage));
    }
}

#[test]
fn a_folder_that_was_asked_for_before_comes_under_the_field() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/home/Photos");
    stage.key_with("l", COMMAND);
    assert_eq!(text(&stage), "/home");
    stage.type_text("/home/Work");
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"], "it came");
    assert_eq!(text(&stage), "/home/Work");
    assert_eq!(stage.ui.focused(), field(&stage));
    stage.key("escape");
    assert_eq!(crumbs(&stage), ["Disk", "home", "Photos"]);
    assert!(files_have_keys(&stage));
}

#[test]
fn the_field_is_for_the_active_pane() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    go(&mut stage, "/home/Photos", None);
    assert_eq!(stage.tiles_in(&stage.side("left")).len(), 2);
    assert_eq!(stage.tiles_in(&stage.side("right")).len(), 5);
    // A press of any button in the other pane ends it, and its answer.
    for button in [
        PointerButton::Primary,
        PointerButton::Secondary,
        PointerButton::Middle,
    ] {
        for (side, other) in [("left", "right"), ("right", "left")] {
            let from = stage.side(side).bounds;
            stage.click_at(point(from.x + 40., from.bottom() - 20.));
            stage.key_with("l", COMMAND);
            let ticket = enter(&mut stage, "/home/Work");
            let to = stage.side(other).bounds;
            stage.press_with(button, point(to.x + 40., to.bottom() - 20.));
            assert_eq!(field(&stage), None);
            say(&mut stage, ticket, "/home/Work", None);
            assert_eq!(stage.window.next_list(), None);
            stage.key("escape");
            assert_eq!(stage.files().id, stage.side(other).id);
            assert!(files_have_keys(&stage));
        }
    }
    // With one pane again it stays, as its pane does.
    stage.key_with("l", COMMAND);
    let path = text(&stage);
    stage.key_with("\\", COMMAND);
    assert_eq!(text(&stage), path);
    assert_eq!(stage.ui.focused(), field(&stage));
}

#[test]
fn a_tab_that_closes_takes_the_field_with_it() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("t", COMMAND);
    go(&mut stage, "/home/Photos", None);
    stage.key_with("l", COMMAND);
    stage.type_text("/home/Work");
    stage.key_with("w", COMMAND);
    assert_eq!(crumbs(&stage), ["Disk", "home"]);
    assert!(files_have_keys(&stage));
}

#[test]
fn what_is_selected_in_the_field_stays_so_when_the_window_gets_narrow() {
    for selected in [0..5, 1..3, 2..2] {
        let mut stage = typing();
        let id = field(&stage).expect("the field");
        stage.ui.set_input_selection(id, selected.clone());
        stage.ui.set_viewport(size(600., 700.), 2.);
        stage.settle();
        let now = field(&stage).expect("the field");
        assert_ne!(now, id, "the toolbar is another one");
        assert_eq!(stage.ui.input_selection(now), Some(selected.clone()));
        stage.type_text("x");
        let mut right = "/home".to_string();
        right.replace_range(selected, "x");
        assert_eq!(text(&stage), right);
    }
}

#[test]
fn the_field_goes_on_when_the_window_gets_narrow_and_wide() {
    let mut stage = typing();
    let long = format!("/home/{}/end", "deep/".repeat(60));
    let ticket = enter(&mut stage, &long);
    refuse(&mut stage, ticket, NONE);
    for width in [600., 1200.] {
        stage.ui.set_viewport(size(width, 700.), 2.);
        stage.settle();
        assert_eq!(text(&stage), long);
        let id = field(&stage).expect("the field");
        assert_eq!(stage.ui.focused(), Some(id));
        assert!(stage.has_text(NONE) && color(&stage).is_some());
        let seen = stage.ui.input_seen(id).expect("a part of it");
        assert_eq!(seen.end, long.len(), "in a window {width} wide");
        assert!(seen.start > 0);
    }
    let ticket = enter(&mut stage, "/home/Work");
    say(&mut stage, ticket, "/home/Work", None);
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work"));
}

#[test]
fn a_long_path_is_selected_with_its_end_in_view() {
    let mut stage = Stage::at(Mode::List, "/home/Work");
    let long: &'static str = Box::leak(format!("/home{}", "/deep".repeat(60)).into());
    stage.disk.push((long, Vec::new()));
    stage.window.visit(long);
    stage.settle();
    for width in [1200., 640.] {
        stage.ui.set_viewport(size(width, 700.), 2.);
        stage.settle();
        let empty = stage.button("Type a path").bounds;
        assert!(
            empty.w >= 24. && empty.h >= 24.,
            "there is a place to click"
        );
        let search = stage.node(Role::TextField, "Search").expect("it").bounds;
        assert!(empty.right() <= search.x);
        stage.click("Type a path");
        let id = field(&stage).expect("the field");
        let seen = stage.ui.input_seen(id).expect("a part of it");
        assert_eq!(seen.end, long.len());
        assert_eq!(stage.ui.input_selection(id), Some(0..long.len()));
        stage.key("escape");
    }
}

#[test]
fn another_theme_and_other_places_leave_a_window_that_works() {
    let mut stage = typing();
    stage.type_text("/home/Pho");
    stage
        .window
        .set_places(&mut stage.ui, Vec::<PlaceGroup>::new());
    stage.settle();
    assert_eq!(stage.ui.focused(), field(&stage), "a disk that came");
    let light = View {
        theme: Theme::Light,
        ..View::default()
    };
    stage.window.set_view(&mut stage.ui, light);
    stage.settle();
    assert_eq!(crumbs(&stage), ["Disk", "home"]);
    assert!(files_have_keys(&stage));
    go(&mut stage, "/home/Photos", None);
    assert_eq!(stage.window.path(), Some("/home/Photos"));
}
