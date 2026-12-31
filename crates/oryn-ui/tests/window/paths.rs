//! The path bar that each of two panes has, when the user wants them.

use std::path::PathBuf;

use organza::{
    AccessNode, AccessValue, Color, Event, KeyModifiers, NodeId, Point, PointerButton, Role,
    WindowCommand, point, size,
};
use oryn_ui::{Hit, Mode, Place, Setting, Settings, Theme, ToolbarPlace, View, Work};

use crate::drag::{drag, framed, put};
use crate::path::{NONE, enter, refuse, say};
use crate::search::{begin, bring, end, hit, tabs};
use crate::stage::{COMMAND, SHIFT, Stage};

const SIDES: [&str; 2] = ["left", "right"];

fn set(stage: &mut Stage, pane_paths: bool) {
    let settings = Settings {
        pane_paths,
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.settle();
}

/// "/home/Work" on the left and "/home/Photos" on the right, which is active,
/// each with its path.
fn two() -> Stage {
    let mut stage = Stage::at(Mode::List, "/home/Work");
    set(&mut stage, true);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    stage.window.visit("/home/Photos");
    stage.settle();
    assert_eq!(active(&stage), "right");
    stage
}

fn active(stage: &Stage) -> &'static str {
    let is = |side: &&str| stage.side(side).id == stage.files().id;
    SIDES.into_iter().find(is).expect("two panes")
}

/// The path on this side, and what can be pressed in it.
fn bar(stage: &Stage, side: &str) -> (AccessNode, Vec<AccessNode>) {
    let bar = stage.node(Role::Group, &format!("Path on the {side}"));
    let bar = bar.expect("the path");
    let mut inside = stage.ui.access_tree();
    inside.retain(|n| n.parent == Some(bar.id) && n.role == Role::Button);
    (bar, inside)
}

fn crumbs(stage: &Stage, side: &str) -> Vec<String> {
    let labels = bar(stage, side).1.into_iter().map(|n| n.label);
    labels.filter(|l| !l.starts_with("Type a path")).collect()
}

fn crumb(stage: &Stage, side: &str, label: &str) -> AccessNode {
    let mut inside = bar(stage, side).1.into_iter();
    inside.find(|n| n.label == label).expect("the folder")
}

fn empty(stage: &Stage, side: &str) -> AccessNode {
    crumb(stage, side, &format!("Type a path on the {side}"))
}

/// The side of the field, and the path in it.
fn field(stage: &Stage) -> Option<(&'static str, String)> {
    SIDES.into_iter().find_map(|side| {
        let field = stage.node(Role::TextField, &format!("Path on the {side}"))?;
        assert_eq!(field.parent, Some(bar(stage, side).0.id));
        match field.value {
            AccessValue::Text(path) => Some((side, path)),
            value => panic!("no text: {value:?}"),
        }
    })
}

/// The colour that the text of the field has instead of its usual one.
fn color(stage: &Stage) -> Option<Color> {
    let field = stage.ui.focused_input().expect("the field");
    stage.ui.paint(field).and_then(|paint| paint.text_color)
}

fn files_have_keys(stage: &Stage) -> bool {
    stage.ui.focused() == Some(stage.files().id)
}

fn resize(stage: &mut Stage, width: f32) {
    stage.ui.set_viewport(size(width, 700.), 2.);
    stage.settle();
}

/// Clicks as slowly as people do, with a frame before the button is let go.
fn click_slowly(stage: &mut Stage, pos: Point) {
    stage.press(pos);
    stage.settle();
    stage.ui.dispatch(Event::MouseUp { pos });
    stage.settle();
}

/// What a screen reader and the mouse find, without the nodes themselves.
fn all(stage: &Stage) -> Vec<String> {
    let tree = stage.ui.access_tree().into_iter();
    tree.map(|n| format!("{:?} {} {:?} {:?}", n.role, n.label, n.bounds, n.value))
        .collect()
}

#[test]
fn the_switch_gives_each_pane_its_path_at_once_and_takes_it_away() {
    let mut stage = two();
    set(&mut stage, false);
    let before = all(&stage);
    stage.show_settings(Settings::default());
    stage.show_section("Sidebar and toolbar");
    for on in [true, false] {
        let switch = stage.node(Role::Switch, "Path bar in each pane");
        let switch = switch.expect("the switch");
        assert_eq!(switch.value, AccessValue::Toggled(!on));
        stage.click_at(switch.bounds.center());
        let work = stage.window.next_work();
        assert_eq!(work, Some(Work::Set(Setting::PanePaths(on))));
        stage.key("escape");
        assert_eq!(stage.node(Role::Group, "Path").is_none(), on);
        if on {
            assert_eq!(crumbs(&stage, "left"), ["Disk", "home", "Work"]);
            assert_eq!(crumbs(&stage, "right"), ["Disk", "home", "Photos"]);
            for side in SIDES {
                let (path, files) = (bar(&stage, side).0.bounds, stage.side(side).bounds);
                assert!(path.bottom() < files.y && path.x > files.x);
                assert!(path.right() < files.right());
            }
            stage.key_with(",", COMMAND);
            assert_eq!(stage.window.next_work(), Some(Work::FindComparers));
        } else {
            assert_eq!(all(&stage), before);
        }
    }
}

