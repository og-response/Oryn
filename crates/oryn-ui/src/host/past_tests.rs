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
        |room| Task::NewText {
            folder: room.0.clone(),
            text: "x".into(),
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
