//! A menu takes what it was opened for, or it closes.

use organza::{AccessNode, Event, KeyModifiers, Point, PointerButton, Role};
use oryn_ui::{ListRequest, Mode, OtherPane, Outcome, Place, Selected, Work};

use crate::closed::{new_tab, press};
use crate::search::{begin, bring, hit, tabs, works};
use crate::stage::{COMMAND, Stage, folder};

/// Where no file is.
const EMPTY: Point = Point { x: 700., y: 600. };

const TRASH: &str = if cfg!(target_os = "windows") {
    "Move to Recycle Bin"
} else {
    "Move to Trash"
};

impl Stage {
    fn menu(&self) -> Option<String> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.role == Role::Menu).map(|n| n.label)
    }

    fn open_menu(&mut self, pos: Point) {
        self.press_with(PointerButton::Secondary, pos);
        assert!(self.menu().is_some());
    }

    fn item(&self, label: &str) -> Option<AccessNode> {
        self.node(Role::MenuItem, label)
    }

    /// Clicks the item, if it is still there, and returns what is asked for.
    fn try_item(&mut self, label: &str) -> Vec<Work> {
        if let Some(item) = self.item(label) {
            self.click_at(item.bounds.center());
        }
        works(self)
    }

    /// Presses the right button. The window hears of it in the next frame.
    fn send_right(&mut self, pos: Point) {
        let button = PointerButton::Secondary;
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::ButtonDown { pos, button });
    }

    fn send_click(&mut self, pos: Point) {
        self.press(pos);
        self.ui.dispatch(Event::MouseUp { pos });
    }

    /// Asks for a folder, which is slow to come.
    fn late(&mut self, path: &str) -> ListRequest {
        self.window.visit(path);
        self.window.next_list().expect("it asks for the folder")
    }

    /// The host has listed the folder. The next frame has yet to come.
    fn comes(&mut self, late: &ListRequest) {
        let Place::At(path) = &late.place else {
            panic!("no path: {late:?}");
        };
        let path = path.here().expect("a folder here");
        let listed = self
            .disk
            .iter()
            .find(|(p, _)| *p == path)
            .expect("a folder");
        let listed = folder(listed.0, &listed.1);
        (self.window).listed(&mut self.ui, late.ticket, Ok(listed));
    }

    /// A copy into the folder ends, which has made `name`.
    pub fn copied(&mut self, path: &str, name: &str) {
        let folder = self.disk.iter_mut().find(|(p, _)| *p == path);
        folder.expect("a folder of the disk").1.push(name.into());
        let made = Selected {
            folder: path.into(),
            names: vec![name.trim_end_matches('/').into()],
        };
        let outcome = Outcome {
            words: "Copied".into(),
            made: Some(made),
            ..Outcome::default()
        };
        self.window.worked(&mut self.ui, outcome);
        self.settle();
    }

    /// "/home" on the left, which is active, and "/home/Photos" on the right,
    /// where one.jpg is selected.
    fn beside_photos() -> Stage {
        let mut stage = Stage::new(Mode::List);
        let other = OtherPane {
            shown: true,
            right: true,
            files: stage.window.file_view(),
            folder: Some("/home/Photos".into()),
        };
        stage.window.open_other(&mut stage.ui, other);
        stage.settle();
        stage.click_at(stage.middle_in("right", "one.jpg"));
        stage.key("tab");
        stage
    }

    fn middle_in(&self, side: &str, name: &str) -> Point {
        let mut tiles = self.tiles_in(&self.side(side)).into_iter();
        let tile = tiles.find(|n| n.label == name).expect("the file");
        tile.bounds.center()
    }

    fn select_two(&mut self) {
        self.click_at(self.middle_in("left", "b.txt"));
        self.ui.set_modifiers(COMMAND);
        self.click_at(self.middle_in("left", "a.jpg"));
        self.ui.set_modifiers(KeyModifiers::default());
    }
}

fn selected(folder: &str, names: &[&str]) -> Selected {
    Selected {
        folder: folder.into(),
        names: names.iter().map(|name| name.to_string()).collect(),
    }
}

#[test]
fn a_menu_closes_when_another_folder_comes() {
    for item in [TRASH, "Add to Favourites"] {
        let mut stage = Stage::at(Mode::List, "/home/Photos");
        press(&mut stage, "cmd-up");
        // Back to where it came from, so that Photos is selected in "/home".
        stage.key_with("[", COMMAND);
        let late = stage.late("/home");
        stage.open_menu(match item {
            TRASH => stage.middle("one.jpg"),
            _ => EMPTY,
        });
        stage.comes(&late);
        stage.frame();
        assert_eq!(stage.try_item(item), []);
        assert_eq!(stage.menu(), None, "{item}");
        assert_eq!(stage.window.path(), Some("/home"));
        assert!(stage.files().focused, "{item}");
    }
}