#[test]
fn the_list_of_a_tag_has_its_name_in_the_path_of_its_pane() {
    let mut stage = two();
    stage.window.visit("tag:Red");
    stage.frame();
    stage.list_tag(&[("/x", &["a.txt"]), ("/y", &["b.txt"])]);
    assert_eq!(crumbs(&stage, "right"), ["Red"]);
    assert_eq!(crumbs(&stage, "left"), ["Disk", "home", "Work"]);
    assert!(stage.has_text("Where"));

    stage.key_with("l", COMMAND);
    assert_eq!(field(&stage), Some(("right", String::new())), "no folder");
    stage.key("escape");
    assert_eq!(crumbs(&stage, "right"), ["Red"]);
}

#[test]
fn one_pane_looks_as_without_the_option_also_in_a_narrow_window() {
    for width in [1200., 800.] {
        let mut stage = Stage::new(Mode::List);
        resize(&mut stage, width);
        if width < 880. {
            // The second pane waits for room.
            resize(&mut stage, 1200.);
            stage.key_with("\\", COMMAND);
            resize(&mut stage, width);
        }
        let off = all(&stage);
        set(&mut stage, true);
        assert_eq!(all(&stage), off, "in a window {width} wide");
        assert!(stage.node(Role::Group, "Path").is_some());
    }
}

#[test]
fn a_click_on_a_folder_opens_it_in_its_pane_which_gets_active() {
    let mut stage = two();
    for (side, other) in [("left", "right"), ("right", "left")] {
        assert_eq!(active(&stage), other);
        let there = crumbs(&stage, other);
        let at = crumb(&stage, side, "home").bounds.center();
        click_slowly(&mut stage, at);
        assert_eq!(active(&stage), side);
        assert_eq!(stage.window.path(), Some("/home"));
        assert_eq!(crumbs(&stage, side), ["Disk", "home"]);
        assert_eq!(crumbs(&stage, other), there);
        assert!(files_have_keys(&stage));
    }
    // A screen reader presses it without the mouse.
    let mut stage = two();
    stage.ui.access_press(crumb(&stage, "left", "home").id);
    stage.settle();
    assert_eq!(active(&stage), "left");
    assert_eq!(crumbs(&stage, "left"), ["Disk", "home"]);
    assert_eq!(crumbs(&stage, "right"), ["Disk", "home", "Photos"]);
}

#[test]
fn a_path_stays_as_it_is_while_the_panes_are_used() {
    let mut stage = two();
    let nodes = |stage: &Stage| -> Vec<NodeId> {
        let bars = SIDES.map(|side| bar(stage, side).1);
        bars.into_iter().flatten().map(|n| n.id).collect()
    };
    let before = nodes(&stage);
    stage.key("tab");
    stage.key("tab");
    stage.click("one.jpg");
    stage.key_with("f", COMMAND);
    stage.type_text("two");
    stage.change("/home/Work", |names| names.push("new.txt".into()));
    assert_eq!(nodes(&stage), before, "nothing was built again");
}

#[test]
fn a_folder_that_comes_to_the_resting_pane_shows_in_its_path() {
    let mut stage = two();
    stage.window.visit("/home");
    // The other pane gets active before the folder is listed.
    stage.key_with("tab", Default::default());
    assert_eq!(active(&stage), "left");
    assert_eq!(crumbs(&stage, "right"), ["Disk", "home"]);
    assert_eq!(crumbs(&stage, "left"), ["Disk", "home", "Work"]);
}

#[test]
fn a_path_is_typed_in_the_bar_of_the_active_pane() {
    let mut stage = two();
    for (side, path) in [("right", "/home/Photos"), ("left", "/home/Work")] {
        stage.key_with("l", COMMAND);
        assert_eq!(field(&stage), Some((side, path.into())));
        let usual = color(&stage);
        let ticket = enter(&mut stage, "/home/Wrok");
        refuse(&mut stage, ticket, NONE);
        assert!(stage.has_text(NONE));
        assert_ne!(color(&stage), usual);
        let ticket = enter(&mut stage, "/home");
        say(&mut stage, ticket, "/home", None);
        stage.settle();
        assert_eq!(field(&stage), None);
        assert_eq!(crumbs(&stage, side), ["Disk", "home"]);
        assert!(files_have_keys(&stage));
        stage.key("tab");
    }
}

