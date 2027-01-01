//! The dialog that asks where files are copied or moved to.

use std::path::PathBuf;

use organza::{AccessValue, EditCommand, Event, PointerButton, Role, size};
use oryn_ui::{Mode, Selected, Settings, Work};

use crate::archives::in_archive;
use crate::stage::{COMMAND, Stage};

const CHECK: &str = "Compare the copies with the originals";
const LOOKING: &str = "Looking for the folder…";

/// The window with b.txt selected and the dialog open that `key` brings.
fn asked(key: &str) -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.key(key);
    stage
}

fn dialog(stage: &Stage) -> Option<String> {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.role == Role::Dialog).map(|n| n.label)
}

/// The path in the field of the dialog.
pub fn path(stage: &Stage) -> String {
    let field = stage.node(Role::TextField, "Folder").expect("the field");
    match field.value {
        AccessValue::Text(path) => path,
        value => panic!("no text: {value:?}"),
    }
}

/// Types a path in place of the one that is there.
fn retype(stage: &mut Stage, path: &str) {
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text(path);
}

/// The ticket and the path of the folder that the host is to look for.
fn looks(stage: &mut Stage) -> (u32, String) {
    match stage.window.next_work() {
        Some(Work::FindFolder {
            ticket,
            path,
            opens: false,
        }) => (ticket, path),
        work => panic!("it does not look: {work:?}"),
    }
}

/// Presses the button for the dialog of the system, and returns the ticket.
fn choose(stage: &mut Stage, right: (&str, &str, &str)) -> u32 {
    stage.click("Choose…");
    let Some(Work::ChooseFolder {
        ticket,
        title,
        button,
        start,
    }) = stage.window.next_work()
    else {
        panic!("it does not ask the system");
    };
    assert_eq!((&title[..], &button[..], &start.to_string()[..]), right);
    ticket
}

fn answer(stage: &mut Stage, ticket: u32, to: Result<&str, &str>) {
    let to = to.map(|to| PathBuf::from(to).into()).map_err(Into::into);
    stage.window.found(&mut stage.ui, ticket, to);
    stage.settle();
}

fn send(names: &[&str], moves: bool, to: &str) -> Option<Work> {
    Some(Work::Send {
        files: Selected {
            folder: "/home".into(),
            names: names.iter().map(|name| name.to_string()).collect(),
        },
        moves,
        to: to.into(),
        checks: None,
    })
}

#[test]
fn files_go_to_the_folder_in_the_field_once_it_is_found() {
    for (key, verb, moves) in [("f5", "Copy", false), ("f6", "Move", true)] {
        for by_key in [true, false] {
            let mut stage = asked(key);
            let title = format!("{verb} 1 item to");
            assert_eq!(dialog(&stage), Some(title.clone()));
            assert!(stage.node(Role::Heading, &title).is_some());
            assert_eq!(path(&stage), "/home");
            let field = stage.node(Role::TextField, "Folder").expect("it").id;
            assert_eq!(stage.ui.focused(), Some(field));
            assert_eq!(stage.ui.input_selection(field), Some(0..5));
            assert_eq!(stage.window.next_work(), None, "it asks first");

            stage.type_text("/home/Work");
            if by_key {
                stage.key("enter");
            } else {
                stage.click(verb);
            }
            let (ticket, path) = looks(&mut stage);
            assert_eq!(path, "/home/Work");
            assert!(dialog(&stage).is_some() && stage.has_text(LOOKING));
            assert_eq!(stage.window.next_work(), None, "it is not found yet");
            answer(&mut stage, ticket, Ok("/home/Work"));
            assert_eq!(dialog(&stage), None);
            let work = send(&["b.txt"], moves, "/home/Work");
            assert_eq!(stage.window.next_work(), work);
            assert_eq!(stage.window.next_work(), None);
            stage.key("down");
            assert_eq!(stage.selected(), ["c.pdf"], "the files have the keys");
        }
    }
}

#[test]
fn the_menu_opens_the_dialog_too() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    for (item, title) in [
        ("Copy to…", "Copy 1 item to"),
        ("Move to…", "Move 1 item to"),
    ] {
        let at = stage.middle("b.txt");
        stage.press_with(PointerButton::Secondary, at);
        let item = stage.node(Role::MenuItem, item).expect("the item");
        stage.click_at(item.bounds.center());
        assert_eq!(dialog(&stage).as_deref(), Some(title));
        let field = stage.node(Role::TextField, "Folder").expect("it").id;
        assert_eq!(stage.ui.focused(), Some(field));
        stage.key("escape");
    }
}

