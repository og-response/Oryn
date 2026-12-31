use organza::{Event, Rect, Role, WindowCommand, point, size};
use oryn_ui::{Mode, Theme, TitleBar, View};

use crate::stage::{COMMAND, Stage};

const WINDOW: &str = "Window";

fn page() -> Stage {
    Stage::with_title_bar(TitleBar::Page, Mode::Grid)
}

fn click_last(stage: &mut Stage, label: &str) -> Vec<WindowCommand> {
    let nodes = stage.ui.access_tree();
    let button = nodes.iter().rfind(|n| n.label == label).expect(label);
    let at = button.bounds.center();
    stage.ui.take_window_commands();
    stage.click_at(at);
    stage.ui.take_window_commands()
}

fn moves(stage: &mut Stage, x: f32, y: f32) -> bool {
    stage.ui.take_window_commands();
    stage.press(point(x, y));
    let pos = point(x + 20., y);
    stage.ui.dispatch(Event::MouseMove { pos });
    let commands = stage.ui.take_window_commands();
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.settle();
    commands.contains(&WindowCommand::Move)
}

fn check_buttons(stage: &mut Stage) {
    for (label, command) in [
        ("Minimize", WindowCommand::Minimize),
        ("Maximize", WindowCommand::ToggleMaximize),
        ("Close window", WindowCommand::Close),
    ] {
        assert_eq!(click_last(stage, label), [command], "{label}");
    }
}

#[test]
fn the_buttons_of_the_window_are_in_its_corner_and_work() {
    let mut stage = page();
    for side in ["Hide sidebar", "Show sidebar"] {
        for width in [1440., 640.] {
            stage.ui.set_viewport(size(width, 500.), 2.);
            stage.settle();
            let place = stage.node(Role::Group, WINDOW).expect("the buttons");
            assert_eq!(place.bounds, Rect::new(width - 138., 0., 138., 48.));
            check_buttons(&mut stage);
        }
        stage.ui.set_viewport(size(1440., 500.), 2.);
        stage.settle();
        stage.click(side);
    }
}

#[test]
fn only_a_page_without_a_title_bar_of_the_system_has_the_buttons() {
    for bar in [TitleBar::System, TitleBar::Mac] {
        let mut stage = Stage::with_title_bar(bar, Mode::Grid);
        assert!(stage.node(Role::Group, WINDOW).is_none(), "{bar:?}");
        assert_eq!(moves(&mut stage, 1100., 24.), bar == TitleBar::Mac);
        stage.key_with(",", COMMAND);
        assert!(stage.node(Role::Group, WINDOW).is_none(), "{bar:?}");
    }
}

#[test]
fn the_empty_places_at_the_top_move_the_window_however_many_tabs_there_are() {
    let mut stage = page();
    assert!(moves(&mut stage, 90., 12.), "over the sidebar");
    assert!(moves(&mut stage, 900., 24.), "beside the tabs");
    for _ in 0..20 {
        stage.key_with("t", COMMAND);
    }
    let buttons = stage.node(Role::Group, WINDOW).expect("the buttons");
    assert!(moves(&mut stage, buttons.bounds.x - 25., 24.));
    let button = stage.middle("Minimize");
    assert!(!moves(&mut stage, button.x, button.y));
}

#[test]
fn the_system_finds_the_button_that_maximizes_and_the_button_says_what_it_does() {
    let mut stage = page();
    let at = stage.middle("Maximize");
    assert!(stage.ui.is_maximize_button_at(at));
    assert!(!stage.ui.is_maximize_button_at(stage.middle("Minimize")));
    stage.ui.set_window_maximized(true);
    stage.settle();
    assert_eq!(stage.middle("Restore"), at);
    stage.window.set_view(
        &mut stage.ui,
        View {
            theme: Theme::Light,
            ..View::default()
        },
    );
    stage.settle();
    assert_eq!(stage.middle("Restore"), at, "in another theme");
    stage.ui.set_window_maximized(false);
    stage.settle();
    assert_eq!(stage.middle("Maximize"), at);
}

#[test]
fn the_title_bar_stays_in_use_above_a_dialog() {
    let mut stage = page();
    stage.key_with(",", COMMAND);
    let open = |stage: &Stage| stage.node(Role::Dialog, "Settings");
    for (width, height) in [(1200., 800.), (640., 420.)] {
        stage.ui.set_viewport(size(width, height), 2.);
        stage.settle();
        let panel = open(&stage).expect("the settings").bounds;
        assert!(panel.y >= 48. && panel.bottom() <= height, "{panel:?}");
        check_buttons(&mut stage);
        assert!(moves(&mut stage, 300., 20.));
        assert!(open(&stage).is_some(), "it closes nothing");
    }
    stage.ui.set_window_maximized(true);
    stage.settle();
    assert_eq!(
        click_last(&mut stage, "Restore"),
        [WindowCommand::ToggleMaximize]
    );
    stage.click_at(point(10., 200.));
    assert!(open(&stage).is_none(), "a press beside it closes it");
    assert!(stage.node(Role::Button, "Restore").is_some());
}
