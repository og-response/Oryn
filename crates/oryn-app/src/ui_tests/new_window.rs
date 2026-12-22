use super::*;
use crate::opener::new_window_app;

#[test]
fn the_new_window_is_looked_for_in_the_bundle_of_the_program() {
    let tmp = tempfile::tempdir().unwrap();
    let contents = tmp.path().join("Oryn.app/Contents");
    let exe = contents.join("MacOS/oryn");
    assert_eq!(new_window_app(&exe), None);
    let app = contents.join("Applications/Oryn Window.app");
    std::fs::create_dir_all(&app).unwrap();
    assert_eq!(new_window_app(&exe), Some(app));
}

#[gpui_kit::test]
fn without_the_new_window_the_command_says_so_and_starts_nothing(cx: &mut TestAppContext) {
    let _serial = serial();
    let (_tmp, a, b) = dirs();
    let (window, ws) = open(cx, &a, &b);
    send(cx, window, crate::actions::OpenNewWindow);
    assert!(launched().is_empty());
    assert_eq!(
        cx.update(|cx| ws.read(cx).status_text(cx)),
        "This copy of Oryn has no new window in it."
    );
}
