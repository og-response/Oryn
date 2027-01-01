use organza::{AccessNode, AccessValue, Key, NodeId, Rect, Role, point, size};
use oryn_ui::{ExtraButton, Extras, Mode, Setting, Settings, Theme, ToolbarPlace, View, Work};

use crate::stage::{COMMAND, Stage};
use ToolbarPlace::{Bottom, Left, Right, Top};

const PLACES: [ToolbarPlace; 4] = [Top, Bottom, Left, Right];
const BUTTONS: [&str; 4] = ["New folder", "View", "Two panes", "Details"];

fn put(stage: &mut Stage, toolbar: ToolbarPlace) {
    set(stage, toolbar, false);
}

fn set(stage: &mut Stage, toolbar: ToolbarPlace, shortcuts: bool) {
    let settings = Settings {
        updates: Some(true),
        toolbar,
        shortcuts,
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.settle();
}

fn words(stage: &Stage, node: NodeId) -> Vec<String> {
    let parts = stage.ui.children(node).into_iter();
    let shown = parts.filter(|&part| stage.ui.bounds(part).is_some_and(|b| b.w > 0.));
    let words = shown.filter_map(|part| stage.ui.text(part));
    words.map(Into::into).collect()
}

fn key(name: &str) -> String {
    name.parse::<Key>().expect("a key").label()
}

fn resize(stage: &mut Stage, width: f32, height: f32) {
    stage.ui.set_viewport(size(width, height), 2.);
    stage.settle();
}

fn buttons(stage: &Stage) -> Vec<AccessNode> {
    let bar = stage.node(Role::Group, "Toolbar").expect("the toolbar").id;
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.parent == Some(bar));
    tree
}

fn group(stage: &Stage, label: &str) -> Option<Rect> {
    stage.node(Role::Group, label).map(|n| n.bounds)
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

fn search(stage: &Stage) -> Rect {
    let field = stage.node(Role::TextField, "Search");
    field.expect("the search").bounds
}

fn focused(stage: &Stage) -> Option<NodeId> {
    stage.ui.focused()
}

fn in_every_window(mut check: impl FnMut(&mut Stage, &str)) {
    for (sidebar, panes) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut stage = Stage::new(Mode::List);
        if panes {
            stage.click("Two panes");
        }
        if !sidebar {
            stage.click("Hide sidebar");
        }
        for (width, height) in [
            (1440., 900.),
            (1200., 800.),
            (1000., 500.),
            (900., 420.),
            (640., 420.),
            (520., 320.),
        ] {
            resize(&mut stage, width, height);
            let what = format!("at {width}, sidebar {sidebar}, two panes {panes}");
            check(&mut stage, &what);
        }
    }
}

#[test]
fn only_the_buttons_move_and_they_cover_nothing() {
    in_every_window(|stage, window| {
        put(stage, Top);
        let (path, find) = (group(stage, "Path").expect("the path"), search(stage));
        let places = group(stage, "Places");
        for (place, keys) in PLACES.into_iter().flat_map(|p| [(p, false), (p, true)]) {
            set(stage, place, keys);
            let what = format!("{place:?} {window}, shortcuts {keys}");
            let all = stage.ui.viewport();
            let area = stage.ui.parent(stage.files().id);
            let files = area.and_then(|area| stage.ui.bounds(area));
            let files = files.expect("the area of the files");
            let shown = buttons(stage);
            assert!(shown.len() >= 2, "{what}");
            assert_eq!(shown[0].label, "New folder");
            assert_eq!(shown[1].label, "View: List");
            let now = group(stage, "Path").expect("the path");
            if group(stage, "Places") == places && !keys {
                assert_eq!((now.x, now.y), (path.x, path.y), "{what}");
                assert!(now.w >= path.w, "{what}: {now:?}");
            }
            assert!(now.y < 88., "{what}: {now:?}");
            assert!((search(stage).y - find.y).abs() < 5., "{what}");
            for button in &shown {
                let b = button.bounds;
                assert!(b.x >= 0. && b.right() <= all.w, "{what}: {button:?}");
                assert!(b.bottom() <= all.h - 34., "{what}: {button:?}");
                let right_place = match place {
                    Top => b.x >= search(stage).right() && b.y < files.y,
                    Bottom => b.y >= files.bottom(),
                    Left => b.right() <= files.x && b.y > now.bottom(),
                    Right => b.x >= files.right() && b.y > now.bottom(),
                };
                assert!(right_place, "{what}: {button:?} beside {files:?}");
                for beside in ["Places", "Details"] {
                    let beside = group(stage, beside);
                    assert!(!beside.is_some_and(|other| overlap(b, other)), "{what}");
                }
            }
            let mut tree = stage.ui.access_tree();
            tree.retain(|n| n.role == Role::List);
            for list in &tree {
                assert!(list.bounds.w >= 400., "{what}: {:?}", list.bounds);
                assert!(list.bounds.right() <= all.w, "{what}: {:?}", list.bounds);
            }
        }
    });
}

