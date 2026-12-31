//! The top of the window, which is the title bar on macOS.

use organza::{AccessNode, Event, Rect, Role, WindowCommand, point, size};
use oryn_ui::{Mode, Settings, TitleBar};

use crate::stage::{COMMAND, Stage};

/// Where macOS has its buttons.
const BUTTONS: Rect = Rect {
    x: 18.,
    y: 17.,
    w: 60.,
    h: 14.,
};

fn show_buttons(stage: &mut Stage, buttons: Option<Rect>) {
    stage.ui.set_window_buttons(buttons);
    stage.settle();
}

/// What can be pressed in the two rows at the top, from the left. A tab that
/// is scrolled away is not there.
fn controls(stage: &Stage) -> Vec<AccessNode> {
    let mut nodes = stage.ui.access_tree();
    let tabs = stage.node(Role::Group, "Tabs").expect("the tabs");
    let away =
        |n: &AccessNode| n.bounds.right() <= tabs.bounds.x || n.bounds.x >= tabs.bounds.right();
    nodes.retain(|n| n.parent != Some(tabs.id) || !away(n));
    nodes.retain(|n| n.bounds.y < 96. && !matches!(n.role, Role::Group | Role::Text | Role::Image));
    nodes.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
    nodes
}

/// The left edge of what is first in the row of the tabs.
fn first(stage: &Stage) -> f32 {
    let mut nodes = controls(stage);
    nodes.retain(|n| n.bounds.y < 48.);
    nodes[0].bounds.x
}

/// Whether the pointer moves the window from this place.
fn moves(stage: &mut Stage, x: f32, y: f32) -> bool {
    stage.ui.take_window_commands();
    stage.press(point(x, y));
    let pos = point(x + 20., y + 20.);
    stage.ui.dispatch(Event::MouseMove { pos });
    let commands = stage.ui.take_window_commands();
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.settle();
    commands.contains(&WindowCommand::Move)
}

#[test]
fn nothing_is_under_the_buttons_of_macos() {
    let mut stage = Stage::new(Mode::Grid);
    show_buttons(&mut stage, Some(BUTTONS));
    for _ in 0..12 {
        stage.key_with("t", COMMAND);
    }
    let check = |stage: &Stage, when: &str| {
        let tabs = stage.node(Role::Group, "Tabs").expect("the tabs");
        for node in controls(stage) {
            let b = node.bounds;
            // A tab that is half scrolled away is cut off there.
            let left = if node.parent == Some(tabs.id) {
                b.x.max(tabs.bounds.x)
            } else {
                b.x
            };
            let apart = left >= BUTTONS.right() + 8. || b.y >= BUTTONS.bottom() + 8.;
            assert!(apart, "{when}: {:?} is at {b:?}", node.label);
        }
    };
    check(&stage, "with the sidebar");
    stage.click("Hide sidebar");
    check(&stage, "without it");
    stage.click("Show sidebar");
    check(&stage, "with the sidebar again");
    for width in [900., 640., 1200.] {
        stage.ui.set_viewport(size(width, 420.), 2.);
        stage.settle();
        check(&stage, &format!("in a window {width} wide"));
    }
}

#[test]
fn the_place_of_the_buttons_is_used_when_there_are_none() {
    let mut stage = Stage::new(Mode::Grid);
    stage.click("Hide sidebar");
    let without = first(&stage);
    assert!(without <= BUTTONS.x);
    show_buttons(&mut stage, Some(BUTTONS));
    assert!(first(&stage) > BUTTONS.right());
    // As in full screen.
    show_buttons(&mut stage, None);
    assert_eq!(first(&stage), without);
}

