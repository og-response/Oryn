//! What the window asks the host to do with files, and what it says about it.

use organza::{AccessValue, EditCommand, Event, KeyModifiers, PointerButton, Role, point};
use oryn_ui::{
    Again, Choice, Clash, Clashes, Facts, Mode, Outcome, Phase, Place, Running, Selected, Trouble,
    Troubles, Unfinished, Work,
};

use crate::stage::{COMMAND, SHIFT, Stage, folder};

/// Whether "a" and "A" are two names.
const TWO_NAMES: bool = cfg!(target_os = "linux");
const TRASH: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};

fn selected(folder: &str, names: &[&str]) -> Selected {
    Selected {
        folder: folder.into(),
        names: names.iter().map(|name| name.to_string()).collect(),
    }
}

fn home(names: &[&str]) -> Selected {
    selected("/home", names)
}

/// Selects these files of the folder on the screen.
fn select(stage: &mut Stage, names: &[&str]) {
    stage.click(names[0]);
    for name in &names[1..] {
        stage.click_with(name, COMMAND);
    }
}

fn dialog(stage: &Stage) -> Option<String> {
    let tree = stage.ui.access_tree();
    let dialog = tree.into_iter().find(|n| n.role == Role::Dialog);
    dialog.map(|n| n.label)
}

/// Types into the field with this name in place of what is there.
fn fill(stage: &mut Stage, field: &str, text: &str) {
    let node = stage.node(Role::TextField, field).expect("the field");
    stage.click_at(node.bounds.center());
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text(text);
}

/// The names on the right side of the rename dialog.
fn after(stage: &Stage) -> Vec<String> {
    let tree = stage.ui.access_tree();
    let middle = tree
        .iter()
        .find(|n| n.label == "After")
        .expect("the column");
    let mut names = tree.clone();
    names.retain(|n| n.bounds.x >= middle.bounds.x && n.bounds.y > middle.bounds.y);
    names.retain(|n| n.role == Role::Text && n.bounds.bottom() < 640.);
    names.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
    names.into_iter().map(|n| n.label).collect()
}

pub fn clashes() -> Clashes {
    let clash = |name: &str, modified| Clash {
        name: name.into(),
        coming: Facts {
            size: 10,
            modified: 100_000,
            folder: false,
        },
        there: Facts {
            size: 20,
            modified,
            folder: false,
        },
    };
    Clashes {
        moves: false,
        from: "Photos".into(),
        to: "Work".into(),
        count: 5,
        files: vec![clash("a.jpg", 0), clash("b.jpg", 200_000)],
    }
}

#[test]
fn the_keys_ask_for_what_they_stand_for_with_the_selected_files() {
    let mut stage = Stage::new(Mode::List);
    for key in ["f2", "f5", "f6", "f8"] {
        stage.key(key);
        assert_eq!(stage.window.next_work(), None, "nothing is selected");
    }
    select(&mut stage, &["c.pdf", "Work"]);
    let files = home(&["Work", "c.pdf"]);
    let option = KeyModifiers {
        option: true,
        ..COMMAND
    };
    let both = KeyModifiers {
        shift: true,
        ..COMMAND
    };
    let copy = |files| Work::Copy {
        files,
        moves: false,
    };
    let paste = |moves| Work::Paste {
        folder: "/home".into(),
        moves,
    };
    for (key, held, work) in [
        ("c", COMMAND, copy(files.clone())),
        ("v", COMMAND, paste(false)),
        ("v", option, paste(true)),
        ("f8", KeyModifiers::default(), Work::Trash(files.clone())),
        ("backspace", COMMAND, Work::Trash(files)),
        ("z", COMMAND, Work::Undo(None)),
        ("z", both, Work::Redo),
    ] {
        stage.key_with(key, held);
        assert_eq!(stage.window.next_work(), Some(work), "{key}");
        assert_eq!(stage.window.next_work(), None);
    }
}

#[test]
fn the_menu_and_the_row_at_the_bottom_ask_for_the_same() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    // The sidebar has it too.
    let row = stage.node(Role::Group, "Selected files").expect("the row");
    let tree = stage.ui.access_tree();
    let button = tree
        .iter()
        .find(|n| n.parent == Some(row.id) && n.label == TRASH);
    stage.click_at(button.expect("the button").bounds.center());
    let trash = Work::Trash(home(&["b.txt"]));
    assert_eq!(stage.window.next_work(), Some(trash.clone()));
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    let item = stage
        .node(Role::MenuItem, &format!("Move to {TRASH}"))
        .expect("the item");
    stage.click_at(item.bounds.center());
    assert_eq!(stage.window.next_work(), Some(trash));
    stage.click("Rename");
    assert_eq!(dialog(&stage).as_deref(), Some("Rename"));
}

