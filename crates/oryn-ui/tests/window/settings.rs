//! The Settings panel, with the mouse, the keyboard and a screen reader.

use organza::{AccessNode, AccessValue, Event, PointerButton, Role, point, size};
use oryn_ui::{Clash, Clashes, Facts, Mode, Setting, Settings, Theme, View, Work};

use crate::stage::{COMMAND, Stage};

fn is_open(stage: &Stage) -> bool {
    stage.node(Role::Dialog, "Settings").is_some()
}

fn switch(stage: &Stage) -> AccessNode {
    let switch = stage.node(Role::Switch, "Look for updates");
    switch.expect("the switch")
}

fn focused(stage: &Stage) -> Option<String> {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.focused).map(|n| n.label)
}

#[test]
fn the_button_in_the_sidebar_opens_the_settings_and_a_press_beside_them_closes_them() {
    let mut stage = Stage::new(Mode::List);
    let settings = Settings {
        updates: Some(false),
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.click("Settings");
    let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
    assert_eq!(switch(&stage).value, AccessValue::Toggled(false));
    assert!(switch(&stage).help.contains("every four hours"));
    stage.click_at(point(panel.bounds.x + 30., panel.bounds.bottom() - 5.));
    assert!(is_open(&stage), "a press in the panel");
    stage.click_at(point(panel.bounds.x - 30., panel.bounds.y));
    assert!(!is_open(&stage));
    stage.click("Settings");
    stage.click("Close");
    assert!(!is_open(&stage));
}

#[test]
fn the_switch_asks_for_what_it_shows() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let mut works = Vec::new();
    for on in [false, true] {
        stage.click_at(switch(&stage).bounds.center());
        assert_eq!(switch(&stage).value, AccessValue::Toggled(on));
        works.push(stage.window.next_work());
    }
    // Two presses in one frame are two changes.
    stage.ui.focus(switch(&stage).id);
    for _ in 0..2 {
        assert!(stage.send_key("space"));
    }
    stage.settle();
    assert_eq!(switch(&stage).value, AccessValue::Toggled(true));
    works.extend([stage.window.next_work(), stage.window.next_work()]);
    let set = |on| Some(Work::Set(Setting::Updates(on)));
    assert_eq!(works, [set(false), set(true), set(false), set(true)]);
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_keyboard_goes_into_the_settings_stays_there_and_comes_back() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
    stage.open_settings(Some(true));
    for label in ["Settings", "Close", "Look for updates", "Close"] {
        assert_eq!(focused(&stage).as_deref(), Some(label));
        stage.key("tab");
    }
    stage.key("down");
    stage.key("escape");
    assert!(!is_open(&stage));
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.key_with("f", COMMAND);
    stage.open_settings(None);
    assert_eq!(focused(&stage).as_deref(), Some("Settings"));
    stage.key("tab");
    assert_eq!(focused(&stage).as_deref(), Some("Close"));
    stage.key("enter");
    assert!(!is_open(&stage));
    assert_eq!(focused(&stage).as_deref(), Some("Search"));
}

#[test]
fn a_key_that_is_still_held_from_opening_changes_nothing() {
    for key in ["enter", "space"] {
        let mut stage = Stage::new(Mode::List);
        let updates = Some(true);
        stage
            .window
            .set_settings(&mut stage.ui, Settings { updates }, None);
        let button = stage.button("Settings").id;
        stage.ui.focus(button);
        for _ in 0..5 {
            stage.key(key);
            assert!(is_open(&stage));
        }
        assert_eq!(switch(&stage).value, AccessValue::Toggled(true));
        assert_eq!(stage.window.next_work(), None);
    }
}

#[test]
fn only_the_main_button_of_the_mouse_closes_the_settings() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let pos = point(20., 20.);
    for button in [
        PointerButton::Secondary,
        PointerButton::Back,
        PointerButton::Forward,
    ] {
        stage.ui.dispatch(Event::ButtonDown { pos, button });
        stage.settle();
        assert!(is_open(&stage), "{button:?}");
    }
    stage.click_at(pos);
    assert!(!is_open(&stage));
}

#[test]
fn a_question_of_the_host_closes_the_settings() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let facts = Facts::default();
    let clash = Clash {
        name: "a.jpg".into(),
        coming: facts,
        there: facts,
    };
    let clashes = Clashes {
        moves: false,
        from: "Photos".into(),
        to: "Work".into(),
        count: 1,
        files: vec![clash],
    };
    stage.window.ask(&mut stage.ui, clashes);
    stage.settle();
    assert!(!is_open(&stage));
    stage.key("escape");
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
    // The row at the bottom says it, as the panel is not there.
    let why = Some("The disk is full");
    stage
        .window
        .set_settings(&mut stage.ui, Settings::default(), why);
    stage.frame();
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn the_key_opens_nothing_above_a_dialog_a_panel_or_a_menu() {
    let mut stage = Stage::new(Mode::List);
    stage.key("f7");
    assert!(stage.key_with(",", COMMAND));
    assert!(!is_open(&stage));
    assert!(stage.node(Role::Dialog, "New folder").is_some());
    stage.key("escape");
    stage.open_view_panel();
    assert!(stage.key_with(",", COMMAND));
    assert!(!is_open(&stage));
    stage.key("escape");
    stage.open_settings(Some(true));
    assert!(stage.key_with(",", COMMAND));
    assert_eq!(stage.ui.overlays().len(), 1);
    stage.key("escape");
    assert!(!is_open(&stage));
}

#[test]
fn the_key_works_without_the_sidebar_and_the_panel_is_in_the_middle() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Hide sidebar");
    for (width, height) in [(1200., 800.), (640., 420.), (400., 420.)] {
        stage.ui.set_viewport(size(width, height), 2.);
        stage.settle();
        for updates in [Some(true), None] {
            stage.open_settings(updates);
            let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
            let (middle, all) = (panel.bounds.center(), panel.bounds);
            assert!((middle.x - width / 2.).abs() < 1.);
            assert!((middle.y - height / 2.).abs() < 1.);
            assert!(all.y >= 0., "at {width} it is at {all:?}");
            assert_eq!(all.w, (width - 40.).min(440.));
            stage.key("escape");
        }
    }
}

#[test]
fn the_settings_stay_open_while_the_sidebar_goes_and_the_keyboard_is_not_lost() {
    let mut stage = Stage::new(Mode::List);
    let button = stage.button("Settings").id;
    stage.ui.focus(button);
    stage.key("enter");
    assert!(is_open(&stage));
    stage.ui.set_viewport(size(640., 700.), 2.);
    stage.settle();
    assert!(is_open(&stage));
    stage.key("escape");
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
}

#[test]
fn a_change_that_is_not_kept_says_why_also_when_the_panel_is_closed() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let settings = Settings {
        updates: Some(true),
    };
    let why = Some("The disk is full");
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.frame();
    assert!(stage.has_text("The disk is full"));
    stage.key("escape");
    assert!(!stage.has_text("The disk is full"));
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.frame();
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn another_theme_closes_the_settings_and_keeps_their_values() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(false));
    let view = View {
        theme: Theme::Light,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert!(!is_open(&stage));
    stage.key_with(",", COMMAND);
    assert_eq!(switch(&stage).value, AccessValue::Toggled(false));
}