#[test]
fn a_click_in_the_empty_part_of_the_other_path_opens_the_field_there() {
    let mut stage = two();
    for (side, path) in [("left", "/home/Work"), ("right", "/home/Photos")] {
        let at = empty(&stage, side).bounds.center();
        click_slowly(&mut stage, at);
        assert_eq!(active(&stage), side);
        // The field that was open on the other side is gone.
        assert_eq!(field(&stage), Some((side, path.into())));
        assert_eq!(stage.ui.focused_input(), stage.ui.focused());
    }
    stage.key("escape");
    assert_eq!(field(&stage), None);
    assert!(files_have_keys(&stage));
    // A screen reader presses it without the mouse.
    stage.ui.access_press(empty(&stage, "left").id);
    stage.settle();
    assert_eq!(field(&stage), Some(("left", "/home/Work".into())));
    stage.key("escape");
    assert_eq!(active(&stage), "left");
    assert!(files_have_keys(&stage));
}

#[test]
fn escape_goes_back_to_the_button_in_the_path_that_a_key_pressed() {
    let mut stage = two();
    stage.ui.focus_visible(empty(&stage, "right").id);
    stage.key("space");
    assert!(field(&stage).is_some());
    stage.key("escape");
    assert!(empty(&stage, "right").focused);
}

#[test]
fn a_press_in_the_other_pane_ends_the_field_and_its_answer() {
    let mut stage = two();
    stage.key_with("l", COMMAND);
    let ticket = enter(&mut stage, "/home");
    let files = stage.side("left").bounds;
    stage.click_at(point(files.x + 40., files.bottom() - 20.));
    assert_eq!((active(&stage), field(&stage)), ("left", None));
    say(&mut stage, ticket, "/home", None);
    stage.settle();
    assert_eq!(crumbs(&stage, "right"), ["Disk", "home", "Photos"]);
    assert_eq!(crumbs(&stage, "left"), ["Disk", "home", "Work"]);
}

#[test]
fn a_tab_brings_the_path_of_its_folder_back() {
    let mut stage = two();
    stage.key_with("t", COMMAND);
    stage.window.visit("/home");
    stage.settle();
    assert_eq!(crumbs(&stage, "right"), ["Disk", "home"]);
    stage.key_with("l", COMMAND);
    stage.type_text("/nowhere");
    stage.key_with("w", COMMAND);
    assert_eq!(field(&stage), None);
    assert_eq!(crumbs(&stage, "right"), ["Disk", "home", "Photos"]);
    assert!(files_have_keys(&stage));
}

#[test]
fn the_field_goes_on_where_the_path_goes() {
    let top = |stage: &Stage| stage.node(Role::TextField, "Path").map(|n| n.value);
    let text = |path: &str| Some(AccessValue::Text(path.into()));
    type Act = fn(&mut Stage);
    let acts: [(&str, Act, Act); 3] = [
        ("a narrow window", |s| resize(s, 800.), |s| resize(s, 1200.)),
        ("the setting", |s| set(s, false), |s| set(s, true)),
        (
            "one pane",
            |s| _ = s.key_with("\\", COMMAND),
            |s| _ = s.key_with("\\", COMMAND),
        ),
    ];
    for (name, away, back) in acts {
        for side in SIDES {
            let mut stage = two();
            if side == "left" {
                stage.key("tab");
            }
            stage.key_with("l", COMMAND);
            let ticket = enter(&mut stage, "/home/Wrok");
            refuse(&mut stage, ticket, NONE);
            let selected = |stage: &Stage| {
                let field = stage.ui.focused_input().expect(name);
                stage.ui.input_selection(field)
            };
            let input = stage.ui.focused_input().expect("the field");
            stage.ui.set_input_selection(input, 6..10);
            away(&mut stage);
            assert_eq!(top(&stage), text("/home/Wrok"), "{name}");
            assert_eq!(selected(&stage), Some(6..10), "{name}");
            assert!(stage.has_text(NONE) && color(&stage).is_some(), "{name}");
            back(&mut stage);
            assert_eq!(top(&stage), None, "{name}");
            assert_eq!(field(&stage), Some((side, "/home/Wrok".into())), "{name}");
            assert_eq!(selected(&stage), Some(6..10), "{name}");
            stage.type_text("Work");
            assert_eq!(field(&stage), Some((side, "/home/Work".into())));
            stage.key("escape");
            assert_eq!(crumbs(&stage, side).len(), 3, "{name}");
            assert!(files_have_keys(&stage), "{name}");
        }
    }
}

