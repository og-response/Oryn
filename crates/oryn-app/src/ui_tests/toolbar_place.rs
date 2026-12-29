use super::*;
use gpui_kit::{MouseMoveEvent, Pixels, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
use oryn_core::settings::{Settings, ToolbarPlace};
use std::time::Duration;

const TOOLS: [&str; 15] = [
    "tool-back",
    "tool-forward",
    "tool-up",
    "tool-new-file",
    "tool-new-folder",
    "tool-rename",
    "tool-duplicate",
    "tool-delete",
    "tool-preview",
    "tool-view-list",
    "tool-view-grid",
    "tool-view-columns",
    "tool-file-types",
    "tool-preview-panel",
    "tool-more",
];

fn saved() -> Settings {
    Settings::load_from(&data_dir().join("settings.json"))
}

fn write_settings(extra: &str) {
    std::fs::write(
        data_dir().join("settings.json"),
        format!(r#"{{"folderView": "list", {extra}}}"#),
    )
    .unwrap();
}

fn fit(cx: &mut TestAppContext, window: AnyWindowHandle, width: f32, height: f32) {
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(height)));
    cx.run_until_parked();
}

fn find(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    sel: &'static str,
) -> Option<Bounds<Pixels>> {
    frame(cx, window);
    VisualTestContext::from_window(window, cx).debug_bounds(sel)
}

fn pick(cx: &mut TestAppContext, window: AnyWindowHandle, sel: &'static str) {
    send(cx, window, crate::actions::OpenSettings);
    click(cx, window, "section-toolbar");
    click(cx, window, sel);
    click(cx, window, "btn-settings-done");
}

fn assert_inside(name: &str, b: Bounds<Pixels>, width: f32, height: f32) {
    assert!(
        b.left() >= px(0.0) && b.top() >= px(0.0) && b.right() <= px(width),
        "{name}: {b:?}"
    );
    assert!(b.bottom() <= px(height), "{name}: {b:?}");
}

fn assert_tools_between_panes_and_status(cx: &mut TestAppContext, window: AnyWindowHandle) {
    let width = cx
        .update_window(window, |_, w, _| w.viewport_size().width.as_f32())
        .unwrap();
    let head = bounds_of(cx, window, "head-name");
    let status = bounds_of(cx, window, "status-term");
    for name in TOOLS {
        let b = bounds_of(cx, window, name);
        assert!(b.top() > head.bottom(), "{name}: {b:?} {head:?}");
        assert!(b.bottom() <= status.top(), "{name}: {b:?} {status:?}");
        assert!(b.right() <= px(width), "{name}: {b:?}");
    }
}

fn focused(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    ws: &Entity<Workspace>,
) -> Option<usize> {
    cx.update_window(window, |_, w, cx| {
        ws.read(cx)
            .toolbar_place_focus
            .iter()
            .position(|f| f.is_focused(w))
    })
    .unwrap()
}

fn overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.left() < b.right() && b.left() < a.right() && a.top() < b.bottom() && b.top() < a.bottom()
}

#[gpui_kit::test]
fn the_toolbar_starts_in_the_header(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    fit(cx, window, 1600.0, 900.0);
    let settings = bounds_of(cx, window, "btn-settings");
    for name in TOOLS {
        let tool = bounds_of(cx, window, name);
        assert_eq!(tool.center().y, settings.center().y, "{name}");
        assert_eq!(tool.size, size(px(32.0), px(32.0)), "{name}");
    }
    assert_eq!(saved().toolbar_place, ToolbarPlace::Top);
}