#[test]
fn a_column_is_outermost_and_the_details_give_way_to_it() {
    let mut stage = Stage::new(Mode::List);
    put(&mut stage, Right);
    let details = group(&stage, "Details").expect("the details");
    assert!(details.right() <= buttons(&stage)[0].bounds.x);
    put(&mut stage, Left);
    let places = group(&stage, "Places").expect("the sidebar");
    assert!(places.right() <= buttons(&stage)[0].bounds.x);
    for (place, room) in [(Top, true), (Bottom, true), (Left, false), (Right, false)] {
        put(&mut stage, place);
        resize(&mut stage, 480. + 268. + 224., 700.);
        assert_eq!(group(&stage, "Details").is_some(), room, "{place:?}");
        let offered = stage.node(Role::Button, "Details").is_some();
        assert_eq!(offered, room, "{place:?}");
        assert!(group(&stage, "Places").is_some());
        resize(&mut stage, 480. + 224., 700.);
        assert_eq!(group(&stage, "Places").is_some(), room, "{place:?}");
        resize(&mut stage, 2. * 440., 700.);
        let offered = stage.node(Role::Button, "Two panes").is_some();
        assert_eq!(offered, room, "{place:?}");
    }
}

#[test]
fn the_column_takes_the_room_that_is_kept_for_it() {
    for (place, keys, column) in [
        (Left, false, 52.),
        (Right, false, 52.),
        (Left, true, 68.),
        (Right, true, 68.),
    ] {
        let mut stage = Stage::new(Mode::List);
        let files = |stage: &Stage| {
            let area = stage.ui.parent(stage.files().id);
            area.and_then(|area| stage.ui.bounds(area)).map(|b| b.w)
        };
        let least = 480. + 268. + 224.;
        resize(&mut stage, least, 700.);
        let without = files(&stage);
        set(&mut stage, place, keys);
        let least = least + column;
        resize(&mut stage, least, 700.);
        assert_eq!(files(&stage), without, "{place:?}");
        assert!(group(&stage, "Details").is_some(), "{place:?}");
        resize(&mut stage, least - 1., 700.);
        assert!(group(&stage, "Details").is_none(), "{place:?}");
    }
}

#[test]
fn the_search_makes_room_only_for_buttons_beside_it() {
    let mut stage = Stage::new(Mode::List);
    resize(&mut stage, 1440., 700.);
    let full = search(&stage).w;
    resize(&mut stage, 1200., 700.);
    assert!(search(&stage).w < full);
    for place in [Bottom, Left, Right] {
        put(&mut stage, place);
        assert_eq!(search(&stage).w, full, "{place:?}");
    }
}