/// Presses the key that deletes for good.
fn press_delete(stage: &mut Stage) {
    if cfg!(target_os = "macos") {
        let option = KeyModifiers {
            option: true,
            ..COMMAND
        };
        stage.key_with("backspace", option);
    } else {
        stage.key_with("delete", SHIFT);
    }
}

#[test]
fn files_are_deleted_for_good_only_after_a_question() {
    let mut stage = Stage::new(Mode::List);
    press_delete(&mut stage);
    assert_eq!(dialog(&stage), None, "nothing is selected");
    stage.click("b.txt");
    for no in ["escape", "enter", "Cancel"] {
        press_delete(&mut stage);
        let words = "Delete b.txt permanently?";
        assert_eq!(dialog(&stage).as_deref(), Some(words));
        assert!(stage.has_text("This cannot be undone."));
        assert_eq!(stage.ringed(), "Cancel");
        if no == "Cancel" {
            stage.click(no);
        } else {
            stage.key(no);
        }
        assert_eq!(dialog(&stage), None);
        assert_eq!(stage.window.next_work(), None, "after {no}");
    }
    assert_eq!(stage.selected(), ["b.txt"]);
    press_delete(&mut stage);
    stage.click("Delete");
    assert_eq!(dialog(&stage), None);
    let delete = |names| Some(Work::Delete(home(names)));
    assert_eq!(stage.window.next_work(), delete(&["b.txt"]));
    stage.key_with("f8", SHIFT);
    stage.key("tab");
    stage.key("enter");
    assert_eq!(stage.window.next_work(), delete(&["b.txt"]));
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_question_says_what_goes_and_the_files_of_that_time_go() {
    let mut stage = Stage::new(Mode::List);
    select(&mut stage, &["Work"]);
    press_delete(&mut stage);
    assert!(stage.has_text("Everything in it is deleted too. This cannot be undone."));
    stage.key("escape");
    select(&mut stage, &["Work", "b.txt"]);
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    let item = stage.node(Role::MenuItem, "Delete permanently…");
    stage.click_at(item.expect("the item").bounds.center());
    let words = "Delete 2 items permanently?";
    assert_eq!(dialog(&stage).as_deref(), Some(words));
    let all = "Everything in the folders is deleted too. This cannot be undone.";
    assert!(stage.has_text(all));
    assert_eq!(stage.ringed(), "Cancel", "after a click");
    stage.change("/home", |names| names.retain(|name| name != "Work/"));
    stage.click("Delete");
    let both = Work::Delete(home(&["Work", "b.txt"]));
    assert_eq!(stage.window.next_work(), Some(both));
}

/// Adds the folder "name" of the home folder to the Favourites.
fn pin(name: &str) -> Option<Work> {
    let folder = Place::Inside {
        parent: "/home".into(),
        name: name.into(),
    };
    Some(Work::Pin { folder, on: true })
}

/// Takes the favourite with this path away.
fn unpin(path: &str) -> Option<Work> {
    let folder = Place::At(path.into());
    Some(Work::Pin { folder, on: false })
}

#[test]
fn the_key_adds_the_selected_folder_to_the_favourites_or_else_the_open_one() {
    let mut stage = Stage::new(Mode::List);
    let press = |stage: &mut Stage| {
        stage.key_with("d", COMMAND);
        stage.window.next_work()
    };
    let open = Work::Pin {
        folder: Place::At("/home".into()),
        on: true,
    };
    assert_eq!(press(&mut stage), Some(open.clone()));
    stage.click("Photos");
    assert_eq!(press(&mut stage), pin("Photos"));
    stage.click("Work");
    let kept = unpin("/home/Work/");
    assert_eq!(press(&mut stage), kept, "with the path it is kept with");
    for others in [&["b.txt"][..], &["Photos", "Work"]] {
        select(&mut stage, others);
        assert_eq!(press(&mut stage), Some(open.clone()), "{others:?}");
    }
    stage.window.visit("/home/Work");
    stage.settle();
    assert_eq!(press(&mut stage), kept);
}

#[test]
fn the_menus_add_a_folder_to_the_favourites_and_take_it_away() {
    let mut stage = Stage::new(Mode::List);
    let (add, remove) = ("Add to Favourites", "Remove from Favourites");
    let choose = |stage: &mut Stage, at, title| {
        stage.press_with(PointerButton::Secondary, at);
        let item = stage.node(Role::MenuItem, title).expect(title);
        stage.click_at(item.bounds.center());
        stage.window.next_work()
    };
    let at = stage.middle("Photos");
    assert_eq!(choose(&mut stage, at, add), pin("Photos"));
    let at = stage.middle("Work");
    assert_eq!(choose(&mut stage, at, remove), unpin("/home/Work/"));
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    assert!(stage.node(Role::MenuItem, add).is_none(), "it is a file");
    stage.key("escape");
    // The tab has no folder, and the sidebar works all the same.
    stage.window.visit("/gone");
    stage.settle();
    let at = stage.middle("My work");
    assert_eq!(choose(&mut stage, at, remove), unpin("/home/Work/"));
    let at = stage.middle("Home");
    stage.press_with(PointerButton::Secondary, at);
    assert!(stage.node(Role::MenuItem, remove).is_none());
}

#[test]
fn the_keyboard_goes_on_in_the_files_when_its_favourite_is_taken_away() {
    let mut stage = Stage::new(Mode::List);
    let place = stage.button("My work").id;
    stage.ui.focus(place);
    stage.window.set_places(&mut stage.ui, Vec::new());
    stage.settle();
    assert!(stage.node(Role::Button, "My work").is_none());
    let files = stage.node(Role::List, "Files").expect("the files");
    assert_eq!(stage.ui.focused(), Some(files.id));
}

#[test]
fn files_open_and_a_folder_is_gone_to() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| names.push("Notes.app/".into()));
    stage.double_click("b.txt");
    let open = |names: &[&str]| Some(Work::Open(home(names)));
    assert_eq!(stage.window.next_work(), open(&["b.txt"]));
    if cfg!(target_os = "macos") {
        stage.double_click("Notes.app");
        assert_eq!(stage.window.next_work(), open(&["Notes.app"]));
        assert_eq!(stage.tiles().len(), 6, "an application is not gone into");
    }
    select(&mut stage, &["Photos", "a.jpg", "b.txt"]);
    stage.key("enter");
    assert_eq!(stage.window.next_work(), open(&["a.jpg", "b.txt"]));
    select(&mut stage, &["Photos", "Work"]);
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None);
    assert!(stage.has_text("Folders open one at a time"));
    stage.double_click("Photos");
    assert_eq!(stage.window.next_work(), None);
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);

    let mut stage = Stage::at(Mode::List, "/many");
    stage.key_with("a", COMMAND);
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None);
    assert!(stage.has_text("At most 20 files open at once"));
}