#[test]
fn the_field_in_a_pane_stays_when_the_top_gets_another_look() {
    let mut stage = two();
    resize(&mut stage, 1120.);
    assert!(stage.node(Role::Group, "Places").is_some());
    stage.key_with("l", COMMAND);
    let input = stage.ui.focused_input();
    let round = |stage: &Stage| {
        let input = stage.ui.focused_input();
        let search = stage.node(Role::TextField, "Search").map(|n| n.id);
        [input, search].map(|field| stage.ui.paint(field.expect("a field")).map(|p| p.radius))
    };
    let [beside, search] = round(&stage);
    assert_eq!(beside, search);
    resize(&mut stage, 1000.);
    let [without, search] = round(&stage);
    assert_eq!(without, search);
    assert_ne!(without, beside);
    assert!(stage.node(Role::Group, "Places").is_none());
    assert_eq!(stage.ui.focused_input(), input);
    assert!(field(&stage).is_some());
    // One that opens later has the look too.
    stage.key("escape");
    stage.key_with("l", COMMAND);
    assert_ne!(stage.ui.focused_input(), input);
    assert_eq!(round(&stage), [without, search]);
}

#[test]
fn files_go_to_the_folders_of_both_paths() {
    let mut stage = two();
    for side in ["right", "left"] {
        let home = crumb(&stage, side, "home").bounds;
        let from = stage.middle("one.jpg");
        drag(&mut stage, from, home.center());
        assert_eq!(framed(&stage), Some(home), "{side}");
        stage.ui.dispatch(Event::MouseUp { pos: home.center() });
        stage.settle();
        let right = put(&["/home/Photos/one.jpg"], Place::At("/home".into()), false);
        assert_eq!(stage.window.next_work(), right, "{side}");
        assert_eq!(active(&stage), "right", "a drag does not switch");
    }
}

#[test]
fn a_path_takes_no_files_beside_its_folders() {
    let mut stage = two();
    let deep = "/home/Work/a/b/c";
    stage.disk.push((deep, Vec::new()));
    stage.key("tab");
    stage.window.visit(deep);
    stage.settle();
    stage.key("tab");
    let files = [PathBuf::from("/other/x.txt")];
    for typing in [false, true] {
        for side in SIDES {
            let path = bar(&stage, side).0.bounds;
            let mut places = vec![
                // The edge above the path, and the start of the box.
                point(path.center().x, path.y - 6.),
                point(path.x - 2., path.center().y),
            ];
            if typing {
                if side == "left" {
                    stage.key("tab");
                }
                stage.key_with("l", COMMAND);
                places.push(middle_of_field(&stage));
            } else {
                places.push(empty(&stage, side).bounds.center());
                let first = &bar(&stage, side).1[0];
                let (gap, home) = (first.bounds.right() + 4., first.bounds.center());
                places.push(point(gap, home.y));
                if side == "left" {
                    assert_ne!(first.label, "Disk", "there is a mark before it");
                    places.push(point(path.x + 14., home.y));
                }
            }
            for at in places {
                let what = format!("{side}, typing {typing}: {at:?}");
                assert!(!stage.ui.files_over(at, &files), "{what}");
                stage.settle();
                assert_eq!(framed(&stage), None, "{what}");
                assert!(!stage.ui.files_drop(at, files.to_vec()), "{what}");
                stage.settle();
                if typing {
                    continue;
                }
                let from = stage.middle("one.jpg");
                drag(&mut stage, from, at);
                assert_eq!(framed(&stage), None, "{what}");
                stage.ui.dispatch(Event::MouseUp { pos: at });
                stage.settle();
                assert_eq!(stage.window.next_work(), None, "{what}");
            }
            if typing {
                stage.key("escape");
                assert_eq!(stage.window.next_work(), None);
                if side == "left" {
                    stage.key("tab");
                }
            }
        }
    }
    // Its folders take those of another application too.
    let home = crumb(&stage, "right", "home").bounds.center();
    assert!(stage.ui.files_over(home, &files));
    assert!(stage.ui.files_drop(home, files.to_vec()));
    stage.settle();
    let right = put(&["/other/x.txt"], Place::At("/home".into()), false);
    assert_eq!(stage.window.next_work(), right);
}

#[test]
fn a_path_in_a_pane_does_not_move_the_window() {
    let mut stage = two();
    for side in SIDES {
        let from = empty(&stage, side).bounds.center();
        stage.ui.take_window_commands();
        stage.press(from);
        let pos = point(from.x + 20., from.y + 20.);
        stage.ui.dispatch(Event::MouseMove { pos });
        let commands = stage.ui.take_window_commands();
        assert!(!commands.contains(&WindowCommand::Move), "{side}");
        stage.ui.dispatch(Event::MouseUp { pos });
        stage.settle();
    }
}

