use super::*;
use crate::actions::{
    CancelPrompt, ConfirmPrompt, CopyToOther, MoveToOther, OpenSettings, TogglePanes,
};

const BUTTONS: [&str; 2] = ["tool-copy-to-other", "tool-move-to-other"];

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[gpui_kit::test]
fn the_copy_button_puts_the_file_in_the_other_pane_and_keeps_the_original(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    cursor_to(cx, &ws, "notes.txt");
    click(cx, window, "tool-copy-to-other");
    assert_eq!(dialog_kind_of(cx, &ws), Some("transfer"));
    send(cx, window, ConfirmPrompt);
    assert_eq!(
        std::fs::read_to_string(b.join("notes.txt")).unwrap(),
        "hello"
    );
    assert_eq!(
        std::fs::read_to_string(a.join("notes.txt")).unwrap(),
        "hello"
    );
}

#[gpui_kit::test]
fn the_move_button_puts_the_file_in_the_other_pane_and_removes_the_original(
    cx: &mut TestAppContext,
) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    cursor_to(cx, &ws, "notes.txt");
    click(cx, window, "tool-move-to-other");
    assert_eq!(dialog_kind_of(cx, &ws), Some("transfer"));
    send(cx, window, ConfirmPrompt);
    assert_eq!(
        std::fs::read_to_string(b.join("notes.txt")).unwrap(),
        "hello"
    );
    assert!(!a.join("notes.txt").exists());
}

#[gpui_kit::test]
fn with_nothing_selected_the_buttons_ask_for_a_file(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    for button in BUTTONS {
        let (window, ws) = open(cx, &a, &b);
        cx.update(|cx| {
            let pane = ws.read(cx).pane_at(0);
            pane.update(cx, |p, _| p.cursor = None);
        });
        click(cx, window, button);
        assert_eq!(dialog_kind_of(cx, &ws), None, "{button}");
        assert_eq!(
            notice_of(cx, &ws, 0).as_deref(),
            Some("Select a file or folder first."),
            "{button}"
        );
    }
    assert_eq!(names(&a), ["notes.txt"]);
    assert!(names(&b).is_empty());
}

#[gpui_kit::test]
fn with_one_pane_a_click_changes_no_files_and_the_shortcuts_still_ask(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    send(cx, window, TogglePanes);
    cursor_to(cx, &ws, "notes.txt");
    for button in BUTTONS {
        click(cx, window, button);
        assert_eq!(dialog_kind_of(cx, &ws), None, "{button}");
        send(cx, window, ConfirmPrompt);
        assert_eq!(names(&a), ["notes.txt"], "{button}");
        assert!(names(&b).is_empty(), "{button}");
    }
    send(cx, window, CopyToOther);
    assert_eq!(dialog_kind_of(cx, &ws), Some("transfer"));
    send(cx, window, CancelPrompt);
    send(cx, window, MoveToOther);
    assert_eq!(dialog_kind_of(cx, &ws), Some("transfer"));
}

#[gpui_kit::test]
fn every_toolbar_button_fits_a_small_window_at_the_largest_size(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, _ws) = open(cx, &a, &b);
    send(cx, window, OpenSettings);
    click(cx, window, "settings-size-16");
    click(cx, window, "btn-settings-done");
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    for name in [
        "tool-back",
        "tool-forward",
        "tool-up",
        "tool-new-file",
        "tool-new-folder",
        "tool-rename",
        "tool-duplicate",
        "tool-delete",
        "tool-preview",
        "tool-copy-to-other",
        "tool-move-to-other",
        "tool-view-list",
        "tool-view-grid",
        "tool-view-columns",
        "tool-file-types",
        "tool-preview-panel",
        "tool-more",
    ] {
        let button = bounds_of(cx, window, name);
        assert!(
            button.left() >= px(0.0)
                && button.top() >= px(0.0)
                && button.right() <= px(900.0)
                && button.bottom() <= px(560.0),
            "{name}: {button:?}"
        );
    }
}

#[gpui_kit::test]
fn both_of_two_tabs_take_a_click_at_every_width_with_window_buttons(cx: &mut TestAppContext) {
    let _serial = serial();
    let (tmp, window, ws, _chrome) = with_chrome(cx);
    let folder = tmp.path().join("a long name");
    std::fs::create_dir_all(&folder).unwrap();
    navigate_pane(cx, &ws, 0, folder);
    send(cx, window, crate::actions::NewTab);
    for width in (1300..=1700).step_by(20) {
        VisualTestContext::from_window(window, cx)
            .simulate_resize(size(px(width as f32), px(900.0)));
        cx.run_until_parked();
        for (ix, tab) in ["tab-0", "tab-1"].into_iter().enumerate() {
            click(cx, window, tab);
            assert_eq!(
                cx.update(|cx| ws.read(cx).tab_index(0)),
                ix,
                "{tab} at {width}"
            );
        }
    }
}
