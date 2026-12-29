use super::*;
use gpui_kit::NavigationDirection;

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, sel: &'static str) -> bool {
    frame(cx, window);
    VisualTestContext::from_window(window, cx)
        .debug_bounds(sel)
        .is_some()
}

fn active(cx: &mut TestAppContext, ws: &Entity<Workspace>) -> usize {
    cx.update(|cx| ws.read(cx).active_for_test())
}

fn switch_in_settings(cx: &mut TestAppContext, window: AnyWindowHandle) {
    send(cx, window, crate::actions::OpenSettings);
    click(cx, window, "section-window");
    click(cx, window, "settings-path-bars");
    send(cx, window, crate::actions::CancelPrompt);
}

fn type_path(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    ws: &Entity<Workspace>,
    path: &Path,
) {
    cx.update_window(window, |_, w, cx| {
        ws.update(cx, |ws, cx| {
            ws.set_dialog_value(path.to_str().unwrap(), w, cx)
        })
    })
    .unwrap();
}

fn last_crumb(cx: &mut TestAppContext, window: AnyWindowHandle, prefix: &str) -> usize {
    (0..64)
        .take_while(|i| shown(cx, window, leak(format!("{prefix}crumb-{i}"))))
        .count()
        .checked_sub(1)
        .expect("a crumb")
}

fn open_with_bars(
    cx: &mut TestAppContext,
    left: &Path,
    right: &Path,
) -> (AnyWindowHandle, Entity<Workspace>) {
    let (window, ws) = open(cx, left, right);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1440.0), px(1800.0)));
    switch_in_settings(cx, window);
    (window, ws)
}

#[gpui_kit::test]
fn the_setting_swaps_the_shared_bar_for_one_in_each_pane(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1440.0), px(1800.0)));
    assert!(shown(cx, window, "path-edit"));
    assert!(!shown(cx, window, "pane-1-path-edit"));

    switch_in_settings(cx, window);
    let saved = oryn_core::settings::Settings::load_from(&data_dir().join("settings.json"));
    assert!(saved.path_bar_per_pane);
    assert!(!shown(cx, window, "path-edit"));
    let left = bounds_of(cx, window, "pane-0-path-edit");
    let right = bounds_of(cx, window, "pane-1-path-edit");
    assert_eq!(left.top(), right.top());
    assert!(left.right() < right.left());

    send(cx, window, crate::actions::TogglePanes);
    assert!(shown(cx, window, "path-edit"));
    assert!(!shown(cx, window, "pane-0-path-edit"));
}

#[gpui_kit::test]
fn one_click_on_the_other_path_moves_that_pane_and_makes_it_active(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let deep = b.join("sub");
    std::fs::create_dir_all(&deep).unwrap();
    let (window, ws) = open_with_bars(cx, &a, &deep);
    assert_eq!(active(cx, &ws), 0);

    let last = last_crumb(cx, window, "pane-1-");
    click(cx, window, leak(format!("pane-1-crumb-{}", last - 1)));
    settle(cx, &ws, 1);
    assert_eq!(pane_path(cx, &ws, 1), b);
    assert_eq!(pane_path(cx, &ws, 0), a);
    assert_eq!(active(cx, &ws), 1);
}

#[gpui_kit::test]
fn the_pencil_opens_the_path_of_its_own_pane(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let sub = b.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let (window, ws) = open_with_bars(cx, &a, &b);
    click(cx, window, "pane-1-path-edit");
    assert_eq!(dialog_kind_of(cx, &ws), Some("goto"));
    type_path(cx, window, &ws, &sub);
    keys(cx, window, "enter");
    settle(cx, &ws, 1);
    assert_eq!(dialog_kind_of(cx, &ws), None);
    assert_eq!(active(cx, &ws), 1);
    assert_eq!(pane_path(cx, &ws, 1), sub);
    assert_eq!(pane_path(cx, &ws, 0), a);
}

#[gpui_kit::test]
fn a_folder_that_opens_late_in_the_other_pane_does_not_take_the_typed_path(
    cx: &mut TestAppContext,
) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (late, sub) = (a.join("late"), b.join("sub"));
    std::fs::create_dir_all(&late).unwrap();
    std::fs::create_dir_all(&sub).unwrap();
    let (window, ws) = open_with_bars(cx, &a, &b);
    click(cx, window, "pane-1-path-edit");
    navigate_pane(cx, &ws, 0, late.clone());
    assert_eq!(active(cx, &ws), 0);
    assert_eq!(dialog_kind_of(cx, &ws), Some("goto"));
    type_path(cx, window, &ws, &sub);
    keys(cx, window, "enter");
    settle(cx, &ws, 1);
    assert_eq!(pane_path(cx, &ws, 1), sub);
    assert_eq!(pane_path(cx, &ws, 0), late);
    assert_eq!(active(cx, &ws), 1);
}