#[test]
fn a_click_in_the_frame_of_another_folder_takes_none_of_its_files() {
    for clicks_first in [true, false] {
        let mut stage = Stage::at(Mode::List, "/home/Photos");
        press(&mut stage, "cmd-up");
        stage.key_with("[", COMMAND);
        let late = stage.late("/home");
        stage.open_menu(stage.middle("one.jpg"));
        let item = stage.item(TRASH).expect("the item").bounds.center();
        if clicks_first {
            stage.send_click(item);
        }
        stage.comes(&late);
        if !clicks_first {
            stage.send_click(item);
        }
        stage.frame();
        let mut right = vec![Work::Trash(selected("/home/Photos", &["one.jpg"]))];
        right.retain(|_| clicks_first);
        assert_eq!(works(&mut stage), right);
    }
}

#[test]
fn a_menu_takes_no_files_that_a_copy_has_just_made() {
    for (at, name, item) in [
        (None, "new.txt", TRASH),
        (Some(EMPTY), "New/", "Add to Favourites"),
    ] {
        let mut stage = Stage::new(Mode::List);
        stage.open_menu(at.unwrap_or_else(|| stage.middle("a.jpg")));
        stage.copied("/home", name);
        assert_eq!(stage.try_item(item), []);
        assert_eq!(stage.menu(), None);
        assert_eq!(stage.selected(), [name.trim_end_matches('/')]);
    }
}

#[test]
fn a_menu_closes_when_one_of_its_files_goes() {
    let mut stage = Stage::new(Mode::List);
    // Without it the item is for the open folder.
    stage.open_menu(stage.middle("Photos"));
    stage.change("/home", |names| names.retain(|name| name != "Photos/"));
    assert_eq!(stage.try_item("Add to Favourites"), []);
    assert_eq!(stage.menu(), None);
}