#[test]
fn a_folder_that_is_not_found_leaves_the_dialog_as_it_is() {
    let mut stage = asked("f5");
    retype(&mut stage, "/home/Wrok");
    stage.click("Copy");
    let (ticket, _) = looks(&mut stage);
    let why = "There is no such folder.";
    answer(&mut stage, ticket, Err(why));
    assert!(stage.has_text(why) && !stage.has_text(LOOKING));
    assert_eq!(path(&stage), "/home/Wrok");
    assert_eq!(stage.window.next_work(), None);
    let field = stage.node(Role::TextField, "Folder").expect("it").id;
    assert_eq!(stage.ui.focused(), Some(field), "to put it right");

    retype(&mut stage, "/home/Work");
    assert!(!stage.has_text(why), "it was said of another path");
    stage.key("enter");
    let (ticket, path) = looks(&mut stage);
    assert_eq!(path, "/home/Work");
    answer(&mut stage, ticket, Ok("/home/Work"));
    let work = send(&["b.txt"], false, "/home/Work");
    assert_eq!(stage.window.next_work(), work);
}

#[test]
fn the_keyboard_is_in_the_field_while_the_host_looks_and_after_it_found_none() {
    let mut stage = asked("f5");
    let field = stage.ui.focused();
    stage.click("Copy");
    assert_eq!(stage.ui.focused(), field, "the button is off");
    let (ticket, _) = looks(&mut stage);
    stage.key("tab");
    assert_ne!(stage.ui.focused(), field);
    answer(&mut stage, ticket, Err("There is no such folder."));
    assert_eq!(stage.ui.focused(), field);
}

#[test]
fn a_question_of_the_host_comes_after_the_dialog() {
    let mut stage = asked("f5");
    stage.window.ask(&mut stage.ui, crate::work::clashes());
    stage.key("enter");
    let (ticket, _) = looks(&mut stage);
    assert_eq!(dialog(&stage).as_deref(), Some("Copy 1 item to"));
    answer(&mut stage, ticket, Ok("/home/Work"));
    let work = send(&["b.txt"], false, "/home/Work");
    assert_eq!(stage.window.next_work(), work);
    let question = "Files with the same name";
    assert_eq!(dialog(&stage).as_deref(), Some(question));
    stage.key("escape");
    assert_eq!(stage.window.next_work(), Some(Work::Settle(None)));
    assert_eq!(dialog(&stage), None);
}

#[test]
fn a_late_answer_does_nothing() {
    // The dialog was cancelled, and so it was right before the answer.
    let mut stage = asked("f5");
    for no in ["escape", "Cancel"] {
        stage.key("enter");
        let (ticket, _) = looks(&mut stage);
        if no == "escape" {
            stage.key(no);
        } else {
            let pos = stage.middle(no);
            stage.press(pos);
            stage.ui.dispatch(Event::MouseUp { pos });
        }
        answer(&mut stage, ticket, Ok("/home"));
        assert_eq!(dialog(&stage), None, "after {no}");
        assert_eq!(stage.window.next_work(), None, "after {no}");

        // Another dialog is open by then.
        stage.key("f6");
        for to in [Ok("/home"), Err("No")] {
            answer(&mut stage, ticket, to);
            assert_eq!(dialog(&stage).as_deref(), Some("Move 1 item to"));
            assert!(!stage.has_text("No"));
            assert_eq!(stage.window.next_work(), None);
        }
    }

    // Another path is in the field, also one that was typed right before.
    for settles in [true, false] {
        stage.key("enter");
        let (ticket, _) = looks(&mut stage);
        stage.ui.edit(EditCommand::Insert("/home/Wo".into()));
        if settles {
            stage.settle();
            assert!(!stage.has_text(LOOKING) && stage.button("Move").can_press);
        }
        answer(&mut stage, ticket, Ok("/home"));
        assert!(dialog(&stage).is_some());
        assert_eq!(stage.window.next_work(), None);
    }
}