#[test]
fn the_view_panel_opens_beside_its_button_and_inside_the_window() {
    let mut full = None;
    in_every_window(|stage, window| {
        if stage.ui.viewport().h < 420. {
            return;
        }
        for place in PLACES {
            put(stage, place);
            let what = format!("{place:?} {window}");
            let (at, buttons) = (stage.view_button(), buttons(stage));
            stage.click_at(at);
            let panel = stage.node(Role::Dialog, "View").expect("the panel").bounds;
            let all = stage.ui.viewport();
            assert!(panel.x >= 8. && panel.right() <= all.w - 8., "{what}");
            assert!(panel.y >= 8. && panel.bottom() <= all.h - 8., "{what}");
            assert_eq!(*full.get_or_insert(panel.h), panel.h, "{what} it is cut");
            if place == Bottom {
                assert_eq!(panel.x, buttons[1].bounds.x, "{what}");
            }
            for button in buttons {
                let b = button.bounds;
                let beside = match place {
                    Top => panel.y >= b.bottom(),
                    Bottom => panel.bottom() <= b.y,
                    Left => panel.x >= b.right() && panel.x <= b.right() + 20.,
                    Right => panel.right() <= b.x && panel.right() >= b.x - 20.,
                };
                assert!(beside, "{what}: {panel:?} at {b:?}");
            }
            stage.click_at(at);
            assert!(stage.node(Role::Dialog, "View").is_none(), "{what}");
        }
    });
}

#[test]
fn the_view_panel_follows_when_the_window_changes_its_size() {
    let mut stage = Stage::new(Mode::Grid);
    put(&mut stage, Right);
    stage.open_view_panel();
    resize(&mut stage, 1000., 600.);
    let panel = stage.node(Role::Dialog, "View").expect("the panel").bounds;
    assert!(panel.right() <= 948. && panel.right() >= 930., "{panel:?}");
    resize(&mut stage, 640., 420.);
    assert!(stage.node(Role::Dialog, "View").is_none());
    stage.open_view_panel();
    stage.click("List");
    stage.key("escape");
    assert_eq!(buttons(&stage)[1].label, "View: List");
}

#[test]
fn every_button_works_and_says_its_state_in_every_place() {
    for (sidebar, place) in [true, false]
        .into_iter()
        .flat_map(|s| PLACES.map(|p| (s, p)))
    {
        let mut stage = Stage::new(Mode::List);
        if !sidebar {
            stage.click("Hide sidebar");
        }
        put(&mut stage, place);
        let labels: Vec<String> = buttons(&stage).into_iter().map(|n| n.label).collect();
        assert_eq!(labels[1], "View: List");
        assert_eq!(
            [&labels[0], &labels[2], &labels[3]],
            [BUTTONS[0], BUTTONS[2], BUTTONS[3]]
        );
        assert_eq!(stage.button("Details").value, AccessValue::Toggled(true));
        stage.click("Details");
        assert!(group(&stage, "Details").is_none());
        assert_eq!(stage.button("Details").value, AccessValue::Toggled(false));
        assert_eq!(stage.button("Two panes").value, AccessValue::Toggled(false));
        stage.click("Two panes");
        assert_eq!(stage.button("Two panes").value, AccessValue::Toggled(true));
        stage.side("left");
        stage.side("right");
        stage.click("New folder");
        assert!(stage.node(Role::Dialog, "New folder").is_some());
    }
}

#[test]
fn tab_goes_through_the_buttons_where_they_are() {
    for (place, before) in [(Top, true), (Left, true), (Right, false), (Bottom, false)] {
        let mut stage = Stage::new(Mode::List);
        put(&mut stage, place);
        let mut order = Vec::new();
        let start = stage.button("Hide sidebar").id;
        stage.ui.focus(start);
        loop {
            stage.key("tab");
            let node = focused(&stage).expect("a control");
            if node == start {
                break;
            }
            order.push(node);
        }
        let at = |node| order.iter().position(|&n| n == node).expect("a stop");
        let stops: Vec<usize> = buttons(&stage).iter().map(|n| at(n.id)).collect();
        assert!(
            stops.is_sorted_by(|a, b| a + 1 == *b),
            "{place:?}: {stops:?}"
        );
        let files = at(stage.files().id);
        assert_eq!(stops[3] < files, before, "{place:?}");
        let tree = stage.ui.access_tree();
        let read = |id| tree.iter().position(|n| n.id == id).expect("it is there");
        let first = read(buttons(&stage)[0].id);
        assert_eq!(first < read(stage.files().id), before, "{place:?}");
    }
}

