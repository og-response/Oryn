use super::super::Task;
use super::super::tests::{Room, desk};
use super::*;
use crate::Choice;

fn rename_all(room: &Room, names: &[(&str, &str)]) -> Task {
    Task::Rename {
        folder: room.0.clone(),
        names: names
            .iter()
            .map(|&(old, new)| (old.into(), new.into()))
            .collect(),
    }
}

#[test]
fn what_was_undone_is_done_again_and_undone_again() {
    let files = ["a", "b", "c", "Set/x", "Work/a", "Work/Set/y"];
    let tasks: [fn(&Room) -> Task; 7] = [
        |room| room.put(&["a", "Set"], "Work", false),
        |room| room.put(&["a", "Set"], "Work", true),
        |room| rename_all(room, &[("a", "b"), ("b", "a")]),
        |room| Task::Trash(room.paths(&["a", "Set"])),
        |room| Task::PasteAsFile {
            folder: room.0.clone(),
            pasted: super::super::Pasted::Text("x".into()),
        },
        |room| Task::NewFolder {
            folder: room.0.clone(),
            name: "New".into(),
        },
        |room| Task::Gather {
            files: room.paths(&["a", "b"]),
            name: "New".into(),
        },
    ];
    let names = |outcome: &Outcome| {
        let made = outcome.made.iter().flat_map(|made| made.names.clone());
        made.collect::<HashSet<_>>()
    };
    for task in tasks {
        let room = Room::new(&files);
        let before = room.all();
        let (desk, _) = desk(Some(vec![Choice::Replace]));
        let first = desk.work(task(&room));
        let after = room.all();
        assert_ne!(before, after, "{first:?}");
        for _ in 0..2 {
            let outcome = desk.work(Task::Undo(None));
            assert!(outcome.words.starts_with("Undone"), "{outcome:?}");
            assert_eq!(room.all(), before, "{first:?}");
            let outcome = desk.work(Task::Redo(None));
            assert_eq!(outcome.words, "Redone", "{first:?}");
            assert_eq!(room.all(), after, "{first:?}");
            assert_eq!(names(&outcome), names(&first));
            assert!(outcome.undo.is_some(), "{first:?}");
        }
        let nothing = "There is nothing to redo";
        assert_eq!(desk.work(Task::Redo(None)).words, nothing);
    }
}

#[test]
fn several_things_are_done_again_in_their_order_until_something_new_is_done() {
    let room = Room::new(&["a"]);
    let (desk, _) = desk(None);
    let steps = [("a", "b"), ("b", "c"), ("c", "d")];
    for step in steps {
        desk.work(rename_all(&room, &[step]));
    }
    for (old, _) in steps.iter().rev() {
        desk.work(Task::Undo(None));
        assert!(room.at(old).exists());
    }
    for (_, new) in &steps[..2] {
        desk.work(Task::Redo(None));
        assert!(room.at(new).exists());
    }
    desk.work(Task::Undo(None));
    desk.work(rename_all(&room, &[("b", "e")]));
    let nothing = "There is nothing to redo";
    assert_eq!(desk.work(Task::Redo(None)).words, nothing);
    assert_eq!(desk.work(Task::Redo(Some(1))).words, nothing);
    assert_eq!(room.all(), ["e=a"]);
}

#[test]
fn what_changed_since_is_left_alone_and_the_rest_is_done_again() {
    let room = Room::new(&["a", "b"]);
    let (desk, _) = desk(None);
    desk.work(Task::Trash(room.paths(&["a", "b"])));
    desk.work(Task::Undo(None));
    fs::rename(room.at("a"), room.at("kept")).expect("it goes");
    room.write("a", "another");
    for words in [
        "Redone 1 of 2 items. a: it is another file by now",
        "Nothing redone. a: it is another file by now",
        "There is nothing to redo",
    ] {
        assert_eq!(desk.work(Task::Redo(None)).words, words);
        assert_eq!(room.all(), ["a=another", "kept=a"]);
    }
    assert!(desk.work(Task::Undo(None)).words.starts_with("Undone"));
    assert_eq!(room.all(), ["a=another", "b", "kept=a"]);
}

#[test]
fn names_that_cannot_all_come_again_stay_as_they_are() {
    let room = Room::new(&["a", "b"]);
    let (desk, _) = desk(None);
    desk.work(rename_all(&room, &[("a", "c"), ("b", "d")]));
    desk.work(Task::Undo(None));
    room.write("d", "new");
    let outcome = desk.work(Task::Redo(None));
    assert_eq!(outcome.words, "Nothing redone. b: the name is taken");
    assert_eq!(room.all(), ["a", "b", "d=new"]);
    fs::remove_file(room.at("d")).expect("it goes");
    assert_eq!(desk.work(Task::Redo(None)).words, "Redone");
    assert_eq!(room.all(), ["c=a", "d=b"]);
}

#[test]
fn another_file_with_the_old_name_is_not_moved_again() {
    let tasks: [fn(&Room) -> Task; 2] = [
        |room| rename_all(room, &[("a", "b")]),
        |room| room.put(&["a"], "Work", true),
    ];
    for task in tasks {
        let room = Room::new(&["a", "Work/x"]);
        let (desk, _) = desk(None);
        desk.work(task(&room));
        desk.work(Task::Undo(None));
        fs::rename(room.at("a"), room.at("kept")).expect("it goes");
        room.write("a", "another");
        let words = desk.work(Task::Redo(None)).words;
        assert_eq!(words, "Nothing redone. a: it is another file by now");
        assert_eq!(room.all(), ["Work/", "Work/x", "a=another", "kept=a"]);
    }
}

#[test]
fn nothing_goes_into_another_folder_with_the_name_of_the_new_one() {
    let room = Room::new(&["a", "b"]);
    let (desk, _) = desk(None);
    desk.work(Task::Gather {
        files: room.paths(&["a", "b"]),
        name: "New".into(),
    });
    desk.work(Task::Undo(None));
    room.write("New/x", "x");
    let outcome = desk.work(Task::Redo(None));
    assert!(
        outcome.words.starts_with("Nothing redone. New:"),
        "{outcome:?}"
    );
    assert_eq!(room.all(), ["New/", "New/x=x", "a", "b"]);
    fs::remove_dir_all(room.at("New")).expect("it goes");
    assert_eq!(desk.work(Task::Redo(None)).words, "Redone");
    assert_eq!(room.all(), ["New/", "New/a=a", "New/b=b"]);
}

#[test]
fn what_was_on_its_way_when_something_new_was_done_cannot_be_redone() {
    let nothing = "There is nothing to redo";
    for way in [Way::Undo, Way::Redo] {
        let room = Room::new(&["a", "b"]);
        let (desk, _) = desk(None);
        desk.work(rename_all(&room, &[("a", "c")]));
        if way == Way::Redo {
            desk.work(Task::Undo(None));
        }
        let taken = locked(&desk.past).take(way).expect("it is there");
        desk.work(rename_all(&room, &[("b", "d")]));
        if way == Way::Redo {
            room.write("c", "new");
        }
        let words = desk.walk_names(way, taken).words;
        let told = match way {
            Way::Undo => "Undone",
            Way::Redo => "Nothing redone. a: the name is taken",
        };
        assert_eq!(words, told);
        assert_eq!(desk.work(Task::Redo(None)).words, nothing);
    }
}
