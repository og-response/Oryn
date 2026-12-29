use super::*;
use oryn_core::ui::arrange::ViewMode;

fn look_view(cx: &mut TestAppContext, window: AnyWindowHandle, view: &'static str) {
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1440.0), px(1800.0)));
    send(cx, window, crate::actions::OpenSettings);
    click(cx, window, "section-files");
    click(cx, window, view);
}

fn three_folders() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let (tmp, a, b) = dirs();
    let c = tmp.path().join("c");
    std::fs::create_dir_all(&c).unwrap();
    (tmp, a, b, c)
}

#[gpui_kit::test]
fn the_look_view_sets_every_pane(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, _c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    settle(cx, &ws, 1);
    look_view(cx, window, "view-grid");
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
    assert_eq!(folder_view(cx, &ws, 1), ViewMode::Grid);
}

#[gpui_kit::test]
fn the_look_view_highlight_follows_the_pick(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, _c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    look_view(cx, window, "view-grid");
    assert_eq!(
        cx.update(|cx| ws.read(cx).settings_view_for_test()),
        ViewMode::Grid
    );
}

#[gpui_kit::test]
fn a_new_tab_uses_the_look_view(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    look_view(cx, window, "view-grid");
    send(cx, window, crate::actions::NewTab);
    navigate_pane(cx, &ws, 0, c.clone());
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
}

#[gpui_kit::test]
fn the_look_view_is_kept_after_a_restart(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    look_view(cx, window, "view-columns");
    let (_window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    navigate_pane(cx, &ws, 0, c.clone());
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Columns);
    let saved = std::fs::read_to_string(data_dir().join("settings.json")).unwrap();
    assert!(saved.contains(r#""folderView": "columns""#), "{saved}");
}

#[gpui_kit::test]
fn the_look_view_waits_for_flat_view_to_end(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    std::fs::create_dir_all(a.join("sub")).unwrap();
    std::fs::write(a.join("sub/inner.txt"), "i").unwrap();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    run_command(cx, window, "Flat View");
    cx.run_until_parked();
    let shown = |cx: &mut TestAppContext| (folder_view(cx, &ws, 0), row_names(cx, &ws));
    let (view, rows) = shown(cx);
    assert_eq!(view, ViewMode::List);
    look_view(cx, window, "view-columns");
    cx.run_until_parked();
    assert_eq!(shown(cx), (ViewMode::List, rows.clone()));
    run_command(cx, window, "Flat View");
    settle(cx, &ws, 0);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Columns);
}

#[gpui_kit::test]
fn the_first_start_shows_every_folder_as_a_grid(cx: &mut TestAppContext) {
    let _serial = serial();
    std::fs::remove_file(data_dir().join("settings.json")).unwrap();
    let (_tmp, a, b, c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    settle(cx, &ws, 1);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
    assert_eq!(folder_view(cx, &ws, 1), ViewMode::Grid);
    navigate_pane(cx, &ws, 0, c.clone());
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
    send(cx, window, crate::actions::NewTab);
    settle(cx, &ws, 0);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
}

#[gpui_kit::test]
fn a_picked_view_stays_in_every_folder_pane_and_tab_and_after_a_restart(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    settle(cx, &ws, 1);
    for (button, view) in [
        ("tool-view-grid", ViewMode::Grid),
        ("tool-view-columns", ViewMode::Columns),
        ("tool-view-list", ViewMode::List),
        ("tool-view-grid", ViewMode::Grid),
    ] {
        click(cx, window, button);
        assert_eq!(folder_view(cx, &ws, 1), view);
        for folder in [&c, &b, &a] {
            navigate_pane(cx, &ws, 0, folder.clone());
            assert_eq!(folder_view(cx, &ws, 0), view, "{}", folder.display());
        }
    }
    send(cx, window, crate::actions::NewTab);
    settle(cx, &ws, 0);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
    let (_window, ws) = open(cx, &c, &b);
    settle(cx, &ws, 0);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
}

#[gpui_kit::test]
fn a_view_saved_for_one_folder_by_an_older_version_is_ignored(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, c) = three_folders();
    let old = serde_json::json!([{
        "path": c,
        "view": "columns",
        "order": {"field": "date", "ascending": false},
        "icon": 128
    }]);
    std::fs::write(data_dir().join("folder_views.json"), old.to_string()).unwrap();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    send(cx, window, crate::actions::ViewGrid);
    navigate_pane(cx, &ws, 0, c.clone());
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
    assert_eq!(folder_order(cx, &ws, 0).field, SortField::Date);
}

#[gpui_kit::test]
fn a_view_picked_in_flat_view_stays_when_it_ends(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b, _c) = three_folders();
    let (window, ws) = open(cx, &a, &b);
    settle(cx, &ws, 0);
    run_command(cx, window, "Flat View");
    send(cx, window, crate::actions::ViewGrid);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
    run_command(cx, window, "Flat View");
    settle(cx, &ws, 0);
    assert_eq!(folder_view(cx, &ws, 0), ViewMode::Grid);
}
