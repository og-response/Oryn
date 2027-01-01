//! The look of the window: the View panel, its size and its colours.

use organza::{AccessValue, Event, KeyModifiers, PointerButton, Role, point, size};
use oryn_ui::{Mode, Theme, View};

use crate::stage::{COMMAND, SHIFT, Stage};

#[test]
fn the_view_panel_changes_the_view_and_says_which_one_is_on() {
    let mut stage = Stage::new(Mode::Grid);
    assert!(stage.node(Role::PopUpButton, "View: Grid").is_some());
    stage.open_view_panel();
    assert_eq!(stage.button("Grid").value, AccessValue::Toggled(true));
    stage.click("List");
    assert_eq!(stage.window.file_view().mode, Mode::List);
    assert_eq!(stage.button("List").value, AccessValue::Toggled(true));
    assert!(
        stage.node(Role::Group, "Row height").is_some(),
        "the list has its own options"
    );
    stage.click("Roomy");
    stage.key("escape");
    assert!(stage.node(Role::PopUpButton, "View: List").is_some());
    let rows = stage.tile_nodes();
    assert_eq!(rows[0].bounds.h, 42.);
}

/// Presses the key that shows and hides hidden files.
pub fn press_hidden_key(stage: &mut Stage) {
    if cfg!(target_os = "macos") {
        let held = KeyModifiers {
            command: true,
            ..SHIFT
        };
        assert!(stage.key_with(">", held));
    } else {
        assert!(stage.key_with("h", COMMAND));
    }
}

#[test]
fn the_key_shows_and_hides_hidden_files_in_every_tab() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| {
        names.extend([".git/", ".env"].map(Into::into))
    });
    let usual = ["Photos", "Work", "a.jpg", "b.txt", "c.pdf"];
    assert_eq!(stage.tiles(), usual);
    assert!(stage.has_text("5 items"));
    press_hidden_key(&mut stage);
    let all = [".git", "Photos", "Work", ".env", "a.jpg", "b.txt", "c.pdf"];
    assert_eq!(stage.tiles(), all);
    assert_eq!(stage.tile(".env").help, "Hidden");
    assert_eq!(stage.tile("a.jpg").help, "");
    stage.key_with("t", COMMAND);
    assert_eq!(stage.tiles(), all, "a new tab");
    stage.click(".env");
    stage.click_with("b.txt", COMMAND);
    press_hidden_key(&mut stage);
    assert_eq!(stage.tiles(), usual);
    assert_eq!(stage.selected(), ["b.txt"]);
    assert_eq!(stage.tile("a.jpg").help, "", "its tile was that of .env");
    stage.key_with("w", COMMAND);
    assert_eq!(stage.tiles(), usual, "the tab that was behind");
}

#[test]
fn the_panel_and_the_menu_show_whether_hidden_files_are_shown() {
    let mut stage = Stage::at(Mode::List, "/home/Work");
    let menu = |stage: &mut Stage, item: &str| {
        stage.press_with(PointerButton::Secondary, point(500., 400.));
        let item = stage.node(Role::MenuItem, item).expect("the item");
        stage.click_at(item.bounds.center());
    };
    stage.open_view_panel();
    let hidden = |stage: &Stage| stage.button("Hidden files").value;
    assert_eq!(hidden(&stage), AccessValue::Toggled(false));
    stage.click("Hidden files");
    assert_eq!(hidden(&stage), AccessValue::Toggled(true));
    assert!(stage.window.file_view().hidden);
    press_hidden_key(&mut stage);
    assert_eq!(hidden(&stage), AccessValue::Toggled(false));
    stage.key("escape");
    menu(&mut stage, "Show hidden files");
    assert!(stage.window.file_view().hidden);
    menu(&mut stage, "Hide hidden files");
    assert!(!stage.window.file_view().hidden);
}

#[test]
fn a_folder_with_only_hidden_files_does_not_say_that_it_is_empty() {
    let mut stage = Stage::at(Mode::List, "/home/Work");
    assert!(stage.has_text("This folder is empty"));
    stage.change("/home/Work", |names| names.push(".env".into()));
    assert!(stage.has_text("All files in this folder are hidden"));
    press_hidden_key(&mut stage);
    assert_eq!(stage.tiles(), [".env"]);
}

#[test]
fn a_second_click_on_the_view_button_closes_its_panel() {
    let mut stage = Stage::new(Mode::Grid);
    let button = stage.view_button();
    stage.click_at(button);
    assert!(stage.node(Role::Button, "List").is_some());
    stage.click_at(button);
    assert!(stage.node(Role::Button, "List").is_none());
}

#[test]
fn another_window_size_closes_the_menu_and_fits_the_files_in() {
    let mut stage = Stage::at(Mode::Grid, "/many");
    let (at, before) = (stage.middle("file 0.txt"), stage.tiles().len());
    stage.press_with(PointerButton::Secondary, at);
    stage.ui.set_viewport(size(900., 500.), 2.);
    stage.settle();
    assert!(stage.node(Role::Menu, "Selected files").is_none());
    let tiles = stage.tile_nodes();
    assert!(tiles.len() < before);
    let files = stage.node(Role::List, "Files").expect("the files").bounds;
    let right = tiles
        .iter()
        .map(|n| n.bounds.x + n.bounds.w)
        .fold(0., f32::max);
    assert!(right <= files.x + files.w, "no tile is cut off at the side");
}