type Act = (&'static str, fn(&mut Stage));

/// The window hears of both in one frame, where the menu is not there yet to
/// keep the second one away from the files.
#[test]
fn a_menu_closes_when_another_act_in_its_frame_changes_the_files() {
    let acts: [Act; 5] = [
        ("a file", |stage| stage.send_click(stage.middle("b.txt"))),
        ("nothing", |stage| stage.send_click(EMPTY)),
        ("a type", |stage| stage.send_click(stage.middle("Videos"))),
        ("a name", |stage| {
            stage.send_key("c");
        }),
        ("a tab", |stage| stage.send_click(stage.middle("Work"))),
    ];
    for (act, send) in acts {
        let mut stage = Stage::new(Mode::List);
        stage.change("/home", |names| names.retain(|name| name != "Work/"));
        new_tab(&mut stage, "/home/Work");
        press(&mut stage, "cmd-1");
        stage.click_at(stage.button("home").bounds.center());
        press(&mut stage, "cmd-p");
        stage.type_text("buttons for types");
        stage.key("enter");
        works(&mut stage);
        stage.send_right(stage.middle("a.jpg"));
        send(&mut stage);
        stage.settle();
        assert_eq!(stage.try_item(TRASH), [], "{act}");
        assert_eq!(stage.menu(), None, "{act}");
    }
}

#[test]
fn a_menu_closes_when_the_other_pane_gets_active_in_its_frame() {
    let mut stage = Stage::beside_photos();
    stage.send_right(stage.middle_in("left", "a.jpg"));
    stage.send_click(stage.middle_in("right", "two.jpg"));
    stage.settle();
    assert_eq!(stage.try_item(TRASH), []);
    assert_eq!(stage.menu(), None);

    // The panes do not change places below a menu.
    let mut stage = Stage::beside_photos();
    stage.send_right(stage.middle_in("left", "a.jpg"));
    stage.send_key("cmd-u");
    stage.settle();
    let right = [Work::Trash(selected("/home", &["a.jpg"]))];
    assert_eq!(stage.try_item(TRASH), right);
}

#[test]
fn a_menu_compares_only_the_two_files_that_it_was_opened_for() {
    let mut stage = Stage::beside_photos();
    stage.open_menu(stage.middle_in("left", "a.jpg"));
    stage.copied("/home/Photos", "new.jpg");
    assert_eq!(stage.try_item("Compare files"), []);
    assert_eq!(stage.menu(), None);

    // One of two goes, and the other pane has one too.
    let mut stage = Stage::beside_photos();
    stage.select_two();
    stage.open_menu(stage.middle_in("left", "a.jpg"));
    stage.change("/home", |names| names.retain(|name| name != "b.txt"));
    assert_eq!(stage.try_item("Compare files"), []);
    assert_eq!(stage.menu(), None);
}

#[test]
fn a_menu_without_compare_files_stays_when_the_other_pane_selects_a_file() {
    let mut stage = Stage::new(Mode::List);
    let other = OtherPane {
        shown: true,
        right: true,
        files: stage.window.file_view(),
        folder: Some("/home/Photos".into()),
    };
    stage.window.open_other(&mut stage.ui, other);
    stage.settle();
    stage.open_menu(stage.middle_in("left", "a.jpg"));
    assert!(stage.item("Compare files").is_none());
    stage.copied("/home/Photos", "new.jpg");
    let right = [Work::Trash(selected("/home", &["a.jpg"]))];
    assert_eq!(stage.try_item(TRASH), right);
}

#[test]
fn a_menu_stays_while_a_click_takes_the_same() {
    let mut stage = Stage::beside_photos();
    stage.select_two();
    stage.open_menu(stage.middle_in("left", "a.jpg"));
    stage.change("/home", |_| {});
    // It stands before the selected files.
    stage.change("/home", |names| names.insert(0, "a.gif".into()));
    stage.copied("/home/Photos", "new.jpg");
    assert_eq!(stage.menu().as_deref(), Some("Selected files"));
    let files = ["a.jpg", "b.txt"].map(|name| Place::Inside {
        parent: "/home".into(),
        name: name.into(),
    });
    assert_eq!(stage.try_item("Compare files"), [Work::Compare(files)]);

    // A favourite says itself what it is for.
    let late = stage.late("/many");
    stage.open_menu(stage.button("My work").bounds.center());
    stage.comes(&late);
    stage.frame();
    let folder = Place::At("/home/Work/".into());
    let right = [Work::Pin { folder, on: false }];
    assert_eq!(stage.try_item("Remove from Favourites"), right);
}

#[test]
fn of_two_menus_in_one_frame_the_second_one_stays() {
    let mut stage = Stage::new(Mode::List);
    for name in ["a.jpg", "b.txt"] {
        stage.send_right(stage.middle(name));
    }
    stage.settle();
    assert_eq!(stage.ui.overlays().len(), 1);
    let right = [Work::Trash(selected("/home", &["b.txt"]))];
    assert_eq!(stage.try_item(TRASH), right);
    assert_eq!(stage.ui.overlays().len(), 0);
}

#[test]
fn the_menu_of_a_tab_closes_no_other_one() {
    // The results come into a new tab, in front of the one of the menu.
    let mut stage = Stage::new(Mode::List);
    new_tab(&mut stage, "/home/Photos");
    stage.click_at(stage.button("home").bounds.center());
    press(&mut stage, "cmd-p");
    stage.type_text("files of all folders below");
    stage.key("enter");
    let asked = works(&mut stage).pop();
    let Some(Work::Search { ticket, .. }) = asked else {
        panic!("no search: {asked:?}");
    };
    stage.open_menu(stage.button("Photos").bounds.center());
    (stage.window).search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    stage.try_item("Close the tab");
    assert_eq!(tabs(&stage).len(), 3);
    assert_eq!(stage.menu(), None);
}

#[test]
fn the_list_of_the_folders_before_goes_to_none_that_it_does_not_name() {
    let mut stage = Stage::at(Mode::List, "/home/Photos");
    for path in ["/many", "/home"] {
        stage.window.visit(path);
        stage.settle();
    }
    let late = stage.late("/home/Work");
    stage.open_menu(stage.button("Back").bounds.center());
    stage.comes(&late);
    stage.frame();
    stage.try_item("many");
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert_eq!(stage.menu(), None);
}

#[test]
fn the_list_of_the_folders_before_is_for_its_own_pane() {
    let mut stage = Stage::new(Mode::List);
    let other = OtherPane {
        shown: true,
        right: true,
        files: stage.window.file_view(),
        folder: Some("/home".into()),
    };
    stage.window.open_other(&mut stage.ui, other);
    stage.settle();
    // Both have been in the same folders, and the left one is active in the end.
    for _ in 0..2 {
        stage.key("tab");
        for path in ["/many", "/home"] {
            stage.window.visit(path);
            stage.settle();
        }
    }
    stage.send_right(stage.button("Back").bounds.center());
    stage.send_click(stage.middle_in("right", "a.jpg"));
    stage.settle();
    stage.try_item("many");
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(stage.menu(), None);
}

#[test]
fn the_menu_of_results_stays_when_more_of_them_come() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, vec![hit("/home", "b.txt", 1)]);
    stage.open_menu(stage.middle("b.txt"));
    bring(&mut stage, ticket, vec![hit("/home", "a.txt", 1)]);
    let right = [Work::Trash(selected("/home", &["b.txt"]))];
    assert_eq!(stage.try_item(TRASH), right);
}