#[test]
fn tab_passes_the_resting_pane_beside_a_column() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Two panes");
    put(&mut stage, Left);
    for side in ["right", "left"] {
        let files = stage.side(side);
        stage.click_at(point(files.bounds.x + 100., 600.));
        let last = buttons(&stage).pop().expect("a button").id;
        stage.ui.focus(last);
        stage.key("tab");
        let other = stage.side(if side == "left" { "right" } else { "left" }).id;
        while focused(&stage) != Some(files.id) {
            assert_ne!(focused(&stage), Some(other), "{side}");
            stage.key("tab");
        }
        assert_eq!(focused(&stage), Some(files.id), "{side}");
    }
}

fn menu(stage: &Stage) -> AccessNode {
    let menu = stage.node(Role::PopUpButton, "Position of the toolbar");
    menu.expect("the menu")
}

fn pick(stage: &mut Stage, item: &str) -> Vec<String> {
    stage.click_at(menu(stage).bounds.center());
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.role == Role::MenuItem);
    let at = tree.iter().find(|n| n.label == item).expect(item);
    stage.click_at(at.bounds.center());
    tree.into_iter().map(|n| n.label).collect()
}

#[test]
fn the_menu_in_the_settings_moves_the_buttons_at_once() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    stage.show_section("Sidebar and toolbar");
    let says = |stage: &Stage| menu(stage).value;
    assert_eq!(says(&stage), AccessValue::Text("Top".into()));
    assert!(menu(&stage).help.contains("do not move with them"));
    for (name, place) in [
        ("Left", Left),
        ("Bottom", Bottom),
        ("Right", Right),
        ("Top", Top),
    ] {
        assert_eq!(pick(&mut stage, name), ["Top", "Bottom", "Left", "Right"]);
        let set = Work::Set(Setting::Toolbar(place));
        assert_eq!(stage.window.next_work(), Some(set));
        assert_eq!(says(&stage), AccessValue::Text(name.into()));
        assert_eq!(focused(&stage), Some(menu(&stage).id));
        let bar = group(&stage, "Toolbar");
        assert!(bar.is_none(), "the panel is above it");
        stage.key("escape");
        let at = buttons(&stage)[0].bounds.center();
        let near = match place {
            Top => at.y < 100. && at.x > 700.,
            Bottom => at.y > 700.,
            Left => at.x < 300. && at.y > 100. && at.y < 200.,
            Right => at.x > 1140. && at.y > 100. && at.y < 200.,
        };
        assert!(near, "{name}: {at:?}");
        stage.key_with(",", COMMAND);
        assert_eq!(stage.window.next_work(), Some(Work::FindComparers));
    }
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn a_place_that_is_not_kept_goes_back() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    stage.show_section("Sidebar and toolbar");
    pick(&mut stage, "Left");
    let settings = Settings {
        updates: Some(true),
        ..Settings::default()
    };
    let why = Some("The disk is full");
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.settle();
    assert_eq!(menu(&stage).value, AccessValue::Text("Top".into()));
    assert!(stage.has_text("The disk is full"));
    stage.key("escape");
    assert!(buttons(&stage)[0].bounds.y < 100.);
}

#[test]
fn the_search_and_the_keyboard_stay_when_the_buttons_move() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("f", COMMAND);
    stage.type_text(".");
    assert_eq!(stage.tiles().len(), 3);
    let field = focused(&stage);
    stage.show_bars();
    pick(&mut stage, "Left");
    stage.key("escape");
    assert_eq!(focused(&stage), field);
    stage.type_text("jpg");
    assert_eq!(stage.tiles(), ["a.jpg"]);
    stage.key("escape");
    let button = stage.button("Details").id;
    stage.ui.focus(button);
    stage.show_bars();
    pick(&mut stage, "Right");
    stage.key("escape");
    assert_eq!(focused(&stage), Some(stage.files().id));
}