#[test]
fn the_first_folders_give_way_in_a_narrow_pane() {
    let mut stage = two();
    let name = "a folder with a name that is long";
    let long: &'static str = Box::leak(format!("/{name}/{name}/{name}/the last one of all").into());
    let short = "/a/b/c/d/e";
    stage.disk.push((long, Vec::new()));
    stage.disk.push((short, Vec::new()));
    let (mut most, mut widths) = (Vec::new(), Vec::new());
    for path in [long, short] {
        stage.window.visit(path);
        stage.settle();
        for width in [880., 1200., 3000.] {
            resize(&mut stage, width);
            let (bar, inside) = bar(&stage, "right");
            for node in &inside {
                let b = node.bounds;
                assert!(b.x >= bar.bounds.x && b.right() <= bar.bounds.right() + 0.5);
            }
            let labels = crumbs(&stage, "right");
            let last = path.rsplit('/').next().expect("a name");
            assert_eq!(labels.last().map(|l| &l[..]), Some(last));
            assert!(empty(&stage, "right").bounds.w >= 24.);
            widths.push(crumb(&stage, "right", last).bounds.w);
            most.push(labels.len());
        }
    }
    assert_eq!(most, [2, 2, 4, 4, 4, 4]);
    assert_eq!(widths[0], widths[2], "the name of the open one stays whole");
    // The details take room from both panes.
    let path = "/ten letter/ten letter/ten letter/ten letter";
    stage.disk.push((path, Vec::new()));
    stage.window.visit(path);
    resize(&mut stage, 2. * 440. + 224. + 268.);
    assert_eq!(crumbs(&stage, "right").len(), 3);
    stage.click("Details");
    assert_eq!(crumbs(&stage, "right").len(), 4);
}

#[test]
fn tab_goes_through_the_path_of_the_active_pane_and_passes_the_other_one() {
    let mut stage = two();
    for (side, other) in [("right", "left"), ("left", "right")] {
        assert_eq!(active(&stage), side);
        let mine: Vec<NodeId> = bar(&stage, side).1.iter().map(|n| n.id).collect();
        let others: Vec<NodeId> = bar(&stage, other).1.iter().map(|n| n.id).collect();
        // From the files back to the search, and on again.
        let mut back = Vec::new();
        let search = stage.node(Role::TextField, "Search").expect("it").id;
        while stage.ui.focused() != Some(search) {
            stage.key_with("tab", SHIFT);
            back.push(stage.ui.focused().expect("a control"));
            assert!(back.len() < 30, "it comes to the search");
        }
        let mut on = Vec::new();
        while !files_have_keys(&stage) {
            stage.key("tab");
            on.push(stage.ui.focused().expect("a control"));
            assert!(on.len() < 30, "it comes to the files");
        }
        for mut way in [back, on.clone()] {
            assert!(!way.iter().any(|node| others.contains(node)), "{side}");
            way.retain(|node| mine.contains(node));
            assert_eq!(way.len(), mine.len(), "{side}");
        }
        let first = on.iter().position(|node| *node == mine[0]);
        let first = first.expect("the path");
        assert_eq!(on[first..first + mine.len()], mine, "in their order");
        assert_eq!(active(&stage), side);
        stage.key("tab");
    }
}

#[test]
fn a_screen_reader_that_goes_to_the_other_path_makes_its_pane_active() {
    let mut stage = two();
    let home = crumb(&stage, "left", "home").id;
    stage.ui.focus(home);
    stage.settle();
    assert_eq!(active(&stage), "left");
    assert_eq!(stage.ui.focused(), Some(home), "it stays there");
    stage.key("space");
    assert_eq!(crumbs(&stage, "left"), ["Disk", "home"]);
    let group = |n: &AccessNode| {
        stage
            .ui
            .access_tree()
            .into_iter()
            .find(|p| Some(p.id) == n.parent)
    };
    let pane = group(&bar(&stage, "left").0).expect("the pane");
    assert_eq!(pane.label, "The left pane, active");
}

#[test]
fn the_search_fills_the_row_at_the_top_and_is_for_the_active_pane() {
    for toolbar in [
        ToolbarPlace::Top,
        ToolbarPlace::Bottom,
        ToolbarPlace::Left,
        ToolbarPlace::Right,
    ] {
        for sidebar in [true, false] {
            let mut stage = two();
            if !sidebar {
                stage.click("Hide sidebar");
            }
            let settings = Settings {
                toolbar,
                pane_paths: true,
                ..Settings::default()
            };
            stage.window.set_settings(&mut stage.ui, settings, None);
            stage.settle();
            let what = format!("{toolbar:?}, sidebar {sidebar}");
            let search = stage.node(Role::TextField, "Search").expect("it").bounds;
            let start = if sidebar {
                stage
                    .node(Role::Group, "Places")
                    .expect("it")
                    .bounds
                    .right()
            } else {
                stage.button("Forward").bounds.right()
            };
            let end = match toolbar {
                ToolbarPlace::Top => stage.button("New folder").bounds.x,
                _ => 1200.,
            };
            assert!(search.x - start < 70., "{what}: {search:?} after {start}");
            assert!(end - search.right() < 30., "{what}: {search:?} to {end}");
            assert_eq!(crumbs(&stage, "left"), ["Disk", "home", "Work"], "{what}");
            stage.key_with("f", COMMAND);
            stage.type_text("two");
            assert_eq!(stage.tiles(), ["two.jpg"], "{what}");
        }
    }
}