#[test]
fn one_file_gets_the_name_that_is_typed_over_its_stem() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.key("f2");
    assert_eq!(dialog(&stage).as_deref(), Some("Rename"));
    stage.type_text("Ёлка");
    stage.key("enter");
    let names = vec![("b.txt".into(), "Ёлка.txt".into())];
    let work = Work::Rename {
        folder: "/home".into(),
        names,
    };
    assert_eq!(stage.window.next_work(), Some(work));
    assert_eq!(dialog(&stage), None);
    stage.key("down");
    assert_eq!(stage.selected(), ["c.pdf"], "the files have the keys again");
}

#[test]
fn a_name_that_is_taken_is_not_asked_for() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.key("f2");
    fill(&mut stage, "Name", "A.JPG");
    assert_eq!(stage.has_text("This name is taken."), !TWO_NAMES);
    fill(&mut stage, "Name", "a.jpg");
    assert!(stage.has_text("This name is taken."));
    stage.key("enter");
    assert!(dialog(&stage).is_some(), "it stays open");
    let go = stage.button("Rename");
    assert!(!go.can_press);
    fill(&mut stage, "Name", "B.txt");
    assert!(!stage.has_text("This name is taken."), "it is its own");
    stage.key("escape");
    assert_eq!(dialog(&stage), None);
    assert_eq!(stage.window.next_work(), None);
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.key("f2");
    stage.key("enter");
    assert_eq!(dialog(&stage), None);
    assert_eq!(stage.window.next_work(), None, "the name stayed the same");
}

#[test]
fn many_files_get_names_by_a_rule_that_is_shown_first() {
    let mut stage = Stage::new(Mode::List);
    select(&mut stage, &["Photos", "a.jpg", "b.txt"]);
    stage.key("f2");
    assert!(stage.has_text("Nothing changes yet."));
    assert!(!stage.button("Rename 0 items").can_press);
    fill(&mut stage, "Add before the name", "new ");
    assert_eq!(after(&stage), ["new Photos", "new a.jpg", "new b.txt"]);
    fill(&mut stage, "Find", "a");
    fill(&mut stage, "Replace with", "z");
    stage.click("UPPER");
    let number = stage.node(Role::Switch, "Number the files").expect("it");
    stage.click_at(number.bounds.center());
    assert_eq!(
        after(&stage),
        ["NEW PHOTOS-01", "NEW Z-02.jpg", "NEW B-03.txt"]
    );
    stage.click("Rename 3 items");
    let Some(Work::Rename { folder, names }) = stage.window.next_work() else {
        panic!("no work");
    };
    assert_eq!(folder, "/home".into());
    assert_eq!(names[1], ("a.jpg".into(), "NEW Z-02.jpg".into()));
    assert_eq!((names.len(), dialog(&stage)), (3, None));
}

