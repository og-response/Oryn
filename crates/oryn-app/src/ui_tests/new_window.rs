use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::actions::OpenNewWindow;
use crate::workspace::{AskToQuit, NextWindow};

#[derive(Default)]
struct FakeWindow {
    opened: RefCell<Vec<PathBuf>>,
    quit: RefCell<Option<AskToQuit>>,
    trouble: Option<&'static str>,
    unfinished: usize,
}

impl NextWindow for FakeWindow {
    fn open(&self, folder: &Path, quit: AskToQuit) -> Result<(), String> {
        self.opened.borrow_mut().push(folder.to_path_buf());
        self.quit.replace(Some(quit));
        self.trouble.map_or(Ok(()), |why| Err(why.into()))
    }

    fn unfinished(&self) -> usize {
        self.unfinished
    }
}

fn with_window(
    cx: &mut TestAppContext,
    ws: &Entity<Workspace>,
    window: FakeWindow,
) -> Rc<FakeWindow> {
    let window = Rc::new(window);
    let next = window.clone();
    cx.update(|cx| ws.update(cx, |w, _| w.next_window = next));
    window
}

fn quit_from(cx: &mut TestAppContext, next: &FakeWindow) {
    next.quit.borrow().as_ref().expect("a way to quit")();
    cx.run_until_parked();
}

fn quit_asked(cx: &mut TestAppContext, ws: &Entity<Workspace>) -> bool {
    cx.update(|cx| ws.read(cx).quit_for_test())
}

#[gpui_kit::test]
fn the_new_window_opens_the_folder_inside_this_program(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let next = with_window(cx, &ws, FakeWindow::default());
    send(cx, window, OpenNewWindow);
    assert_eq!(*next.opened.borrow(), [a]);
    assert!(launched().is_empty());
    assert!(!quit_asked(cx, &ws));
}

#[gpui_kit::test]
fn a_new_window_that_does_not_open_says_why(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let broken = FakeWindow {
        trouble: Some("No Metal here."),
        ..FakeWindow::default()
    };
    with_window(cx, &ws, broken);
    send(cx, window, OpenNewWindow);
    assert_eq!(
        cx.update(|cx| ws.read(cx).status_text(cx)),
        "No Metal here."
    );
}

#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn a_system_without_the_new_window_says_so(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    send(cx, window, OpenNewWindow);
    assert_eq!(
        cx.update(|cx| ws.read(cx).status_text(cx)),
        "The new window is only on macOS for now."
    );
}

#[gpui_kit::test]
fn quit_in_the_new_window_quits_the_whole_program(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let next = with_window(cx, &ws, FakeWindow::default());
    send(cx, window, OpenNewWindow);
    quit_from(cx, &next);
    assert!(quit_asked(cx, &ws));
}

#[gpui_kit::test]
fn quit_in_the_new_window_asks_first_while_files_are_copied(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let next = with_window(cx, &ws, FakeWindow::default());
    send(cx, window, OpenNewWindow);
    let gate = crate::workspace::hold_next_job();
    start_copy(cx, window, &ws, "notes.txt");
    quit_from(cx, &next);
    assert!(!quit_asked(cx, &ws));
    assert_eq!(cx.update(|cx| ws.read(cx).dialog_kind()), Some("quit"));
    gate.send(()).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn quit_asks_first_while_the_new_window_works_with_files(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let busy = FakeWindow {
        unfinished: 2,
        ..FakeWindow::default()
    };
    with_window(cx, &ws, busy);
    send(cx, window, crate::actions::Quit);
    assert!(!quit_asked(cx, &ws));
    assert_eq!(cx.update(|cx| ws.read(cx).quit_jobs_for_test()), Some(2));
    cx.update_window(window, |_, window, cx| {
        ws.update(cx, |w, cx| w.quit_anyway(cx));
        window.refresh();
    })
    .unwrap();
    assert!(quit_asked(cx, &ws));
}

#[gpui_kit::test]
fn quit_in_the_new_window_works_after_the_first_window_closed(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let next = with_window(cx, &ws, FakeWindow::default());
    send(cx, window, OpenNewWindow);
    cx.update_window(window, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    quit_from(cx, &next);
    assert!(!quit_asked(cx, &ws));
}

#[gpui_kit::test]
fn quit_still_asks_after_the_first_window_closed(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    let busy = FakeWindow {
        unfinished: 1,
        ..FakeWindow::default()
    };
    let next = with_window(cx, &ws, busy);
    send(cx, window, OpenNewWindow);
    cx.update_window(window, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    for _ in 0..2 {
        quit_from(cx, &next);
        let windows = cx.windows();
        assert_eq!(windows.len(), 1);
        let dialog = cx
            .update_window(windows[0], |root, _, cx| {
                let root = root.downcast::<gpui_kit::base::Root>().unwrap();
                let ws = root.read(cx).view().clone();
                let ws = ws.downcast::<Workspace>().unwrap();
                ws.read(cx).dialog_kind()
            })
            .unwrap();
        assert_eq!(dialog, Some("quit"));
    }
}