#[test]
fn another_theme_keeps_a_path_in_each_pane() {
    let mut stage = two();
    stage.key_with("l", COMMAND);
    let light = View {
        theme: Theme::Light,
        ..View::default()
    };
    stage.window.set_view(&mut stage.ui, light);
    stage.settle();
    assert_eq!(field(&stage), None);
    assert_eq!(crumbs(&stage, "left"), ["Disk", "home", "Work"]);
    assert_eq!(crumbs(&stage, "right"), ["Disk", "home", "Photos"]);
    let at = crumb(&stage, "left", "home").bounds.center();
    click_slowly(&mut stage, at);
    assert_eq!(
        (active(&stage), stage.window.path()),
        ("left", Some("/home"))
    );
}

/// The middle of the field.
fn middle_of_field(stage: &Stage) -> Point {
    let input = stage.ui.focused_input().expect("the field");
    stage.ui.bounds(input).expect("it").center()
}

#[test]
fn a_click_in_the_field_keeps_it_with_its_text_and_its_answer() {
    let mut stage = two();
    for (side, path) in [("right", "/home/Photos"), ("left", "/home/Work")] {
        // The second press of a double click is in the field.
        let at = empty(&stage, side).bounds.center();
        click_slowly(&mut stage, at);
        click_slowly(&mut stage, at);
        assert_eq!(field(&stage), Some((side, path.into())));
        let ticket = enter(&mut stage, "/home/Wrok");
        refuse(&mut stage, ticket, NONE);
        let at = middle_of_field(&stage);
        click_slowly(&mut stage, at);
        assert_eq!(field(&stage), Some((side, "/home/Wrok".into())));
        assert!(stage.has_text(NONE), "it still says why");
        let ticket = enter(&mut stage, "/home");
        let at = middle_of_field(&stage);
        click_slowly(&mut stage, at);
        stage.press_with(PointerButton::Secondary, at);
        assert_eq!(field(&stage), Some((side, "/home".into())));
        say(&mut stage, ticket, "/home", None);
        stage.settle();
        assert_eq!(crumbs(&stage, side), ["Disk", "home"]);
    }
}

#[test]
fn the_mouse_selects_text_in_the_field() {
    let mut stage = two();
    stage.key_with("l", COMMAND);
    let input = stage.ui.focused_input().expect("the field");
    let caret = |stage: &Stage, at: usize| {
        let caret = stage.ui.input_rects(input, 0..at)[0];
        point(caret.right(), caret.center().y)
    };
    let (from, to) = (caret(&stage, 6), caret(&stage, 9));
    stage.press(from);
    stage.settle();
    stage.ui.dispatch(Event::MouseMove { pos: to });
    stage.settle();
    stage.ui.dispatch(Event::MouseUp { pos: to });
    stage.settle();
    assert_eq!(stage.ui.input_selection(input), Some(6..9));
    stage.type_text("X");
    assert_eq!(field(&stage), Some(("right", "/home/Xtos".into())));
}

#[test]
fn a_press_on_files_or_a_button_of_the_mouse_ends_the_field_as_without_the_option() {
    for on in [true, false] {
        for side in SIDES {
            let mut stage = two();
            set(&mut stage, on);
            let files = stage.side(side).bounds;
            // On the files, and beside the titles above them.
            for at in [
                point(files.x + 40., files.bottom() - 20.),
                point(files.x + 160., files.y - 10.),
            ] {
                stage.key_with("l", COMMAND);
                assert!(stage.ui.focused_input().is_some());
                click_slowly(&mut stage, at);
                assert_eq!(stage.ui.focused_input(), None, "{on} {side}");
                assert_eq!(active(&stage), side, "{on}");
                assert!(files_have_keys(&stage), "{on} {side}");
                stage.key("tab");
            }
        }
        let mut stage = two();
        set(&mut stage, on);
        for (button, path) in [
            (PointerButton::Back, "/home/Work"),
            (PointerButton::Forward, "/home/Photos"),
        ] {
            stage.key_with("l", COMMAND);
            let at = middle_of_field(&stage);
            stage.press_with(button, at);
            assert_eq!(stage.window.path(), Some(path), "{on}");
            assert_eq!(stage.ui.focused_input(), None, "{on}");
        }
    }
}

fn found() -> Vec<Hit> {
    vec![
        hit("/home/Work/deep", "x.txt", 1000),
        hit("/home/Photos/deep", "x.txt", 2000),
    ]
}

fn other(side: &str) -> &'static str {
    if side == "left" { "right" } else { "left" }
}