#[test]
fn the_search_goes_on_when_the_new_place_hides_the_sidebar() {
    let mut stage = Stage::new(Mode::List);
    resize(&mut stage, 720., 600.);
    stage.key_with("f", COMMAND);
    stage.type_text(".");
    assert!(group(&stage, "Places").is_some());
    stage.show_bars();
    pick(&mut stage, "Left");
    stage.key("escape");
    assert!(group(&stage, "Places").is_none());
    stage.type_text("jpg");
    assert_eq!(stage.tiles(), ["a.jpg"]);
}

#[test]
fn another_theme_and_look_keep_the_place() {
    for place in PLACES {
        let mut stage = Stage::new(Mode::Grid);
        put(&mut stage, place);
        let before: Vec<Rect> = buttons(&stage).iter().map(|n| n.bounds).collect();
        let view = View {
            theme: Theme::Light,
            ..stage.window.view()
        };
        stage.window.set_view(&mut stage.ui, view);
        stage.settle();
        let after: Vec<Rect> = buttons(&stage).iter().map(|n| n.bounds).collect();
        assert_eq!(after, before, "{place:?}");
        stage.click("Hide sidebar");
        stage.click("Show sidebar");
        let after: Vec<Rect> = buttons(&stage).iter().map(|n| n.bounds).collect();
        assert_eq!(after, before, "{place:?}");
        stage.click("a.jpg");
        assert_eq!(stage.selected(), ["a.jpg"]);
        stage.frame();
        assert!(!stage.ui.wants_frame());
    }
}

#[test]
fn the_selected_file_stays_in_view_when_the_buttons_move() {
    let mut stage = Stage::at(Mode::List, "/many");
    let last = stage.tiles().into_iter().rfind(|name| stage.in_view(name));
    let last = last.expect("a file");
    stage.click(&last);
    put(&mut stage, Bottom);
    let row = stage.tile(&last).bounds;
    assert!(row.bottom() <= buttons(&stage)[0].bounds.y, "{row:?}");
}

#[test]
fn a_press_beside_the_buttons_leaves_the_files_the_keyboard_and_the_selection() {
    for place in [Bottom, Left, Right] {
        let mut stage = Stage::new(Mode::List);
        put(&mut stage, place);
        stage.click("b.txt");
        let last = buttons(&stage).pop().expect("a button").bounds;
        let beside = match place {
            Bottom => point(last.right() + 200., last.center().y),
            _ => point(last.center().x, last.bottom() + 100.),
        };
        stage.click_at(beside);
        assert_eq!(focused(&stage), Some(stage.files().id));
        assert_eq!(stage.selected(), ["b.txt"]);
    }
}

const STEPS: [&str; 2] = if cfg!(target_os = "macos") {
    ["cmd-[", "cmd-]"]
} else {
    ["alt-left", "alt-right"]
};

fn keys(stage: &Stage) -> Vec<String> {
    let steps = ["Back", "Forward"].map(|label| stage.node(Role::Button, label).expect(label));
    let all = steps.into_iter().chain(buttons(stage));
    let last = all.map(|n| words(stage, n.id).pop().unwrap_or_default());
    last.collect()
}

#[test]
fn the_buttons_show_the_shortcuts_that_they_have() {
    for (sidebar, place) in [true, false]
        .into_iter()
        .flat_map(|s| PLACES.map(|p| (s, p)))
    {
        let mut stage = Stage::new(Mode::List);
        if !sidebar {
            stage.click("Hide sidebar");
        }
        put(&mut stage, place);
        let names = |stage: &Stage| -> Vec<String> {
            let tree = stage.ui.access_tree().into_iter();
            tree.map(|n| n.label).collect()
        };
        let (before, without) = (names(&stage), keys(&stage));
        let right = [
            key(STEPS[0]),
            key(STEPS[1]),
            key("f7"),
            without[3].clone(),
            key("cmd-\\"),
            String::new(),
        ];
        for key in [&right[0], &right[1], &right[2], &right[4]] {
            assert!(!without.contains(key), "{place:?}");
        }
        set(&mut stage, place, true);
        assert_eq!(keys(&stage), right, "{place:?}, sidebar {sidebar}");
        assert_eq!(names(&stage), before, "a screen reader says the same");
        set(&mut stage, place, false);
        assert_eq!(keys(&stage), without);
    }
}

