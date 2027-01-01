use std::cell::RefCell;
use std::rc::Rc;

use organza::{Clipboard, KeyModifiers};
use oryn_ui::Mode;

use crate::search::results;
use crate::stage::{COMMAND, Stage};

#[derive(Clone, Default)]
pub struct Shared(pub Rc<RefCell<String>>);

impl Clipboard for Shared {
    fn read(&mut self) -> Option<String> {
        Some(self.0.borrow().clone())
    }

    fn write(&mut self, text: &str) {
        *self.0.borrow_mut() = text.into();
    }
}

fn copied(stage: &mut Stage, command: &str) -> String {
    let shared = Shared::default();
    stage.ui.set_clipboard(Box::new(shared.clone()));
    stage.key_with("p", COMMAND);
    stage.type_text(command);
    stage.key("enter");
    shared.0.take()
}

#[test]
fn the_key_copies_the_paths_of_the_selected_files_or_of_the_open_folder() {
    let mut stage = Stage::new(Mode::List);
    let shared = Shared::default();
    stage.ui.set_clipboard(Box::new(shared.clone()));
    let mac = cfg!(target_os = "macos");
    let held = KeyModifiers {
        shift: !mac,
        option: mac,
        ..COMMAND
    };
    stage.key_with("c", held);
    assert_eq!(shared.0.take(), "/home");
    stage.click("b.txt");
    stage.key_with("c", held);
    assert_eq!(shared.0.take().replace('\\', "/"), "/home/b.txt");
    assert!(stage.has_text("1 path copied"));
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_list_of_commands_has_the_other_forms() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    assert_eq!(copied(&mut stage, "copy the name"), "b.txt");
    assert!(stage.has_text("1 name copied"));
    assert_eq!(copied(&mut stage, "without its ending"), "b");
    assert_eq!(copied(&mut stage, "folder it is in"), "/home");
    assert_eq!(copied(&mut stage, "from the folder of the other"), "");
    stage.key("escape");
    let slashes = copied(&mut stage, "forward slashes");
    let right = if cfg!(windows) { "/home/b.txt" } else { "" };
    assert_eq!(slashes, right);
}

#[test]
fn a_path_can_start_at_the_folder_of_the_other_pane() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.click("b.txt");
    let path = copied(&mut stage, "from the folder of the other");
    assert_eq!(path, "b.txt");
}

#[test]
fn each_result_has_the_path_where_it_was_found() {
    let mut stage = results(Mode::List);
    stage.key_with("a", COMMAND);
    let paths = copied(&mut stage, "copy the path");
    assert!(paths.lines().count() > 1);
    assert!(paths.lines().all(|path| path.starts_with("/home")));
}