#[test]
fn enter_pressed_twice_starts_one_copy() {
    let mut stage = asked("f5");
    stage.ui.edit(EditCommand::Enter);
    stage.ui.edit(EditCommand::Enter);
    stage.settle();
    let (ticket, _) = looks(&mut stage);
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None, "it looks already");
    assert!(!stage.button("Copy").can_press);
    stage.ui.edit(EditCommand::Enter);
    answer(&mut stage, ticket, Ok("/home"));
    let work = send(&["b.txt"], false, "/home");
    assert_eq!(stage.window.next_work(), work);
    answer(&mut stage, ticket, Ok("/home"));
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_dialog_of_the_system_starts_the_copy_or_leaves_the_path_as_it_was() {
    for (key, title, verb, moves) in [
        ("f5", "Copy 1 item to", "Copy", false),
        ("f6", "Move 1 item to", "Move", true),
    ] {
        let mut stage = asked(key);
        retype(&mut stage, "/home/Wo");
        let ticket = choose(&mut stage, (title, verb, "/home"));
        stage.click("Choose…");
        assert_eq!(stage.window.next_work(), None, "it is open");
        answer(&mut stage, ticket, Err(""));
        assert_eq!(dialog(&stage).as_deref(), Some(title));
        assert_eq!(path(&stage), "/home/Wo");
        assert_eq!(stage.window.next_work(), None);
        stage.type_text("rk");
        assert_eq!(path(&stage), "/home/Work", "the field has the keys");

        let ticket = choose(&mut stage, (title, verb, "/home"));
        answer(&mut stage, ticket, Ok("/far"));
        assert_eq!(dialog(&stage), None);
        let work = send(&["b.txt"], moves, "/far");
        assert_eq!(stage.window.next_work(), work);
    }
}

#[test]
fn what_the_system_says_after_the_dialog_is_gone_does_nothing() {
    let mut stage = asked("f5");
    let ticket = choose(&mut stage, ("Copy 1 item to", "Copy", "/home"));
    stage.key("escape");
    answer(&mut stage, ticket, Ok("/far"));
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_dialog_of_the_system_ends_the_look_for_the_folder_in_the_field() {
    let mut stage = asked("f5");
    stage.key("enter");
    let (looked, _) = looks(&mut stage);
    let chosen = choose(&mut stage, ("Copy 1 item to", "Copy", "/home"));
    assert!(!stage.has_text(LOOKING));
    answer(&mut stage, looked, Ok("/home"));
    assert_eq!(stage.window.next_work(), None, "the user chooses another");
    answer(&mut stage, chosen, Ok("/far"));
    let work = send(&["b.txt"], false, "/far");
    assert_eq!(stage.window.next_work(), work);
}

#[test]
fn the_files_of_that_time_go() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.click_with("c.pdf", COMMAND);
    stage.key("f5");
    assert_eq!(dialog(&stage).as_deref(), Some("Copy 2 items to"));
    stage.change("/home", |names| names.retain(|name| name != "b.txt"));
    stage.key("enter");
    let (ticket, _) = looks(&mut stage);
    answer(&mut stage, ticket, Ok("/home"));
    let work = send(&["b.txt", "c.pdf"], false, "/home");
    assert_eq!(stage.window.next_work(), work);
}

#[test]
fn the_path_goes_to_the_host_as_it_is_in_the_field() {
    let odd = "/home/two\nlines ";
    let mut stage = Stage::new(Mode::List);
    stage.disk.push((odd, vec!["x.txt".into()]));
    stage.window.visit(odd);
    stage.settle();
    stage.click("x.txt");
    stage.key("f5");
    stage.key("enter");
    assert_eq!(looks(&mut stage).1, odd);
    // What the user types counts, also if the field looked the same before.
    retype(&mut stage, "/");
    retype(&mut stage, "/home/two lines ");
    stage.key("enter");
    assert_eq!(looks(&mut stage).1, "/home/two lines ");
    // The host drops the spaces, if there is no folder with them.
    retype(&mut stage, " /home/Work ");
    stage.key("enter");
    assert_eq!(looks(&mut stage).1, " /home/Work ");
    for nothing in ["", "  "] {
        retype(&mut stage, nothing);
        assert!(stage.has_text("It needs a folder."));
        assert!(!stage.button("Copy").can_press);
        stage.key("enter");
        assert_eq!(stage.window.next_work(), None);
    }
}

