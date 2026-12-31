use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::reach::Reach;
use super::tests::{Room, desk};
use super::*;
use crate::host::Utilities;
use crate::{Finding, Job, Print, Seen, Swap};

struct Writes;

impl Utilities for Writes {
    fn run(&self, _: &Job, _: &AtomicBool, _: &mut dyn FnMut(Finding)) {}

    fn may_go(&self, _: &Spares, _: usize) -> Result<(), String> {
        Ok(())
    }

    fn is_as_seen(&self, _: &Path, _: Option<Seen>) -> Result<(), String> {
        Ok(())
    }

    fn rewrite(&self, file: &Rewrite) -> Result<Rewrite, String> {
        let was = fs::read_to_string(&file.path).map_err(|error| error.to_string())?;
        if was.len() as u64 != file.print.len {
            return Err("it changed since".into());
        }
        let new = file.swaps[0].text.clone();
        fs::write(&file.path, &new).unwrap();
        Ok(rewrite(&file.path, new.len(), &was))
    }

    fn list(&self, _: &[Sum]) -> Vec<u8> {
        Vec::new()
    }
}

fn able() -> Desk {
    Desk {
        utilities: Some(Arc::new(Writes)),
        ..desk(None).0
    }
}

fn rewrite(path: &Path, len: usize, text: &str) -> Rewrite {
    let hash = [0; 32];
    Rewrite {
        path: path.into(),
        print: Print {
            len: len as u64,
            hash,
        },
        swaps: vec![Swap {
            at: 0,
            len,
            text: text.into(),
        }],
    }
}

#[test]
fn texts_are_replaced_and_come_back_with_one_undo() {
    let room = Room::new(&["a", "b"]);
    room.write("a", "cat");
    room.write("b", "a cat");
    let before = room.all();
    let desk = able();
    let all = vec![
        rewrite(&room.at("a"), 3, "tiger"),
        rewrite(&room.at("b"), 5, "a tiger"),
    ];

    let outcome = desk.work(Task::Rewrite(all));

    assert_eq!(outcome.words, "Replaced text in 2 files");
    assert_eq!(room.all(), ["a=tiger", "b=a tiger"]);
    let outcome = desk.work(Task::Undo(outcome.undo));
    assert_eq!((&*outcome.words, outcome.undo), ("Undone", None));
    assert_eq!(room.all(), before);
}

#[test]
fn a_file_that_changed_is_told_and_the_others_are_written() {
    let room = Room::new(&["a", "b"]);
    room.write("a", "changed");
    room.write("b", "cat");
    let desk = able();
    let all = vec![
        rewrite(&room.at("a"), 3, "tiger"),
        rewrite(&room.at("b"), 3, "tiger"),
    ];

    let outcome = desk.work(Task::Rewrite(all));

    let words = "Replaced text in 1 of 2 files. a: it changed since";
    assert_eq!(outcome.words, words);
    assert_eq!(room.all(), ["a=changed", "b=tiger"]);
    room.write("b", "changed too");
    let outcome = desk.work(Task::Undo(outcome.undo));
    assert_eq!(outcome.words, "Nothing undone. b: it changed since");
    assert_eq!(room.all(), ["a=changed", "b=changed too"]);
}

#[test]
fn a_stop_or_no_utilities_leave_the_files() {
    let room = Room::new(&["a"]);
    room.write("a", "cat");
    let task = || Task::Rewrite(vec![rewrite(&room.at("a"), 3, "tiger")]);
    let desk = able();
    desk.stop.store(true, Ordering::Relaxed);
    assert_eq!(desk.work(task()).words, "Nothing replaced");
    let (desk, _told) = super::tests::desk(None);
    assert_eq!(desk.work(task()).words, "Nothing replaced");
    assert_eq!(room.all(), ["a=cat"]);
}

#[test]
fn work_on_the_same_file_waits_and_other_work_does_not() {
    let room = Room::new(&["a", "b"]);
    let one = rewrite(&room.at("a"), 0, "");
    let task = Reach::of(&Task::Rewrite(vec![one.clone()]));
    let trash = |path: &str| Reach::of(&Task::Trash(vec![room.at(path)]));
    assert!(task.meets(&trash("a")) && !task.meets(&trash("b")));
    let back = Reach::back(&[Step::Rewritten(one)]);
    assert!(back.meets(&trash("a")) && !back.meets(&trash("b")));
}