/// Goes to the pane on this side if it is not active.
fn go_to(stage: &mut Stage, side: &str) {
    if active(stage) != side {
        stage.ui.focus(stage.files().id);
        stage.key("tab");
    }
    assert_eq!(active(stage), side);
}

/// Two panes, with the results of a search in the open folder on this side.
fn with_results(side: &str) -> Stage {
    let mut stage = two();
    stage.change("/home/Work", |names| names.push("b.txt".into()));
    go_to(&mut stage, side);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, found());
    end(&mut stage, ticket, false, 0);
    stage
}

/// Whether the path that is called `name` says that it is of results.
fn says_results(stage: &Stage, name: &str) -> bool {
    let bar = stage.node(Role::Group, name).expect("the path").id;
    let tree = stage.ui.access_tree();
    tree.iter()
        .any(|n| n.parent == Some(bar) && n.label == "Results in")
}

fn of_results(stage: &Stage, side: &str) -> bool {
    says_results(stage, &format!("Path on the {side}"))
}

/// The path of the folder that is open on this side at first.
fn way(side: &str) -> [&'static str; 3] {
    let folder = if side == "left" { "Work" } else { "Photos" };
    ["Disk", "home", folder]
}

/// A file of that folder.
fn file(side: &str) -> &'static str {
    if side == "left" { "b.txt" } else { "one.jpg" }
}

#[test]
fn the_path_of_results_is_in_their_pane_whichever_is_active() {
    for side in SIDES {
        let mut stage = two();
        go_to(&mut stage, side);
        let ticket = begin(&mut stage, "x");
        let right = |stage: &Stage, what: &str| {
            assert!(of_results(stage, side), "{side}: {what}");
            assert!(!of_results(stage, other(side)), "{side}: {what}");
            for side in SIDES {
                assert_eq!(crumbs(stage, side), way(side), "{side}: {what}");
            }
        };
        right(&stage, "the search goes on");
        for what in ["the other pane is active", "their pane is active"] {
            stage.key("tab");
            right(&stage, what);
            bring(&mut stage, ticket, found());
            right(&stage, what);
        }
        stage.key("tab");
        end(&mut stage, ticket, false, 0);
        right(&stage, "it ends beside the active pane");
        // The path at the top is that of the active pane.
        set(&mut stage, false);
        assert!(!says_results(&stage, "Path"));
        stage.key("tab");
        assert!(says_results(&stage, "Path"));
        set(&mut stage, true);
        right(&stage, "each pane has its path again");
        // The folder is in the tab before.
        stage.key_with("w", COMMAND);
        assert!(!of_results(&stage, side));
        assert_eq!(crumbs(&stage, side), way(side));
    }
}

#[test]
fn a_folder_in_the_path_of_results_opens_beside_them_in_their_pane() {
    for side in SIDES {
        for from in SIDES {
            let mut stage = with_results(side);
            go_to(&mut stage, from);
            let at = crumb(&stage, side, "home").bounds.center();
            click_slowly(&mut stage, at);
            let what = format!("results on the {side}, pressed from the {from}");
            assert_eq!(active(&stage), side, "{what}");
            assert_eq!(crumbs(&stage, side), ["Disk", "home"], "{what}");
            assert!(!of_results(&stage, side), "{what}");
            assert_eq!(crumbs(&stage, other(side)), way(other(side)), "{what}");
            assert_eq!(tabs(&stage), [way(side)[2], "Search: x", "home"], "{what}");
        }
    }
}

#[test]
fn a_path_of_results_takes_no_files() {
    let files = [PathBuf::from("/other/x.txt")];
    for side in SIDES {
        let mut stage = with_results(side);
        go_to(&mut stage, other(side));
        for button in bar(&stage, side).1 {
            let (at, what) = (button.bounds.center(), format!("{side}: {}", button.label));
            stage.ui.files_over(at, &files);
            stage.settle();
            assert_eq!(framed(&stage), None, "{what}");
            stage.ui.files_drop(at, files.to_vec());
            stage.settle();
            assert_eq!(stage.window.next_work(), None, "{what}");
            let from = stage.middle(file(other(side)));
            drag(&mut stage, from, at);
            assert_eq!(framed(&stage), None, "{what}");
            stage.ui.dispatch(Event::MouseUp { pos: at });
            stage.settle();
            assert_eq!(stage.window.next_work(), None, "{what}");
        }
        // The path of the folder beside them does.
        let home = crumb(&stage, other(side), "home").bounds.center();
        assert!(stage.ui.files_over(home, &files));
        assert!(stage.ui.files_drop(home, files.to_vec()));
        stage.settle();
        let right = put(&["/other/x.txt"], Place::At("/home".into()), false);
        assert_eq!(stage.window.next_work(), right, "{side}");
    }
}