#[test]
fn the_shortcuts_on_the_buttons_do_what_the_buttons_do() {
    let press = |stage: &mut Stage, key| {
        stage.send_key(key);
        stage.settle();
    };
    let mut stage = Stage::new(Mode::List);
    stage.key("f7");
    assert!(stage.node(Role::Dialog, "New folder").is_some());
    stage.key("escape");
    press(&mut stage, "cmd-\\");
    assert_eq!(stage.button("Two panes").value, AccessValue::Toggled(true));
    press(&mut stage, "cmd-\\");
    let steps = |stage: &Stage| {
        ["Back", "Forward"].map(|label| stage.node(Role::Button, label).expect(label).disabled)
    };
    stage.window.visit("/home/Photos");
    stage.settle();
    assert_eq!(steps(&stage), [false, true]);
    press(&mut stage, STEPS[0]);
    assert_eq!(steps(&stage), [true, false]);
    press(&mut stage, STEPS[1]);
    assert_eq!(steps(&stage), [false, true]);
}

#[test]
fn shortcuts_at_the_top_give_way_to_the_path() {
    let mut stage = Stage::new(Mode::List);
    set(&mut stage, Top, true);
    for (width, shown) in [(1440., true), (1130., true), (1110., false), (640., false)] {
        resize(&mut stage, width, 700.);
        let back = stage.node(Role::Button, "Back").expect("back").id;
        let new = stage.button("New folder").id;
        assert_eq!(!words(&stage, back).is_empty(), shown, "at {width}");
        assert_eq!(words(&stage, new).len() == 2, shown, "at {width}");
        let path = group(&stage, "Path").expect("the path");
        assert!(path.w >= 100., "at {width}: {path:?}");
    }
    for place in [Bottom, Left, Right] {
        set(&mut stage, place, true);
        let right = [key(STEPS[0]), key(STEPS[1]), key("f7")];
        assert_eq!(keys(&stage)[..3], right);
        let path = group(&stage, "Path").expect("the path");
        assert!(path.w >= 100., "{place:?}: {path:?}");
    }
}

#[test]
fn the_switch_in_the_settings_shows_the_shortcuts_at_once() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    stage.show_section("Sidebar and toolbar");
    for on in [true, false] {
        let switch = |stage: &Stage| stage.node(Role::Switch, "Show shortcuts").expect("it");
        assert_eq!(switch(&stage).value, AccessValue::Toggled(!on));
        let at = switch(&stage).bounds.center();
        stage.click_at(at);
        let set = Work::Set(Setting::Shortcuts(on));
        assert_eq!(stage.window.next_work(), Some(set));
        assert_eq!(switch(&stage).value, AccessValue::Toggled(on));
        stage.key("escape");
        assert_eq!(keys(&stage)[2] == key("f7"), on);
        stage.key_with(",", COMMAND);
        assert_eq!(stage.window.next_work(), Some(Work::FindComparers));
    }
}