#[test]
fn names_that_would_meet_cannot_be_given() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.key_with("a", COMMAND);
    stage.key("f2");
    fill(&mut stage, "Find", "file 1");
    fill(&mut stage, "Replace with", "file ");
    // 10 meets 0, but 11 may be 1, which is no more. So it is with 12 to 19
    // and with 120 to 199.
    assert!(!stage.button("Rename 111 items").can_press);
    assert!(stage.has_text("89 items would get a name that is taken or not allowed."));
    fill(&mut stage, "Replace with", "track 1");
    assert!(stage.button("Rename 111 items").can_press);
    assert!(stage.has_text("Undo brings the old names back."));
}

#[test]
fn a_new_folder_has_a_free_name_from_the_start() {
    let mut stage = Stage::new(Mode::List);
    let folder = |name: &str| {
        Some(Work::NewFolder {
            folder: "/home".into(),
            name: name.into(),
        })
    };
    stage.click("New folder");
    stage.key("enter");
    assert_eq!(stage.window.next_work(), folder("New folder"));
    let taken = if TWO_NAMES {
        "New folder/"
    } else {
        "new Folder/"
    };
    stage.change("/home", |names| names.push(taken.into()));
    stage.key("f7");
    stage.key("enter");
    assert_eq!(stage.window.next_work(), folder("New folder 2"));
    let held = KeyModifiers {
        shift: true,
        ..COMMAND
    };
    stage.key_with("n", held);
    stage.type_text("Отчёт");
    stage.click("Create");
    assert_eq!(stage.window.next_work(), folder("Отчёт"));
}

#[test]
fn a_new_file_is_a_text_whose_stem_is_selected() {
    let mut stage = Stage::new(Mode::List);
    let file = |name: &str| {
        Some(Work::NewFile {
            folder: "/home".into(),
            name: name.into(),
        })
    };
    stage.change("/home", |names| names.push("New file.txt".into()));
    stage.key_with("f7", SHIFT);
    stage.key("enter");
    assert_eq!(stage.window.next_work(), file("New file 2.txt"));
    stage.key_with("f7", SHIFT);
    stage.type_text("Заметка");
    stage.click("Create");
    assert_eq!(stage.window.next_work(), file("Заметка.txt"));
}

#[test]
fn a_duplicate_is_a_copy_into_the_same_folder() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("f5", SHIFT);
    assert_eq!(stage.window.next_work(), None, "nothing is selected");
    stage.click("b.txt");
    stage.key_with("f5", SHIFT);
    let right = Work::Send {
        files: selected("/home", &["b.txt"]),
        moves: false,
        to: "/home".into(),
        checks: None,
    };
    assert_eq!(stage.window.next_work(), Some(right));
}

#[test]
fn links_are_made_from_the_list_of_commands() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.key_with("p", COMMAND);
    stage.type_text("make a link");
    stage.key("enter");
    let right = Work::Link(selected("/home", &["b.txt"]));
    let mut works = std::iter::from_fn(|| stage.window.next_work());
    assert!(works.any(|work| work == right));
}

#[test]
fn selected_files_go_into_a_new_folder_named_after_what_they_share() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| {
        names.extend(["Trip 1.jpg", "Trip 2.jpg"].map(Into::into));
    });
    stage.click("Trip 1.jpg");
    stage.click_with("Trip 2.jpg", COMMAND);
    let at = stage.middle("Trip 2.jpg");
    stage.press_with(PointerButton::Secondary, at);
    let item = stage.node(Role::MenuItem, "New folder with the selection");
    stage.click_at(item.expect("the item").bounds.center());
    assert_eq!(
        dialog(&stage).as_deref(),
        Some("New folder with the selection")
    );
    stage.click("Move there");
    let right = Work::Gather {
        files: selected("/home", &["Trip 1.jpg", "Trip 2.jpg"]),
        name: "Trip".into(),
    };
    assert_eq!(stage.window.next_work(), Some(right));
}