#[test]
fn a_narrow_window_leaves_room_for_the_files_and_a_wide_one_gets_everything_back() {
    let mut stage = Stage::new(Mode::List);
    let shown =
        |stage: &Stage| ["Places", "Details"].map(|label| stage.node(Role::Group, label).is_some());
    let wide = stage.ui.viewport();
    for (width, expected) in [
        (900., [true, false]),
        (600., [false, false]),
        (wide.w, [true, true]),
    ] {
        stage.ui.set_viewport(size(width, 700.), 2.);
        stage.settle();
        assert_eq!(shown(&stage), expected, "at {width}");
        let files = stage.node(Role::List, "Files").expect("the files").bounds;
        assert!(files.w >= 470., "at {width} the files have {}", files.w);
    }
}

#[test]
fn every_control_has_a_name() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    let check = |stage: &Stage| {
        for node in stage.ui.access_tree() {
            let named = !node.label.is_empty() || node.role == Role::Group && !node.focusable;
            assert!(named, "a {:?} at {:?} has no label", node.role, node.bounds);
        }
    };
    check(&stage);
    stage.click("Two panes");
    check(&stage);
    stage.open_view_panel();
    check(&stage);
    stage.key("escape");
    stage.open_settings(Some(true));
    check(&stage);
}

#[test]
fn every_control_that_is_shown_works() {
    // With the sidebar and without it, the top has another look. Narrow windows
    // leave some controls out.
    let looks = [(true, false), (false, false), (true, true), (false, true)];
    let looks = looks.into_iter();
    let cases = looks.flat_map(|look| [1200., 1000., 900., 640.].map(|width| (look, width)));
    for ((sidebar, panes), width) in cases {
        let mut stage = Stage::new(Mode::List);
        if panes {
            stage.click("Two panes");
            // The other one has another folder, so that each file is there once.
            stage.key("tab");
            stage.window.visit("/home/Work");
            stage.settle();
            stage.key("tab");
        }
        if !sidebar {
            stage.click("Hide sidebar");
        }
        stage.ui.set_viewport(size(width, 800.), 2.);
        stage.settle();
        // Then there is a way back and one forward.
        stage.double_click("Photos");
        stage.window.visit("/home");
        stage.settle();
        stage.double_click("Work");
        stage.click("Back");
        stage.click("a.jpg");
        let check = |stage: &Stage| {
            for node in stage.ui.access_tree() {
                assert!(!node.disabled, "{:?} {} is off", node.role, node.label);
            }
        };
        check(&stage);
        let file = stage.middle("a.jpg");
        stage.press_with(PointerButton::Secondary, file);
        assert!(stage.node(Role::Menu, "Selected files").is_some());
        check(&stage);
        stage.key("escape");
        let below = stage.middle("c.pdf") + point(0., 200.);
        stage.press_with(PointerButton::Secondary, below);
        assert_eq!(stage.window.path(), Some("/home"));
        assert!(stage.node(Role::Menu, "Folder").is_some());
        check(&stage);
        stage.key("escape");
        stage.open_view_panel();
        check(&stage);
        stage.key("escape");
        for updates in [Some(true), None] {
            stage.open_settings(updates);
            check(&stage);
            stage.key("escape");
        }
    }
}

#[test]
fn another_theme_keeps_the_folder_the_selection_and_the_place() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.scroll(900.);
    let seen = stage.tiles();
    stage.click(&seen[10]);
    let view = View {
        theme: Theme::Light,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert_eq!(stage.tiles(), seen);
    assert_eq!(stage.selected(), [seen[10].clone()]);
}

#[test]
fn nothing_asks_for_a_frame_at_rest() {
    let mut stage = Stage::new(Mode::Grid);
    stage.frame();
    assert!(!stage.ui.wants_frame());
}

#[test]
fn escape_closes_a_panel_that_opens_in_the_same_frame() {
    let mut stage = Stage::new(Mode::Grid);
    stage.click("Work");
    let pos = stage.view_button();
    stage.ui.dispatch(Event::MouseDown { pos });
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.key("escape");
    assert!(stage.node(Role::Button, "List").is_none());
    assert_eq!(stage.selected(), ["Work"]);
}

#[test]
fn a_menu_that_opens_in_the_same_frame_gets_the_key() {
    for (key, open) in [("down", true), ("escape", false)] {
        let mut stage = Stage::new(Mode::List);
        let pos = stage.middle("Work");
        stage.ui.dispatch(Event::MouseMove { pos });
        let button = PointerButton::Secondary;
        stage.ui.dispatch(Event::ButtonDown { pos, button });
        stage.send_key(key);
        stage.frame();
        let menu = stage.node(Role::Menu, "Selected files");
        assert_eq!(menu.is_some(), open, "after {key}");
        stage.key("escape");
        assert_eq!(stage.selected(), if open { &["Work"][..] } else { &[] });
    }
}

#[test]
fn the_keys_of_the_views_work_in_the_panel_that_shows_them() {
    let mut stage = Stage::new(Mode::Grid);
    stage.open_view_panel();
    stage.key_with("1", COMMAND);
    assert_eq!(stage.button("List").value, AccessValue::Toggled(true));
    stage.key("escape");
    let at = stage.middle("Work");
    stage.press_with(PointerButton::Secondary, at);
    stage.key_with("2", COMMAND);
    assert_eq!(
        stage.window.file_view().mode,
        Mode::List,
        "a menu has the keys"
    );
}
