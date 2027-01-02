use organza::{AccessNode, Event, Rect, Role, WindowCommand, point, size};
use oryn_ui::{Layout, Mode, Settings, Theme, TitleBar};

use crate::stage::{COMMAND, Stage};

const BUTTONS: Rect = Rect {
    x: 18.,
    y: 16.,
    w: 60.,
    h: 14.,
};

fn show_buttons(stage: &mut Stage, buttons: Option<Rect>) {
    stage.ui.set_window_buttons(buttons);
    stage.settle();
}

fn controls(stage: &Stage) -> Vec<AccessNode> {
    let mut nodes = stage.ui.access_tree();
    let tabs = stage.node(Role::Group, "Tabs").expect("the tabs");
    let away =
        |n: &AccessNode| n.bounds.right() <= tabs.bounds.x || n.bounds.x >= tabs.bounds.right();
    nodes.retain(|n| n.parent != Some(tabs.id) || !away(n));
    nodes.retain(|n| n.bounds.y < 88. && !matches!(n.role, Role::Group | Role::Text | Role::Image));
    nodes.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
    nodes
}

fn first(stage: &Stage) -> f32 {
    let mut nodes = controls(stage);
    nodes.retain(|n| n.bounds.y < 46.);
    nodes[0].bounds.x
}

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