#[test]
fn the_keys_stay_in_the_dialog() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.click_at(stage.tile_nodes()[0].bounds.center());
    let (files, selected) = (stage.files().id, stage.selected());
    stage.key("f5");
    let field = stage.ui.focused();
    let tick = stage.node(Role::CheckBox, CHECK).map(|tick| tick.id);
    let [choose, cancel, copy] =
        ["Choose…", "Cancel", "Copy"].map(|label| Some(stage.button(label).id));
    let stops = [choose, tick, cancel, copy];
    for stop in stops.into_iter().chain([field]) {
        stage.key("tab");
        assert_eq!(stage.ui.focused(), stop);
    }
    for key in ["f5", "f6", "f8", "down"] {
        stage.key(key);
    }
    assert_eq!(dialog(&stage).as_deref(), Some("Copy 1 item to"));
    assert_eq!(stage.window.next_work(), None);
    stage.key("escape");
    assert_eq!(dialog(&stage), None);
    assert_eq!(stage.ui.focused(), Some(files));
    assert_eq!(stage.selected(), selected);
}

#[test]
fn the_dialog_and_the_settings_open_only_one_at_a_time() {
    for (first, title, others, asked) in [
        ("f5", "Copy 1 item to", &["cmd-,"][..], None),
        (
            "cmd-,",
            "Settings",
            &["f5", "f6"],
            Some(Work::FindComparers),
        ),
    ] {
        let mut stage = Stage::new(Mode::List);
        stage.click("b.txt");
        let press = |stage: &mut Stage, key: &str| match key.strip_prefix("cmd-") {
            Some(key) => assert!(stage.key_with(key, COMMAND)),
            None => stage.key(key),
        };
        press(&mut stage, first);
        for key in others {
            press(&mut stage, key);
            assert_eq!(dialog(&stage).as_deref(), Some(title), "{key}");
            assert_eq!(stage.ui.overlays().len(), 1);
        }
        assert_eq!(stage.window.next_work(), asked);
        assert_eq!(stage.window.next_work(), None);
        stage.key("escape");
        assert_eq!(dialog(&stage), None);
        assert_eq!(stage.ui.focused(), Some(stage.files().id));
    }
}

#[test]
fn the_dialog_fits_a_narrow_window_and_shows_the_end_of_a_long_path() {
    let long = "/home/a folder with a long name/another one in it/and one more below them/the last";
    let mut stage = Stage::new(Mode::List);
    stage.disk.push((long, vec!["x.txt".into()]));
    stage.window.visit(long);
    stage.settle();
    stage.click("x.txt");
    stage.key("f5");
    for width in [1200., 640., 400.] {
        stage.ui.set_viewport(size(width, 420.), 2.);
        stage.settle();
        let field = stage.node(Role::TextField, "Folder").expect("the field");
        let caret = stage.ui.caret_rect(field.id).expect("the caret");
        assert!(caret.x > field.bounds.x && caret.right() < field.bounds.right());
        assert!(field.bounds.w > 100.);
        assert!(stage.button("Choose…").bounds.x >= field.bounds.right());
        for label in ["Choose…", "Cancel", "Copy"] {
            let button = stage.button(label).bounds;
            assert!(
                button.x >= 0. && button.right() <= width,
                "{label} at {width}"
            );
        }
    }
}

#[test]
fn a_copy_can_be_checked_or_not_whatever_the_settings_say() {
    for always in [false, true] {
        let mut stage = Stage::new(Mode::List);
        stage.show_settings(Settings {
            check_copies: always,
            ..Settings::default()
        });
        stage.key("escape");
        stage.click("b.txt");
        stage.key("f5");
        let ticked = |stage: &Stage| {
            let tick = stage.node(Role::CheckBox, CHECK);
            tick.expect("a tick").value
        };
        assert_eq!(ticked(&stage), AccessValue::Toggled(always));
        let tick = stage.node(Role::CheckBox, CHECK).expect("a tick");
        stage.click_at(tick.bounds.center());
        stage.frame();
        assert_eq!(ticked(&stage), AccessValue::Toggled(!always));
        stage.click("Copy");
        let (ticket, _) = looks(&mut stage);
        answer(&mut stage, ticket, Ok("/home/Work"));
        let Some(Work::Send { checks, .. }) = stage.window.next_work() else {
            panic!("it is copied");
        };
        assert_eq!(checks, Some(!always));
    }
}

#[test]
fn files_in_an_archive_have_no_originals_to_compare_with() {
    let mut stage = in_archive();
    stage.click("x.txt");
    stage.key("f5");
    assert!(dialog(&stage).is_some() && stage.node(Role::CheckBox, CHECK).is_none());
    stage.click("Copy");
    let (ticket, _) = looks(&mut stage);
    answer(&mut stage, ticket, Ok("/home/Work"));
    let Some(Work::Send { checks, .. }) = stage.window.next_work() else {
        panic!("it is copied");
    };
    assert_eq!(checks, None);
}
