//! The look of the window: the View panel, its size and its colours.

use organza::{AccessValue, Event, PointerButton, Role, point, size};
use oryn_ui::{Mode, Theme, View};

use crate::stage::{COMMAND, Stage};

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
    stage.open_view_panel();
    check(&stage);
}

#[test]
fn every_control_that_is_shown_works() {
    // With the sidebar and without it, the top has another look.
    for sidebar in [true, false] {
        let mut stage = Stage::new(Mode::List);
        if !sidebar {
            stage.click("Hide sidebar");
        }
        // Then there is a way back and one forward.
        stage.double_click("Photos");
        stage.click("home");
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
        assert!(stage.node(Role::Menu, "Folder").is_some());
        check(&stage);
        stage.key("escape");
        stage.open_view_panel();
        check(&stage);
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