fn with_extras(stage: &mut Stage, toolbar: ToolbarPlace, shortcuts: bool, extras: Extras) {
    let settings = Settings {
        toolbar,
        shortcuts,
        extras,
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.settle();
}

fn all_extras() -> Extras {
    ExtraButton::ALL.into_iter().collect()
}

const EXTRAS: [&str; 3] = [
    "Browse both panes together",
    "Show the files of all folders below",
    "Shelf",
];

fn extras(stage: &Stage) -> Vec<String> {
    let labels = buttons(stage).into_iter().map(|n| n.label);
    labels.filter(|l| EXTRAS.contains(&&l[..])).collect()
}

#[test]
fn the_buttons_that_are_chosen_fit_in_every_window() {
    in_every_window(|stage, window| {
        for (place, keys) in PLACES.into_iter().flat_map(|p| [(p, false), (p, true)]) {
            with_extras(stage, place, keys, all_extras());
            let what = format!("{place:?} {window}, shortcuts {keys}");
            let all = stage.ui.viewport();
            let shown = buttons(stage);
            assert!(extras(stage) == EXTRAS || place == Top, "{what}");
            for pair in shown.windows(2) {
                assert!(!overlap(pair[0].bounds, pair[1].bounds), "{what}");
            }
            let last = shown.last().expect("a button").bounds;
            assert!(last.right() <= all.w, "{what}: {last:?}");
            let path = group(stage, "Path").expect("the path");
            assert!(path.w >= 60., "{what}: {path:?}");
            assert!(search(stage).right() <= all.w, "{what}");
        }
    });
}

#[test]
fn each_button_is_chosen_in_the_settings() {
    for (extra, label) in ExtraButton::ALL.into_iter().zip(EXTRAS) {
        let mut stage = Stage::new(Mode::List);
        assert!(extras(&stage).is_empty());
        for on in [true, false] {
            stage.show_bars();
            stage.window.next_work();
            let switch = stage.node(Role::Switch, label).expect(label).id;
            stage.ui.focus(switch);
            stage.key("space");
            let set = Work::Set(Setting::Extra(extra, on));
            assert_eq!(stage.window.next_work(), Some(set));
            stage.key("escape");
            assert_eq!(extras(&stage).len(), usize::from(on), "{label}");
        }
    }
}

#[test]
fn the_buttons_do_what_they_say() {
    for place in PLACES {
        let mut stage = Stage::new(Mode::List);
        resize(&mut stage, 1440., 900.);
        with_extras(&mut stage, place, false, all_extras());
        let [together, below, shelf] = EXTRAS;
        assert!(stage.button(together).disabled, "{place:?}");
        stage.click("Two panes");
        stage.settle();
        let button = stage.button(together);
        assert!(!button.disabled, "{place:?}");
        assert_eq!(button.value, AccessValue::Toggled(false));
        stage.click(shelf);
        assert!(stage.node(Role::Dialog, "Shelf").is_some(), "{place:?}");
        stage.key("escape");
        while stage.window.next_work().is_some() {}
        stage.click(below);
        let Some(Work::Search { ticket, search }) = stage.window.next_work() else {
            panic!("{place:?}: it lists nothing");
        };
        assert!(search.all);
        stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
        stage.settle();
        assert!(stage.button(below).disabled, "{place:?}");
    }
}

#[test]
fn a_button_shows_the_key_that_it_has() {
    let mut stage = Stage::new(Mode::List);
    resize(&mut stage, 1600., 900.);
    for place in PLACES {
        with_extras(&mut stage, place, true, all_extras());
        let of = |label| words(&stage, stage.button(label).id);
        assert_eq!(of(EXTRAS[2]), [key("cmd-shift-e")], "{place:?}");
        assert!(of(EXTRAS[1]).is_empty(), "{place:?}");
    }
}

#[test]
fn the_button_shows_that_the_panes_go_together() {
    let mut stage = Stage::new(Mode::List);
    resize(&mut stage, 1440., 900.);
    with_extras(&mut stage, Top, false, all_extras());
    stage.click("Two panes");
    stage.settle();
    for on in [true, false] {
        stage.click(EXTRAS[0]);
        stage.settle();
        let value = stage.button(EXTRAS[0]).value;
        assert_eq!(value, AccessValue::Toggled(on));
    }
    stage.click(EXTRAS[0]);
    put(&mut stage, Left);
    with_extras(&mut stage, Left, false, all_extras());
    let value = stage.button(EXTRAS[0]).value;
    assert_eq!(value, AccessValue::Toggled(true));
}