#[test]
fn a_menu_is_for_its_own_pane_when_both_show_one_folder() {
    for (title, item) in [(true, "Size"), (false, "Select all")] {
        let mut stage = Stage::new(Mode::List);
        let other = OtherPane {
            shown: true,
            right: true,
            files: stage.window.file_view(),
            folder: Some("/home".into()),
        };
        stage.window.open_other(&mut stage.ui, other);
        stage.settle();
        let [left, right] = ["left", "right"].map(|side| {
            let list = stage.side(side).bounds;
            Point {
                x: list.center().x,
                y: list.bottom() - 40.,
            }
        });
        let at = match title {
            true => stage.middle("Name"),
            false => left,
        };
        let facts = stage.window.file_view().facts;
        stage.send_right(at);
        stage.send_click(right);
        stage.settle();
        stage.try_item(item);
        assert_eq!(stage.menu(), None, "{item}");
        assert!(stage.selected().is_empty(), "{item}");
        assert!(stage.window.file_view().facts == facts);
    }
}

#[test]
fn the_menu_of_a_tab_stays_when_another_tab_comes_to_its_folder() {
    let ready = || {
        let mut stage = Stage::new(Mode::List);
        new_tab(&mut stage, "/home/Photos");
        new_tab(&mut stage, "/home/Work");
        let late = stage.late("/many");
        (stage, late)
    };
    let (mut stage, late) = ready();
    stage.open_menu(stage.button("Photos").bounds.center());
    stage.comes(&late);
    stage.frame();
    stage.try_item("Close the other tabs");
    assert_eq!(tabs(&stage), ["Photos"]);

    // Pin the tab would pin the other folder.
    let (mut stage, late) = ready();
    stage.open_menu(stage.button("Work").bounds.center());
    stage.comes(&late);
    stage.frame();
    assert_eq!(stage.menu(), None);
}

const CHANGED: &str = "The selection has changed, so nothing was done";

fn type_command(stage: &mut Stage, words: &str) {
    press(stage, "cmd-p");
    stage.type_text(words);
    works(stage);
}

#[test]
fn a_command_from_the_list_takes_no_files_that_were_selected_since_it_opened() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    type_command(&mut stage, TRASH);
    stage.copied("/home", "new.txt");
    stage.key("enter");
    assert_eq!(works(&mut stage), []);
    assert!(stage.node(Role::Dialog, "All commands").is_none());
    assert!(stage.has_text(CHANGED) && stage.files().focused);

    // The next time it is for the new file.
    type_command(&mut stage, TRASH);
    stage.key("enter");
    let right = [Work::Trash(selected("/home", &["new.txt"]))];
    assert_eq!(works(&mut stage), right);

    // The open folder is another one.
    let late = stage.late("/home/Work");
    type_command(&mut stage, "new folder");
    stage.comes(&late);
    stage.key("enter");
    assert!(stage.has_text(CHANGED));
}

#[test]
fn a_command_from_the_list_runs_when_it_takes_the_same_or_no_files() {
    let mut stage = Stage::beside_photos();
    stage.click_at(stage.middle_in("left", "a.jpg"));
    type_command(&mut stage, TRASH);
    stage.change("/home", |names| names.insert(0, "a.gif".into()));
    // Only Compare files takes what is selected on the other side.
    stage.copied("/home/Photos", "new.jpg");
    stage.key("enter");
    let right = [Work::Trash(selected("/home", &["a.jpg"]))];
    assert_eq!(works(&mut stage), right);

    type_command(&mut stage, "undo");
    stage.copied("/home", "new.txt");
    stage.key("enter");
    assert_eq!(works(&mut stage), [Work::Undo(None)]);
    assert!(!stage.has_text(CHANGED));
}

#[test]
fn enter_deletes_nothing_for_good_after_the_menu_and_the_list_of_commands() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    for from_menu in [true, false] {
        if from_menu {
            stage.open_menu(stage.middle("a.jpg"));
            stage.try_item("Delete permanently…");
        } else {
            type_command(&mut stage, "delete permanently");
            stage.key("enter");
        }
        let question = "Delete a.jpg permanently?";
        assert!(stage.node(Role::Dialog, question).is_some(), "{from_menu}");
        stage.key("enter");
        assert!(stage.node(Role::Dialog, question).is_none(), "{from_menu}");
        assert_eq!(works(&mut stage), [], "{from_menu}");
    }
}