#[test]
fn the_work_is_shown_with_a_way_to_stop_it_and_then_to_undo_it() {
    let mut stage = Stage::new(Mode::List);
    stage.window.working(&mut stage.ui, "Copying 2 items, 45%");
    stage.frame();
    assert!(stage.has_text("Copying 2 items, 45%"));
    stage.click("b.txt");
    assert!(stage.has_text("Copying 2 items, 45%"), "it goes on");
    stage
        .window
        .say(&mut stage.ui, "There are no files to paste");
    stage.window.working(&mut stage.ui, "Copying 2 items, 46%");
    stage.frame();
    assert!(stage.has_text("There are no files to paste"));
    assert!(
        stage.node(Role::Button, "Stop").is_some(),
        "it can still be stopped"
    );
    stage.click("Stop");
    assert_eq!(stage.window.next_work(), Some(Work::Stop));
    assert!(stage.has_text("Copying 2 items, 46%"), "it is read by now");
    stage.window.visit("/gone");
    stage.settle();
    stage.window.working(&mut stage.ui, "Copying 2 items, 46%");
    stage.frame();
    assert!(stage.has_text("No such folder"));
    stage.click("Stop");
    assert_eq!(stage.window.next_work(), Some(Work::Stop));
    let outcome = Outcome {
        words: "Copied 2 items to Work".into(),
        undo: Some(7),
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome.clone());
    stage.settle();
    assert!(stage.has_text("Copied 2 items to Work"));
    assert!(stage.node(Role::Button, "Stop").is_none());
    stage.click("Undo");
    assert_eq!(stage.window.next_work(), Some(Work::Undo(Some(7))));
    stage.window.worked(&mut stage.ui, outcome);
    stage.click("b.txt");
    assert!(!stage.has_text("Copied 2 items to Work"));
    assert!(stage.node(Role::Button, "Undo").is_none());
}

#[test]
fn all_that_could_not_be_done_can_be_listed() {
    let mut stage = Stage::new(Mode::List);
    let trouble = |n: usize| Trouble {
        path: format!("/home/Photos/{n}.jpg"),
        why: format!("reason {n}"),
    };
    let words = "Deleted 1 of 4 items. 0.jpg: reason 0";
    let end = |stage: &mut Stage, count: usize, listed: usize| {
        let list = (0..listed).map(trouble).collect();
        let outcome = Outcome {
            words: words.into(),
            undo: Some(7),
            troubles: Troubles { count, list },
            ..Outcome::default()
        };
        stage.window.worked(&mut stage.ui, outcome);
        stage.frame();
        assert!(stage.node(Role::Button, "Undo").is_some());
    };
    end(&mut stage, 1, 1);
    assert!(stage.node(Role::Button, "Show all").is_none(), "it is said");
    end(&mut stage, 3, 3);
    stage.click("Show all");
    assert_eq!(dialog(&stage).as_deref(), Some("3 items had problems"));
    for n in 0..3 {
        let Trouble { path, why } = trouble(n);
        assert!(stage.has_text(&path) && stage.has_text(&why));
    }
    stage.key("enter");
    assert_eq!(dialog(&stage), None);
    assert_eq!(stage.window.next_work(), None);
    end(&mut stage, 5000, 1000);
    stage.click("Show all");
    let title = "5,000 items had problems";
    assert_eq!(dialog(&stage).as_deref(), Some(title));
    assert!(stage.has_text("The first 1,000 are listed"));
    assert!(
        !stage.has_text("reason 999"),
        "only the rows in view are made"
    );
    let mut tree = stage.ui.access_tree().into_iter();
    let first = tree.find(|n| n.label == "reason 0");
    let pos = first.expect("the first row").bounds.center();
    stage.ui.dispatch(Event::Scroll {
        pos,
        delta: point(0., 100_000.),
    });
    stage.frame();
    assert!(stage.has_text("reason 999"));
    stage.key("escape");
    assert_eq!(dialog(&stage), None);
}