#[test]
fn the_controls_are_in_the_window_whatever_its_width() {
    let mut stage = Stage::new(Mode::Grid);
    show_buttons(&mut stage, Some(BUTTONS));
    for control in ["Details", "Hide sidebar"] {
        for width in [1440., 1000., 760., 640.] {
            stage.ui.set_viewport(size(width, 500.), 2.);
            stage.settle();
            for node in controls(&stage) {
                let right = node.bounds.right();
                assert!(
                    right <= width,
                    "{:?} ends at {right} of {width}",
                    node.label
                );
            }
        }
        stage.ui.set_viewport(size(1440., 500.), 2.);
        stage.settle();
        stage.click(control);
    }
}

#[test]
fn the_empty_places_at_the_top_move_the_window_where_the_system_has_no_title_bar() {
    let own = TitleBar::HERE != TitleBar::System;
    let mut stage = Stage::new(Mode::Grid);
    show_buttons(&mut stage, Some(BUTTONS));
    // Over the sidebar, and beside the tabs.
    assert_eq!(moves(&mut stage, 90., 6.), own);
    assert_eq!(moves(&mut stage, 900., 24.), own);
    stage.click("Hide sidebar");
    assert_eq!(moves(&mut stage, 900., 24.), own);
    assert_eq!(moves(&mut stage, 6., 70.), own);
    let button = stage.middle("New tab");
    assert!(!moves(&mut stage, button.x, button.y), "from a button");
    assert!(!moves(&mut stage, 600., 400.), "from the files");
    // There it selects what is typed.
    let nodes = stage.ui.access_tree();
    let search = nodes.iter().find(|n| n.label == "Search");
    let search = search.expect("the search").bounds.center();
    assert!(!moves(&mut stage, search.x, search.y), "from the search");
}

#[test]
fn the_search_goes_on_when_the_sidebar_goes_and_comes_back() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("f", COMMAND);
    stage.type_text("a");
    let found = stage.tiles();
    assert!(found.len() < 5);
    for width in [600., 1200.] {
        stage.ui.set_viewport(size(width, 700.), 2.);
        stage.settle();
        assert_eq!(stage.tiles(), found, "in a window {width} wide");
    }
    stage.type_text(".jpg");
    assert_eq!(stage.tiles(), ["a.jpg"], "what is typed still goes there");
}

#[test]
fn both_looks_have_the_same_controls() {
    let mut stage = Stage::new(Mode::Grid);
    stage.double_click("Work");
    let names = |stage: &Stage| {
        let mut names: Vec<_> = controls(stage).into_iter().map(|n| n.label).collect();
        names.retain(|n| !["Hide sidebar", "Show sidebar", "Home"].contains(&n.as_str()));
        names.sort();
        names
    };
    let beside = names(&stage);
    stage.click("Hide sidebar");
    assert_eq!(names(&stage), beside);
    stage.click("Back");
    assert_eq!(stage.selected(), ["Work"]);
    assert!(stage.button("Forward").can_press);
}

#[test]
fn the_buttons_with_an_icon_alone_keep_their_size() {
    for sidebar in [true, false] {
        let mut stage = Stage::new(Mode::List);
        for path in ["/home/Photos", "/home/Work"] {
            stage.key_with("t", COMMAND);
            stage.window.visit(path);
            stage.settle();
        }
        if !sidebar {
            stage.click("Hide sidebar");
        }
        for shortcuts in [false, true] {
            let settings = Settings {
                shortcuts,
                ..Settings::default()
            };
            stage.window.set_settings(&mut stage.ui, settings, None);
            stage.settle();
            let is = |label: &str| {
                let bounds = stage.button(label).bounds;
                (bounds.w, bounds.h)
            };
            for tab in ["Close home", "Close Photos", "Close Work"] {
                assert_eq!(is(tab), (22., 22.), "{tab}, sidebar {sidebar}");
            }
            let side = if sidebar {
                "Hide sidebar"
            } else {
                "Show sidebar"
            };
            for label in ["New tab", "Details", side] {
                assert_eq!(is(label), (32., 30.), "{label}");
            }
            for label in ["Back", "Forward"] {
                let back = stage.node(Role::Button, label).expect(label).bounds;
                assert_eq!(back.w == 32., !shortcuts, "{label}: {back:?}");
            }
        }
    }
}