#[gpui_kit::test]
fn hiding_the_right_pane_closes_its_path_dialog_and_keeps_the_left_one(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open_with_bars(cx, &a, &b);
    click(cx, window, "pane-1-path-edit");
    assert_eq!(dialog_kind_of(cx, &ws), Some("goto"));
    send(cx, window, crate::actions::TogglePanes);
    assert_eq!(dialog_kind_of(cx, &ws), None);
    assert_eq!(active(cx, &ws), 0);
    assert_eq!(pane_path(cx, &ws, 0), a);

    send(cx, window, crate::actions::TogglePanes);
    click(cx, window, "pane-0-path-edit");
    send(cx, window, crate::actions::TogglePanes);
    assert_eq!(dialog_kind_of(cx, &ws), Some("goto"));
}

#[gpui_kit::test]
fn swapping_the_panes_closes_the_path_dialog_so_no_other_pane_moves(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let sub = b.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let (window, ws) = open_with_bars(cx, &a, &b);
    for pencil in ["pane-1-path-edit", "pane-0-path-edit"] {
        let (left, right) = (pane_path(cx, &ws, 0), pane_path(cx, &ws, 1));
        click(cx, window, pencil);
        assert_eq!(dialog_kind_of(cx, &ws), Some("goto"));
        type_path(cx, window, &ws, &sub);
        send(cx, window, crate::actions::SwapPanes);
        assert_eq!(dialog_kind_of(cx, &ws), None, "{pencil}");
        assert_eq!(pane_path(cx, &ws, 0), right, "{pencil}");
        assert_eq!(pane_path(cx, &ws, 1), left, "{pencil}");
    }
}

#[gpui_kit::test]
fn a_mouse_back_button_over_a_path_steps_that_pane(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    std::fs::create_dir_all(b.join("sub")).unwrap();
    let (window, ws) = open_with_bars(cx, &a, &b);
    navigate_pane(cx, &ws, 1, b.join("sub"));
    send(cx, window, crate::actions::SwitchPane);
    let at = bounds_of(cx, window, "pane-1-path-edit").center();
    VisualTestContext::from_window(window, cx).simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Navigate(NavigationDirection::Back),
        click_count: 1,
        first_mouse: false,
    });
    settle(cx, &ws, 1);
    assert_eq!(pane_path(cx, &ws, 1), b);
    assert_eq!(pane_path(cx, &ws, 0), a);
}

#[gpui_kit::test]
fn a_long_path_keeps_its_last_folder_inside_a_narrow_pane(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let deep = a.join("a-rather-long-folder/another-long-folder/three");
    std::fs::create_dir_all(&deep).unwrap();
    let (window, _ws) = open_with_bars(cx, &deep, &b);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.0), px(560.0)));
    let last = last_crumb(cx, window, "pane-0-");
    let crumb = bounds_of(cx, window, leak(format!("pane-0-crumb-{last}")));
    let pencil = bounds_of(cx, window, "pane-0-path-edit");
    let other = bounds_of(cx, window, "pane-1-path-edit");
    assert!(crumb.right() <= pencil.left(), "{crumb:?} {pencil:?}");
    assert!(pencil.right() < other.left(), "{pencil:?} {other:?}");
}

#[gpui_kit::test]
fn the_search_field_stands_next_to_the_tools_and_no_empty_row_is_left(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open_with_bars(cx, &a, &b);
    for (width, height) in [(1800.0, 900.0), (1440.0, 900.0), (1280.0, 800.0)] {
        VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        let search = bounds_of(cx, window, "search-field");
        let more = bounds_of(cx, window, "tool-more");
        let path = bounds_of(cx, window, "pane-0-path-edit");
        assert_eq!(search.center().y, more.center().y, "{width}");
        assert!(more.right() < search.left(), "{width}: {more:?} {search:?}");
        assert!(search.right() <= px(width), "{width}: {search:?}");
        assert!(path.top() - search.bottom() < px(30.0), "{width}: {path:?}");
    }

    VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    let search = bounds_of(cx, window, "search-field");
    let up = bounds_of(cx, window, "tool-up");
    let more = bounds_of(cx, window, "tool-more");
    assert!(more.right() <= px(900.0), "{more:?}");
    assert!(search.right() <= px(900.0), "{search:?}");
    assert!(search.top() > up.bottom(), "{search:?} {up:?}");
    assert!(search.size.width > px(400.0), "{search:?}");
}

#[gpui_kit::test]
fn the_search_field_stays_wherever_the_toolbar_sits(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open_with_bars(cx, &a, &b);
    for place in ["top", "bottom", "left", "right"] {
        send(cx, window, crate::actions::OpenSettings);
        click(cx, window, "section-toolbar");
        click(cx, window, leak(format!("settings-toolbar-{place}")));
        click(cx, window, "btn-settings-done");
        for (width, height) in [(1800.0, 900.0), (1440.0, 900.0), (900.0, 560.0)] {
            VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(height)));
            cx.run_until_parked();
            let search = bounds_of(cx, window, "search-field");
            let path = bounds_of(cx, window, "pane-0-path-edit");
            let tab = bounds_of(cx, window, "tab-0");
            assert!(search.right() <= px(width), "{place} {width}: {search:?}");
            assert!(
                search.bottom() < path.top(),
                "{place} {width}: {search:?} {path:?}"
            );
            assert!(
                search.right() < tab.left() || search.top() > tab.bottom(),
                "{place} {width}: {search:?} {tab:?}"
            );
            assert!(shown(cx, window, "tool-up"), "{place} {width}");
        }
    }
}