fn in_theme(theme: Theme) -> Stage {
    let mut stage = Stage::new(Mode::Grid);
    let settings = Settings {
        theme: Some(theme),
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.settle();
    stage
}

#[test]
fn the_tabs_beside_the_sidebar_leave_no_room_for_the_buttons_of_macos() {
    for theme in [Theme::Light, Theme::Rolyn] {
        let mut stage = in_theme(theme);
        let tabs = |stage: &Stage| stage.node(Role::Group, "Tabs").expect("the tabs").bounds.x;
        let without = tabs(&stage);
        show_buttons(&mut stage, Some(BUTTONS));
        assert_eq!(tabs(&stage), without, "{theme:?}");
    }
}

#[test]
fn nothing_is_under_the_buttons_of_macos() {
    nothing_is_under_the_buttons(Stage::new(Mode::Grid));
    nothing_is_under_the_buttons(in_theme(Theme::Rolyn));
}

fn nothing_is_under_the_buttons(mut stage: Stage) {
    show_buttons(&mut stage, Some(BUTTONS));
    for _ in 0..12 {
        stage.key_with("t", COMMAND);
    }
    let check = |stage: &Stage, when: &str| {
        let tabs = stage.node(Role::Group, "Tabs").expect("the tabs");
        for node in controls(stage) {
            let b = node.bounds;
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
    for bar in [TitleBar::System, TitleBar::Mac, TitleBar::Page] {
        let own = bar != TitleBar::System;
        let mut stage = Stage::with_title_bar(bar, Mode::Grid);
        show_buttons(&mut stage, Some(BUTTONS));
        assert_eq!(moves(&mut stage, 90., 6.), own);
        assert_eq!(moves(&mut stage, 900., 24.), own);
        stage.click("Hide sidebar");
        assert_eq!(moves(&mut stage, 900., 24.), own);
        assert_eq!(moves(&mut stage, 6., 70.), own);
        let button = stage.middle("New tab");
        assert!(!moves(&mut stage, button.x, button.y), "from a button");
        assert!(!moves(&mut stage, 600., 400.), "from the files");
        let nodes = stage.ui.access_tree();
        let search = nodes.iter().find(|n| n.label == "Search");
        let search = search.expect("the search").bounds.center();
        assert!(!moves(&mut stage, search.x, search.y), "from the search");
    }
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
            for label in ["New tab", side] {
                assert_eq!(is(label), (32., 30.), "{label}");
            }
            let details = if sidebar { (34., 34.) } else { (32., 30.) };
            assert_eq!(is("Details"), details);
            for label in ["Back", "Forward"] {
                let back = stage.node(Role::Button, label).expect(label).bounds;
                assert_eq!(back.w == 32., !shortcuts, "{label}: {back:?}");
            }
        }
    }
}

#[test]
fn the_rows_are_as_far_from_each_other_as_the_buttons_in_them() {
    for (layout, edges) in [(Layout::Islands, [8., 8.]), (Layout::Whole, [12., 14.])] {
        let mut stage = Stage::new(Mode::Grid);
        let settings = Settings {
            layout,
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        stage.settle();
        let new = stage.button("New folder").bounds;
        let view = stage
            .node(Role::PopUpButton, "View: Grid")
            .expect("the view")
            .bounds;
        let details = stage.button("Details").bounds;
        let tab = stage.button("home").bounds;
        assert_eq!(view.x - new.right(), 8., "{layout:?}");
        assert_eq!(tab.y, 8., "{layout:?}");
        assert_eq!(new.y - tab.bottom(), 8., "{layout:?}");
        assert_eq!(1200. - details.right(), edges[0], "{layout:?}");
        for button in [view, details] {
            assert_eq!((button.y, button.h), (new.y, new.h), "{layout:?}");
        }

        stage.click("Hide sidebar");
        let around = |stage: &Stage, label: &str| {
            let button = stage.button(label);
            let nodes = stage.ui.access_tree();
            let capsule = nodes.iter().find(|n| Some(n.id) == button.parent);
            (button.bounds, capsule.map(|n| n.bounds))
        };
        let (show, _) = around(&stage, "Show sidebar");
        let (_, tools) = around(&stage, "New folder");
        let tools = tools.expect("the capsule of the buttons");
        let capsule = show.bottom() + 3.;
        assert_eq!(tools.y - capsule, 8., "{layout:?}");
        assert_eq!(1200. - tools.right(), edges[1], "{layout:?}");
    }
}

fn tab_box(stage: &Stage, label: &str) -> Rect {
    let pick = stage.button(label);
    let nodes = stage.ui.access_tree();
    let tabs = stage.node(Role::Group, "Tabs").expect("the tabs").bounds;
    let close = nodes.iter().find(|n| n.label == format!("Close {label}"));
    let right = close.map_or(pick.bounds.right() + 12., |n| n.bounds.right() + 4.);
    let left = pick.bounds.x - 12.;
    Rect::new(left, tabs.y, right - left, tabs.h)
}

#[test]
fn a_tab_is_as_wide_as_its_name_within_limits() {
    const LONG: &str = "/home/Papers for the move and the repairs";
    let long = LONG.trim_start_matches("/home/");
    for theme in [Theme::Light, Theme::Rolyn] {
        let mut stage = in_theme(theme);
        for path in ["/home/og", "/home/Photographs", LONG] {
            stage.disk.push((path, Vec::new()));
        }
        stage.window.visit("/home/og");
        stage.settle();
        assert_eq!(tab_box(&stage, "og").w, 64., "{theme:?}");
        for path in ["/home/Photographs", LONG] {
            stage.key_with("t", COMMAND);
            stage.window.visit(path);
            stage.settle();
        }
        let widths = |stage: &Stage| ["og", "Photographs", long].map(|t| tab_box(stage, t).w);
        let [short, middle, widest] = widths(&stage);
        assert_eq!((short, widest), (84., 150.), "{theme:?}");
        assert!(short < middle && middle < widest, "{theme:?}: {middle}");
        for tab in ["og", "Photographs", long] {
            stage.click(tab);
            assert_eq!(widths(&stage), [short, middle, widest], "{theme:?}: {tab}");
        }
        let nodes = stage.ui.access_tree();
        let tab = stage.button("og").id;
        let texts = nodes.iter().filter(|n| n.parent == Some(tab)).count();
        assert!(texts <= 1, "{theme:?}: the name is read {texts} times");
    }
}

#[test]
fn many_tabs_shrink_and_then_scroll() {
    let mut stage = in_theme(Theme::Rolyn);
    for _ in 0..30 {
        stage.key_with("t", COMMAND);
    }
    let tabs = stage.node(Role::Group, "Tabs").expect("the tabs").bounds;
    assert!(stage.button("New tab").bounds.right() <= 1200.);
    let mut nodes = stage.ui.access_tree();
    nodes.retain(|n| n.label.starts_with("Close ") && n.bounds.y < 46.);
    nodes.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
    assert_eq!(nodes.len(), 31);
    assert!(
        nodes[0].bounds.x < tabs.x,
        "the first ones are scrolled away"
    );
    let last = nodes.last().expect("the last tab").bounds;
    assert!(last.right() <= tabs.right() + 1., "the last one is in view");
}