#[test]
fn a_long_path_and_a_long_reason_are_listed_in_full() {
    let mut stage = Stage::new(Mode::List);
    let long = Trouble {
        path: format!("/home/{}/a.jpg", "one-long-name".repeat(15)),
        why: "the disk says something that takes many words, ".repeat(5) + "and stops",
    };
    let short = Trouble {
        path: "/home/b.txt".into(),
        why: "it is not there any more".into(),
    };
    let outcome = Outcome {
        words: "Nothing deleted".into(),
        troubles: Troubles {
            count: 2,
            list: vec![long.clone(), short.clone()],
        },
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.frame();
    stage.click("Show all");
    let tree = stage.ui.access_tree();
    let height = |words: &str| {
        let node = tree.iter().find(|n| n.label == words);
        node.expect("it is listed").bounds.h
    };
    assert!(height(&long.path) > 1.5 * height(&short.path));
    assert!(height(&long.why) > 1.5 * height(&short.why));
}

#[test]
fn what_could_not_be_done_can_be_listed_beside_a_folder_that_does_not_open() {
    let trouble = Trouble {
        path: "/home/a.jpg".into(),
        why: "it is not there any more".into(),
    };
    for (count, title) in [(1, "1 item had problems"), (2, "2 items had problems")] {
        let mut stage = Stage::new(Mode::List);
        stage.window.working(&mut stage.ui, "Copying 4 items, 45%");
        stage.window.visit("/gone");
        stage.settle();
        let outcome = Outcome {
            words: format!("Copied {} of 4 items to Work", 4 - count),
            undo: Some(7),
            troubles: Troubles {
                count,
                list: vec![trouble.clone(); count],
            },
            ..Outcome::default()
        };
        stage.window.worked(&mut stage.ui, outcome);
        stage.frame();
        assert!(stage.has_text("No such folder"));
        assert!(stage.node(Role::Button, "Undo").is_none(), "of what?");
        stage.click("Show all");
        assert_eq!(dialog(&stage).as_deref(), Some(title));
    }
}

#[test]
fn what_is_said_during_the_work_is_not_lost_when_the_work_ends() {
    let mut stage = Stage::new(Mode::List);
    stage.window.working(&mut stage.ui, "Copying 2 items, 99%");
    stage.window.say(&mut stage.ui, "Oryn is not updated");
    let outcome = Outcome {
        words: "Copied 2 items to Work".into(),
        undo: Some(7),
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.frame();
    assert!(stage.has_text("Copied 2 items to Work. Oryn is not updated"));
    stage.click("Undo");
    assert_eq!(stage.window.next_work(), Some(Work::Undo(Some(7))));
    assert!(!stage.has_text("Copied 2 items to Work. Oryn is not updated"));
}

#[test]
fn what_was_made_in_a_folder_that_is_still_opening_is_selected_too() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/home/Work");
    let late = stage.window.next_list().expect("asked");
    let outcome = Outcome {
        words: "Copied".into(),
        made: Some(selected("/home/Work", &["new.txt"])),
        ..Outcome::default()
    };
    stage.disk[3].1.push("new.txt".into());
    stage.window.worked(&mut stage.ui, outcome);
    // It was read before the file was there.
    let before = folder("/home/Work", &[]);
    stage.window.listed(&mut stage.ui, late.ticket, Ok(before));
    stage.settle();
    assert_eq!(stage.selected(), ["new.txt"]);
    assert!(stage.has_text("Copied"), "the words stay");
}

#[test]
fn what_was_made_is_selected_once_it_is_listed() {
    let mut stage = Stage::new(Mode::List);
    let made = |folder: &str, names: &[&str]| Outcome {
        words: "Copied".into(),
        undo: Some(7),
        made: Some(selected(folder, names)),
        ..Outcome::default()
    };
    stage.disk[1].1.extend(["d.txt".into(), "e.txt".into()]);
    let outcome = made("/home", &["e.txt", "d.txt"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert_eq!(stage.selected(), ["d.txt", "e.txt"]);
    assert!(stage.has_text("Copied"), "the words stay");
    stage.key_with("down", SHIFT);
    // Its folder is not on the screen.
    stage.click("a.jpg");
    let outcome = made("/home/Work", &["x"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert_eq!(stage.selected(), ["a.jpg"]);
    // The files were there already, and the listing brings nothing new.
    let outcome = made("/home", &["b.txt"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert_eq!(stage.selected(), ["b.txt"]);
    // A user who goes on is not called back.
    let outcome = made("/home", &["c.pdf"]);
    stage.window.worked(&mut stage.ui, outcome);
    stage.press(stage.middle("a.jpg"));
    stage.settle();
    assert_eq!(stage.selected(), ["a.jpg"]);
}

#[test]
fn files_whose_names_are_taken_are_asked_about_one_by_one_or_all_at_once() {
    let mut stage = Stage::new(Mode::List);
    stage.window.ask(&mut stage.ui, clashes());
    stage.settle();
    assert!(stage.has_text("2 of 5 items are already in Work"));
    let newer: Vec<_> = stage.ui.access_tree();
    let newer: Vec<_> = newer.iter().filter(|n| n.label == "Newer").collect();
    assert_eq!(newer.len(), 2);
    assert!(newer[0].bounds.x < 480. && newer[1].bounds.x > 480.);
    let press = |stage: &mut Stage, group: &str, nth: usize, label: &str| {
        let tree = stage.ui.access_tree();
        let groups = tree.iter().filter(|n| n.label == group);
        let group = groups.map(|n| n.id).nth(nth).expect("the group");
        let mut buttons = tree.iter();
        let button = buttons.find(|n| n.parent == Some(group) && n.label == label);
        let button = button.expect("the choice");
        assert_eq!(button.value, AccessValue::Toggled(false), "{label}");
        stage.click_at(button.bounds.center());
    };
    press(&mut stage, "For all files", 0, "Replace");
    assert!(stage.has_text(&format!("What is replaced goes to the {TRASH}.")));
    press(&mut stage, "What to do", 1, "Skip");
    stage.click("Copy 4 items");
    let settled = Work::Settle(Some(vec![Choice::Replace, Choice::Skip]));
    assert_eq!(stage.window.next_work(), Some(settled));
    assert_eq!(dialog(&stage), None);
}

#[test]
fn a_question_waits_for_the_dialog_that_is_open_and_escape_answers_it() {
    let mut stage = Stage::new(Mode::List);
    stage.key("f7");
    stage.window.ask(&mut stage.ui, clashes());
    stage.settle();
    assert_eq!(dialog(&stage).as_deref(), Some("New folder"));
    stage.key("escape");
    assert_eq!(dialog(&stage).as_deref(), Some("Files with the same name"));
    stage.key("escape");
    assert_eq!(stage.window.next_work(), Some(Work::Settle(None)));
    assert_eq!(stage.window.next_work(), None);
    // Return is for the button that copies.
    stage.window.ask(&mut stage.ui, clashes());
    stage.settle();
    stage.key("enter");
    let both = Work::Settle(Some(vec![Choice::KeepBoth; 2]));
    assert_eq!(stage.window.next_work(), Some(both));
}

#[test]
fn the_question_whether_to_quit_stands_above_the_others() {
    let mut stage = Stage::new(Mode::Grid);
    stage.window.ask(&mut stage.ui, clashes());
    stage.frame();
    let below = dialog(&stage);
    assert!(below.is_some());
    assert!(stage.window.ask_to_quit(&mut stage.ui, Unfinished::Work));
    assert!(
        !stage.window.ask_to_quit(&mut stage.ui, Unfinished::Work),
        "it is open"
    );
    stage.settle();
    let quit = stage.button("Quit").bounds;
    assert!(quit.bottom() < stage.ui.viewport().h, "{quit:?}");
    stage.key("escape");
    assert_eq!(dialog(&stage), below, "the other question still stands");
    assert_eq!(stage.window.next_work(), None);
    assert!(stage.window.ask_to_quit(&mut stage.ui, Unfinished::Work));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), Some(Work::Quit));
}

#[test]
fn the_button_for_the_update_is_there_while_it_is_offered() {
    let mut stage = Stage::new(Mode::Grid);
    assert!(!stage.has_text("Update to 1.2.3"));
    let offer = Some("Update to 1.2.3".to_string());
    stage.window.offer_update(&mut stage.ui, offer);
    let view = stage.window.view();
    stage.window.set_view(&mut stage.ui, view);
    stage.frame();
    stage.click("Update to 1.2.3");
    assert_eq!(stage.window.next_work(), Some(Work::Update));
    stage.window.offer_update(&mut stage.ui, None);
    stage.frame();
    assert!(!stage.has_text("Update to 1.2.3"));
}

#[test]
fn a_new_look_asks_no_question_twice_and_leaves_none_open() {
    let mut stage = Stage::new(Mode::List);
    stage.window.ask(&mut stage.ui, clashes());
    stage.settle();
    let view = stage.window.view();
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert_eq!(dialog(&stage), None);
    assert_eq!(stage.window.next_work(), Some(Work::Settle(None)));
}

/// The titles in the menu of a file.
fn titles(stage: &mut Stage, name: &str) -> Vec<String> {
    let at = stage.middle(name);
    stage.press_with(PointerButton::Secondary, at);
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.role == Role::MenuItem);
    stage.key("escape");
    tree.into_iter().map(|n| n.label).collect()
}

#[test]
fn the_menu_compares_two_files_in_the_order_on_the_screen() {
    let mut stage = Stage::new(Mode::List);
    let compares = |stage: &mut Stage, name: &str| {
        let titles = titles(stage, name);
        titles.iter().any(|title| title == "Compare files")
    };
    assert!(!compares(&mut stage, "c.pdf"), "one file");
    stage.click_with("a.jpg", COMMAND);
    assert!(compares(&mut stage, "c.pdf"));
    let at = stage.middle("c.pdf");
    stage.press_with(PointerButton::Secondary, at);
    let item = stage.node(Role::MenuItem, "Compare files");
    stage.click_at(item.expect("the item").bounds.center());
    let place = |name: &str| Place::Inside {
        parent: "/home".into(),
        name: name.into(),
    };
    let right = Work::Compare([place("a.jpg"), place("c.pdf")]);
    assert_eq!(stage.window.next_work(), Some(right));
    stage.click_with("b.txt", COMMAND);
    assert!(!compares(&mut stage, "c.pdf"), "three files");
    stage.click("a.jpg");
    stage.click_with("Work", COMMAND);
    assert!(!compares(&mut stage, "a.jpg"), "a folder");
}

#[test]
fn what_is_done_beside_a_copy_is_told_with_it_and_can_be_undone() {
    let mut stage = Stage::new(Mode::List);
    let outcome = Outcome {
        words: "Made the folder New".into(),
        undo: Some(7),
        ..Outcome::default()
    };
    stage.window.working(&mut stage.ui, "Copying 2 items, 45%");
    stage.window.worked(&mut stage.ui, outcome);
    stage.window.working(&mut stage.ui, "Copying 2 items, 46%");
    stage.frame();
    assert!(stage.has_text("Made the folder New. Copying 2 items, 46%"));
    assert!(stage.node(Role::Button, "Stop").is_some());
    stage.click("Undo");
    assert_eq!(stage.window.next_work(), Some(Work::Undo(Some(7))));
    assert!(stage.has_text("Copying 2 items, 46%"), "it is read by now");
    assert!(stage.node(Role::Button, "Undo").is_none());
}

#[test]
fn work_can_be_paused_and_goes_on() {
    let mut stage = Stage::new(Mode::List);
    let shows = |stage: &Stage, label| stage.node(Role::Button, label).is_some();
    stage.window.working(&mut stage.ui, "Copying 2 items, 45%");
    stage.frame();
    assert!(!shows(&stage, "Continue"));
    stage.click("Pause");
    assert_eq!(stage.window.next_work(), Some(Work::Pause(true)));
    stage
        .window
        .paused(&mut stage.ui, "Paused: Copying 2 items, 45%");
    stage.frame();
    assert!(shows(&stage, "Stop") && !shows(&stage, "Pause"));
    stage.click("Continue");
    assert_eq!(stage.window.next_work(), Some(Work::Pause(false)));
}

#[test]
fn what_failed_can_be_tried_again_once() {
    let mut stage = Stage::new(Mode::List);
    let again = Again {
        files: vec!["/home/b.txt".into()],
        to: "/home/Work".into(),
        moves: true,
        checks: None,
    };
    let outcome = Outcome {
        words: "Nothing moved. b.txt: the disk is full".into(),
        again: Some(again.clone()),
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    stage.click("Try again");
    assert_eq!(stage.window.next_work(), Some(Work::Again(again)));
    stage.settle();
    assert!(stage.node(Role::Button, "Try again").is_none());
}

#[test]
fn all_works_are_in_a_list_where_each_can_be_paused_and_stopped() {
    let mut stage = Stage::new(Mode::List);
    let running = |job, words: &str, stage| Running {
        job,
        words: words.into(),
        files: "x.txt".into(),
        stage,
    };
    let mut works = vec![
        running(3, "Copying 2 items to Work, 45%", Phase::Runs),
        running(4, "Moving b.txt", Phase::Waits),
    ];
    stage.window.working(&mut stage.ui, "Copying 2 items, 45%");
    stage.window.set_works(&mut stage.ui, works[..1].to_vec());
    stage.frame();
    assert!(stage.node(Role::Button, "Show all").is_none());
    stage.window.set_works(&mut stage.ui, works.clone());
    stage.frame();
    stage.click("Show all");
    assert_eq!(dialog(&stage).as_deref(), Some("Work on files"));
    assert!(stage.has_text("Moving b.txt") && stage.has_text("x.txt. Waiting"));
    let press = |stage: &mut Stage, label: &str, last: bool| {
        let mut tree = stage.ui.access_tree();
        let list = tree.iter().find(|n| n.label == "Moving b.txt");
        let top = list.map_or(0., |n| n.bounds.y - 200.);
        tree.retain(|n| n.role == Role::Button && n.label == label && n.bounds.y > top);
        tree.retain(|n| n.bounds.y < 700.);
        let node = if last {
            tree.pop()
        } else {
            tree.into_iter().next()
        };
        stage.click_at(node.expect("the button").bounds.center());
        stage.window.next_work()
    };
    let paused = press(&mut stage, "Pause", false);
    assert_eq!(paused, Some(Work::PauseWork(3, true)));
    works[0].stage = Phase::Paused;
    stage.window.set_works(&mut stage.ui, works.clone());
    stage.frame();
    assert!(stage.has_text("x.txt. Paused"));
    let goes_on = press(&mut stage, "Continue", false);
    assert_eq!(goes_on, Some(Work::PauseWork(3, false)));
    assert_eq!(press(&mut stage, "Stop", true), Some(Work::StopWork(4)));
    stage.window.set_works(&mut stage.ui, works[..1].to_vec());
    stage.frame();
    assert!(!stage.has_text("Moving b.txt") && dialog(&stage).is_some());
    stage.window.set_works(&mut stage.ui, Vec::new());
    stage.frame();
    assert_eq!(dialog(&stage), None);
}

#[test]
fn a_question_comes_in_place_of_the_list_of_works() {
    let mut stage = Stage::new(Mode::List);
    let works = [1, 2].map(|job| Running {
        job,
        words: format!("Copying {job}"),
        files: String::new(),
        stage: Phase::Waits,
    });
    stage.window.working(&mut stage.ui, "Copying");
    stage.window.set_works(&mut stage.ui, works.to_vec());
    stage.frame();
    stage.click("Show all");
    stage.key("escape");
    assert_eq!(dialog(&stage), None);
    stage.click("Show all");
    stage.window.ask(&mut stage.ui, clashes());
    stage.frame();
    assert!(dialog(&stage).is_some_and(|label| label != "Work on files"));
}