#[gpui_kit::test]
fn each_place_moves_the_toolbar_at_once_and_is_saved(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    std::fs::write(b.join("other.txt"), "x").unwrap();
    let (window, _ws) = open(cx, &a, &b);
    let left_row = |cx: &mut TestAppContext| bounds_of(cx, window, "row-notes.txt");
    let right_row = |cx: &mut TestAppContext| bounds_of(cx, window, "row-other.txt");

    pick(cx, window, "settings-toolbar-bottom");
    assert_tools_between_panes_and_status(cx, window);
    let up = bounds_of(cx, window, "tool-up");
    assert_eq!(up.top(), bounds_of(cx, window, "tool-more").top());
    assert_eq!(saved().toolbar_place, ToolbarPlace::Bottom);
    assert!(bounds_of(cx, window, "header-drag").size.width > px(576.0));

    pick(cx, window, "settings-toolbar-left");
    let row = left_row(cx);
    let head = bounds_of(cx, window, "crumb-0");
    for name in TOOLS {
        let b = bounds_of(cx, window, name);
        assert!(b.right() <= row.left(), "{name}: {b:?} {row:?}");
        assert!(b.top() >= head.bottom(), "{name}: {b:?} {head:?}");
        assert_eq!(b.size, size(px(32.0), px(32.0)), "{name}");
    }
    assert_eq!(saved().toolbar_place, ToolbarPlace::Left);

    pick(cx, window, "settings-toolbar-right");
    let row = right_row(cx);
    for name in TOOLS {
        let b = bounds_of(cx, window, name);
        assert!(b.left() >= row.right(), "{name}: {b:?} {row:?}");
        assert!(b.top() >= head.bottom(), "{name}: {b:?} {head:?}");
        assert_inside(name, b, 1440.0, 900.0);
    }
    assert_eq!(saved().toolbar_place, ToolbarPlace::Right);

    fit(cx, window, 1600.0, 900.0);
    pick(cx, window, "settings-toolbar-top");
    let up = bounds_of(cx, window, "tool-up");
    let settings = bounds_of(cx, window, "btn-settings");
    assert_eq!(up.center().y, settings.center().y);
    assert_eq!(saved().toolbar_place, ToolbarPlace::Top);
}

#[gpui_kit::test]
fn the_place_comes_back_after_a_restart(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    pick(cx, window, "settings-toolbar-bottom");
    let (window, _ws) = open(cx, &a, &b);
    assert_tools_between_panes_and_status(cx, window);
}