#[test]
fn a_result_is_not_dragged_to_a_path() {
    for side in SIDES {
        let mut stage = with_results(side);
        for to in SIDES {
            let at = crumb(&stage, to, "home").bounds.center();
            let from = stage.middle("x.txt");
            drag(&mut stage, from, at);
            assert_eq!(framed(&stage), None, "from the {side} to the {to}");
            stage.ui.dispatch(Event::MouseUp { pos: at });
            stage.settle();
            assert_eq!(stage.window.next_work(), None);
        }
    }
}

#[test]
fn the_field_opens_in_the_path_of_results_and_leaves_them_in_their_tab() {
    for side in SIDES {
        let folder = format!("/home/{}", way(side)[2]);
        for by_mouse in [false, true] {
            let mut stage = with_results(side);
            if by_mouse {
                go_to(&mut stage, other(side));
                let at = empty(&stage, side).bounds.center();
                click_slowly(&mut stage, at);
            } else {
                stage.key_with("l", COMMAND);
            }
            assert_eq!(active(&stage), side);
            assert_eq!(field(&stage), Some((side, folder.clone())));
            stage.key("escape");
            assert_eq!(field(&stage), None);
            assert!(of_results(&stage, side));
            assert_eq!(crumbs(&stage, side), way(side));
            // A press in the other pane brings the path back too.
            stage.key_with("l", COMMAND);
            let files = stage.side(other(side)).bounds;
            click_slowly(&mut stage, point(files.x + 40., files.bottom() - 20.));
            assert_eq!((active(&stage), field(&stage)), (other(side), None));
            assert!(of_results(&stage, side));
            go_to(&mut stage, side);
            stage.key_with("l", COMMAND);
            let ticket = enter(&mut stage, "/home");
            say(&mut stage, ticket, "/home", None);
            stage.settle();
            assert_eq!(crumbs(&stage, side), ["Disk", "home"]);
            assert_eq!(tabs(&stage), [way(side)[2], "Search: x", "home"]);
            assert_eq!(crumbs(&stage, other(side)), way(other(side)));
        }
    }
}

#[test]
fn the_path_of_results_fits_a_narrow_pane() {
    let mut stage = two();
    let path = "/ten letter/ten letter/ten letter/ten letter";
    stage.disk.push((path, Vec::new()));
    stage.window.visit(path);
    stage.settle();
    let narrow = 2. * 440. + 224. + 268.;
    resize(&mut stage, narrow);
    assert_eq!(crumbs(&stage, "right").len(), 3);
    begin(&mut stage, "x");
    for active in ["right", "left"] {
        go_to(&mut stage, active);
        for (width, folders) in [(880., 2), (narrow, 2), (3000., 4)] {
            resize(&mut stage, width);
            let what = format!("{width} wide, the {active} is active");
            assert!(of_results(&stage, "right"), "{what}");
            assert_eq!(crumbs(&stage, "right").len(), folders, "{what}");
            let (bar, inside) = bar(&stage, "right");
            for node in &inside {
                let b = node.bounds;
                let is_in = b.x >= bar.bounds.x && b.right() <= bar.bounds.right() + 0.5;
                assert!(is_in, "{what}: {b:?}");
            }
            assert!(empty(&stage, "right").bounds.w >= 24., "{what}");
        }
    }
}

#[test]
fn results_keep_their_rules_with_a_path_in_each_pane() {
    let new = |stage: &Stage| stage.node(Role::Button, "New folder").is_some();
    for side in SIDES {
        let mut stage = with_results(side);
        assert!(!new(&stage), "{side}");
        // Properties take the files of one folder.
        stage.click("x.txt");
        let (key, held) = if cfg!(target_os = "macos") {
            ("i", COMMAND)
        } else {
            let option = KeyModifiers {
                option: true,
                ..KeyModifiers::default()
            };
            ("enter", option)
        };
        stage.key_with(key, held);
        assert!(stage.window.next_examine().is_none());
        assert!(stage.node(Role::Dialog, "Properties").is_none());
        go_to(&mut stage, other(side));
        assert!(new(&stage), "{side}: a folder is active");
        // A result is compared with a file of the folder beside.
        let name = file(other(side));
        let at = stage.middle(name);
        stage.press_with(PointerButton::Secondary, at);
        let item = stage.node(Role::MenuItem, "Compare files");
        stage.click_at(item.expect("the item").bounds.center());
        let Some(Work::Compare(both)) = stage.window.next_work() else {
            panic!("{side}: it does not compare");
        };
        let place = |parent: &str, name: &str| Place::Inside {
            parent: parent.into(),
            name: name.into(),
        };
        let folder = format!("/home/{}", way(other(side))[2]);
        assert!(both.contains(&place(&folder, name)), "{both:?}");
        let result = |place: &Place| {
            found().iter().any(|hit| {
                *place
                    == Place::Inside {
                        parent: hit.parent.clone(),
                        name: hit.name.clone(),
                    }
            })
        };
        assert!(both.iter().any(result), "{both:?}");
    }
}