#[gpui_kit::test]
fn the_bottom_toolbar_sits_above_the_status_bar_in_a_small_window(cx: &mut TestAppContext) {
    let _serial = serial();
    write_settings(r#""toolbarPlace": "bottom""#);
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    fit(cx, window, 900.0, 560.0);
    assert_tools_between_panes_and_status(cx, window);
}

#[gpui_kit::test]
fn the_bottom_toolbar_sits_below_the_terminal(cx: &mut TestAppContext) {
    let _serial = serial();
    cx.executor().allow_parking();
    write_settings(r#""toolbarPlace": "bottom""#);
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let before = bounds_of(cx, window, "tool-up");
    let row = bounds_of(cx, window, "toolbar-row");
    click(cx, window, "btn-terminal");
    assert!(overlays(cx, &ws).contains(&"terminal"));
    assert_eq!(bounds_of(cx, window, "tool-up"), before);
    assert_eq!(bounds_of(cx, window, "toolbar-row"), row);
    click(cx, window, "btn-terminal");
}

#[gpui_kit::test]
fn the_bottom_buttons_stay_inside_a_small_window_at_the_largest_size(cx: &mut TestAppContext) {
    let _serial = serial();
    for shortcuts in [false, true] {
        write_settings(&format!(
            r#""toolbarPlace": "bottom", "toolbarShortcuts": {shortcuts}"#
        ));
        let (_tmp, a, b) = dirs();
        let (window, _ws) = open(cx, &a, &b);
        send(cx, window, crate::actions::OpenSettings);
        click(cx, window, "settings-size-16");
        click(cx, window, "btn-settings-done");
        fit(cx, window, 900.0, 560.0);
        let status = bounds_of(cx, window, "status-term");
        let mut seen: Vec<Bounds<Pixels>> = Vec::new();
        for name in TOOLS {
            let b = bounds_of(cx, window, name);
            assert_inside(name, b, 900.0, 560.0);
            assert!(b.bottom() <= status.top(), "{name}: {b:?} {status:?}");
            assert!(seen.iter().all(|other| !overlap(*other, b)), "{name}");
            seen.push(b);
        }
        send(cx, window, crate::actions::OpenSettings);
        click(cx, window, "settings-size-14");
    }
}

#[gpui_kit::test]
fn a_column_in_a_short_window_scrolls_to_its_last_button(cx: &mut TestAppContext) {
    let _serial = serial();
    for place in ["left", "right"] {
        write_settings(&format!(r#""toolbarPlace": "{place}""#));
        let (_tmp, a, b) = dirs();
        let (window, _ws) = open(cx, &a, &b);
        fit(cx, window, 900.0, 560.0);
        let column = bounds_of(cx, window, "toolbar-column");
        let status = bounds_of(cx, window, "status-term");
        assert!(column.bottom() <= status.top(), "{column:?} {status:?}");
        assert!(bounds_of(cx, window, "tool-more").bottom() > column.bottom());
        VisualTestContext::from_window(window, cx).simulate_event(ScrollEvent {
            position: column.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-2000.0))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        let more = bounds_of(cx, window, "tool-more");
        assert!(
            more.top() >= column.top() && more.bottom() <= column.bottom(),
            "{more:?} {column:?}"
        );
        click(cx, window, "tool-more");
        assert_inside("menu", bounds_of(cx, window, "menu-box"), 900.0, 560.0);
    }
}

#[gpui_kit::test]
fn the_right_column_sits_right_of_the_preview_panel(cx: &mut TestAppContext) {
    let _serial = serial();
    write_settings(r#""toolbarPlace": "right""#);
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    fit(cx, window, 1800.0, 900.0);
    click(cx, window, "tool-preview-panel");
    let panel = bounds_of(cx, window, "preview-panel");
    let column = bounds_of(cx, window, "toolbar-column");
    assert!(panel.right() <= column.left(), "{panel:?} {column:?}");
    assert_inside("column", column, 1800.0, 900.0);
}

#[gpui_kit::test]
fn every_toolbar_menu_opens_inside_the_window_and_off_its_button(cx: &mut TestAppContext) {
    let _serial = serial();
    for place in ["bottom", "left", "right"] {
        for (width, height) in [(1440.0, 900.0), (1000.0, 800.0)] {
            write_settings(&format!(r#""toolbarPlace": "{place}""#));
            let (_tmp, a, b) = dirs();
            let inner = a.join("inner");
            std::fs::create_dir(&inner).unwrap();
            let (window, ws) = open(cx, &a, &b);
            fit(cx, window, width, height);
            navigate_pane(cx, &ws, 0, inner);
            for name in ["tool-more", "tool-file-types", "tool-back"] {
                let at = bounds_of(cx, window, name).center();
                let button =
                    [MouseButton::Left, MouseButton::Right][(name == "tool-back") as usize];
                let mut v = VisualTestContext::from_window(window, cx);
                v.simulate_mouse_down(at, button, Modifiers::none());
                v.simulate_mouse_up(at, button, Modifiers::none());
                v.run_until_parked();
                let menu = bounds_of(cx, window, "menu-box");
                assert_inside(name, menu, width, height);
                assert!(!menu.contains(&at), "{place} {name}: {menu:?} {at:?}");
                VisualTestContext::from_window(window, cx).simulate_keystrokes("escape");
                assert!(overlays(cx, &ws).is_empty());
            }
        }
    }
}

#[gpui_kit::test]
fn a_type_picked_from_the_bottom_menu_filters_the_files(cx: &mut TestAppContext) {
    let _serial = serial();
    write_settings(r#""toolbarPlace": "bottom""#);
    let (_tmp, a, b) = super::type_chips::mixed();
    let (window, ws) = open(cx, &a, &b);
    click(cx, window, "tool-file-types");
    click(cx, window, "menu-Images");
    assert!(overlays(cx, &ws).is_empty());
    let picked = cx.update(|cx| ws.read(cx).pane_at(0).read(cx).picked_types().to_vec());
    assert_eq!(picked, [oryn_core::file_types::FileType::Images]);
}

#[gpui_kit::test]
fn tooltips_stay_inside_the_window(cx: &mut TestAppContext) {
    let _serial = serial();
    for (place, name) in [
        ("bottom", "tool-more"),
        ("right", "tool-preview-panel"),
        ("left", "tool-back"),
    ] {
        write_settings(&format!(r#""toolbarPlace": "{place}""#));
        let (_tmp, a, b) = dirs();
        let (window, _ws) = open(cx, &a, &b);
        let at = bounds_of(cx, window, name).center();
        for position in [at, point(at.x + px(1.0), at.y)] {
            let mut v = VisualTestContext::from_window(window, cx);
            v.simulate_event(MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: Modifiers::none(),
            });
            v.run_until_parked();
        }
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let tip = bounds_of(cx, window, "tooltip");
        assert_inside(place, tip, 1440.0, 900.0);
    }
}

#[gpui_kit::test]
fn job_cards_leave_the_toolbar_free(cx: &mut TestAppContext) {
    let _serial = serial();
    for (place, bar) in [("bottom", "toolbar-row"), ("right", "toolbar-column")] {
        for (width, height) in [(1440.0, 900.0), (900.0, 560.0)] {
            for shelf in [false, true] {
                write_settings(&format!(
                    r#""toolbarPlace": "{place}", "toolbarShortcuts": true"#
                ));
                let (_tmp, a, b) = dirs();
                tree_of(&a, "tree", &["x.txt", "y.txt"]);
                std::fs::create_dir_all(b.join("tree/y.txt")).unwrap();
                let (window, ws) = open(cx, &a, &b);
                fit(cx, window, width, height);
                if shelf {
                    send(cx, window, crate::actions::ToggleShelf);
                }
                let release_first = crate::workspace::hold_next_job();
                let release_next = crate::workspace::hold_next_job();
                start_copy(cx, window, &ws, "tree");
                start_copy(cx, window, &ws, "notes.txt");
                release_first.send(()).unwrap();
                cx.run_until_parked();
                let bar = bounds_of(cx, window, bar);
                for card in ["job", "job-failed"] {
                    let card = bounds_of(cx, window, card);
                    assert!(!overlap(card, bar), "{place} {shelf}: {card:?} {bar:?}");
                    assert!(card.bottom() <= px(height));
                }
                release_next.send(()).unwrap();
                cx.run_until_parked();
            }
        }
    }
}

#[gpui_kit::test]
fn job_cards_keep_their_place_with_the_toolbar_at_the_top(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let release = crate::workspace::hold_next_job();
    start_copy(cx, window, &ws, "notes.txt");
    let card = bounds_of(cx, window, "job");
    assert_eq!(card.right(), px(1420.0));
    assert_eq!(card.bottom(), px(860.0));
    release.send(()).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn position_is_first_in_its_section_and_the_arrow_keys_step_it(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    send(cx, window, crate::actions::OpenSettings);
    click(cx, window, "section-toolbar");
    let group = bounds_of(cx, window, "toolbar-place-group");
    let shortcuts = bounds_of(cx, window, "settings-toolbar-shortcuts");
    let sync = bounds_of(cx, window, "settings-show-sync");
    assert!(group.bottom() <= shortcuts.top() && shortcuts.bottom() <= sync.top());
    click(cx, window, "settings-toolbar-bottom");
    assert_eq!(focused(cx, window, &ws), Some(1));
    let mut v = VisualTestContext::from_window(window, cx);
    v.simulate_keystrokes("right");
    assert_eq!(saved().toolbar_place, ToolbarPlace::Left);
    v.simulate_keystrokes("right right");
    assert_eq!(saved().toolbar_place, ToolbarPlace::Right);
    v.simulate_keystrokes("left left left left");
    assert_eq!(saved().toolbar_place, ToolbarPlace::Top);
    assert_eq!(focused(cx, window, &ws), Some(0));
}

#[gpui_kit::test]
fn searching_the_settings_finds_the_position(cx: &mut TestAppContext) {
    let _serial = serial();
    for word in ["toolbar", "position", "top", "bottom", "left", "right"] {
        let (_tmp, a, b) = dirs();
        let (window, _ws) = open(cx, &a, &b);
        fit(cx, window, 1440.0, 1800.0);
        send(cx, window, crate::actions::OpenSettings);
        let mut v = VisualTestContext::from_window(window, cx);
        v.simulate_input(word);
        v.run_until_parked();
        assert!(find(cx, window, "toolbar-place-group").is_some(), "{word}");
    }
}

const RENAME: &str = "tool-keys-rename-F2";

#[gpui_kit::test]
fn shortcuts_show_on_the_buttons_only_when_turned_on(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    assert!(find(cx, window, RENAME).is_none());
    pick(cx, window, "settings-toolbar-shortcuts");
    assert!(saved().toolbar_shortcuts);
    for place in ["top", "bottom", "left", "right"] {
        pick(cx, window, leak(format!("settings-toolbar-{place}")));
        for (tool, keys) in [
            ("tool-rename", RENAME),
            ("tool-new-folder", "tool-keys-new-folder-F7"),
            ("tool-delete", "tool-keys-delete-F8"),
            ("tool-up", "tool-keys-up-Backspace"),
        ] {
            let button = bounds_of(cx, window, tool);
            let keys = bounds_of(cx, window, keys);
            assert!(
                keys.left() >= button.left() && keys.right() <= button.right(),
                "{place} {tool}: {keys:?} {button:?}"
            );
            assert!(
                keys.top() >= button.top() && keys.bottom() <= button.bottom(),
                "{place} {tool}: {keys:?} {button:?}"
            );
        }
        if place == "left" || place == "right" {
            let widths = TOOLS.map(|name| bounds_of(cx, window, name).size.width);
            assert!(widths.iter().all(|w| *w == widths[0]), "{widths:?}");
            let column = bounds_of(cx, window, "toolbar-column");
            for name in TOOLS {
                let b = bounds_of(cx, window, name);
                assert!(
                    b.left() >= column.left() && b.right() <= column.right(),
                    "{place} {name}: {b:?} {column:?}"
                );
            }
            let button = bounds_of(cx, window, "tool-rename");
            let keys = bounds_of(cx, window, RENAME);
            assert!(keys.top() > button.center().y, "{keys:?} {button:?}");
        }
    }
    pick(cx, window, "settings-toolbar-shortcuts");
    assert!(find(cx, window, RENAME).is_none());
    assert!(!saved().toolbar_shortcuts);
}

#[gpui_kit::test]
fn a_changed_or_removed_shortcut_shows_on_the_button_at_once(cx: &mut TestAppContext) {
    let _serial = serial();
    write_settings(r#""toolbarPlace": "bottom", "toolbarShortcuts": true"#);
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    bounds_of(cx, window, RENAME);
    send(cx, window, crate::actions::OpenSettings);
    let mut v = VisualTestContext::from_window(window, cx);
    v.simulate_input("Rename");
    v.run_until_parked();
    click(cx, window, "keys-oryn::RenameItem");
    VisualTestContext::from_window(window, cx).simulate_keystrokes("f12");
    cx.run_until_parked();
    assert!(find(cx, window, RENAME).is_none());
    bounds_of(cx, window, "tool-keys-rename-F12");
    cx.update(|cx| {
        crate::keys::change(cx, |s| {
            s.insert("oryn::RenameItem".into(), Vec::new());
        })
    });
    cx.run_until_parked();
    assert!(find(cx, window, "tool-keys-rename-F12").is_none());
    assert_eq!(
        bounds_of(cx, window, "tool-rename").size,
        size(px(32.0), px(32.0))
    );
}

#[gpui_kit::test]
fn shortcuts_move_the_toolbar_to_its_own_row_before_the_tabs_get_squeezed(cx: &mut TestAppContext) {
    let _serial = serial();
    write_settings(r#""toolbarShortcuts": true"#);
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    let settings = bounds_of(cx, window, "btn-settings");
    assert!(bounds_of(cx, window, "tool-up").top() > settings.bottom());
    let natural = bounds_of(cx, window, "tab-0").size.width;
    let mut inline = 0;
    for width in (1200..2600).step_by(50) {
        fit(cx, window, width as f32, 900.0);
        let settings = bounds_of(cx, window, "btn-settings");
        assert!(settings.right() <= px(width as f32), "{width}");
        let more = bounds_of(cx, window, "tool-more");
        if more.center().y == settings.center().y {
            inline += 1;
            let tab = bounds_of(cx, window, "tab-0");
            assert!(more.right() < tab.left(), "{width}: {more:?} {tab:?}");
            assert_eq!(tab.size.width, natural, "{width}: {tab:?}");
        }
    }
    assert!(inline > 0);
}
