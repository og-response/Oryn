use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::reach::{Disks, Reach};
use super::tests::{Room, desk};
use super::*;
use crate::host::Utilities;
use crate::{Bring, Finding, Half, Job, Rewrite, Seen, Shape, Sum};

struct Looks;

impl Utilities for Looks {
    fn run(&self, _: &Job, _: &AtomicBool, _: &mut dyn FnMut(Finding)) {}

    fn may_go(&self, _: &Spares, _: usize) -> Result<(), String> {
        Ok(())
    }

    fn is_as_seen(&self, path: &Path, seen: Option<Seen>) -> Result<(), String> {
        match facts(path).ok().map(|facts| facts.size) == seen.map(|seen| seen.size) {
            true => Ok(()),
            false => Err("it changed since".into()),
        }
    }

    fn rewrite(&self, file: &Rewrite) -> Result<Rewrite, String> {
        Ok(file.clone())
    }

    fn list(&self, _: &[Sum]) -> Vec<u8> {
        Vec::new()
    }
}

fn able() -> Desk {
    Desk {
        utilities: Some(Arc::new(Looks)),
        ..desk(None).0
    }
}

fn seen(path: &Path) -> Option<Seen> {
    let facts = facts(path).ok()?;
    Some(Seen {
        shape: if facts.folder {
            Shape::Folder
        } else {
            Shape::File
        },
        size: facts.size,
        modified: 0,
        inside: 0,
    })
}

fn bring(room: &Room, from: &str, to: &str) -> Bring {
    let (from, to) = (room.at(from), room.at(to));
    Bring {
        from: seen(&from).map(|seen| Half { path: from, seen }),
        there: seen(&to),
        missing: None,
        to,
    }
}

fn gone(room: &Room, path: &str) -> Bring {
    let to = room.at(path);
    Bring {
        from: None,
        there: seen(&to),
        missing: None,
        to,
    }
}

#[test]
fn files_are_brought_replaced_and_thrown_with_one_undo() {
    let room = Room::new(&["l/a", "l/new/x", "l/new/y", "r/A", "r/old/z", "r/same"]);
    let before = room.all();
    let desk = able();
    let all = vec![
        bring(&room, "l/a", "r/A"),
        bring(&room, "l/new", "r/new"),
        gone(&room, "r/old"),
    ];
    let outcome = desk.work(Task::Sync(all));
    assert_eq!(outcome.words, "Synced 3 items");
    let right = [
        "l/",
        "l/a",
        "l/new/",
        "l/new/x",
        "l/new/y",
        "r/",
        "r/A=l/a",
        "r/new/",
        "r/new/x=l/new/x",
        "r/new/y=l/new/y",
        "r/same",
    ];
    assert_eq!(room.all(), right);
    assert_eq!(room.trashed(), 2);
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), before);
}

#[test]
fn what_changed_since_stays_as_it_is_and_the_rest_goes_on() {
    let room = Room::new(&["l/a", "l/b", "l/c", "r/b", "r/d"]);
    let all = vec![
        bring(&room, "l/a", "r/a"),
        bring(&room, "l/b", "r/b"),
        bring(&room, "l/c", "r/c"),
        gone(&room, "r/d"),
    ];
    room.write("l/a", "longer than before");
    room.write("r/b", "longer than before");
    room.write("r/d", "longer than before");
    let outcome = able().work(Task::Sync(all));
    let words = "Synced 1 of 4 items. a: it changed since, and 2 more";
    assert_eq!(outcome.words, words);
    assert_eq!(room.trashed(), 0);
    assert!(room.all().contains(&"r/c=l/c".into()));
    assert!(!room.at("r/a").exists());
}

#[test]
fn a_file_that_came_meanwhile_is_not_replaced() {
    let room = Room::new(&["l/a", "r/b"]);
    let all = vec![bring(&room, "l/a", "r/a")];
    room.write("r/a", "mine");
    let outcome = able().work(Task::Sync(all));
    assert_eq!(outcome.words, "Nothing synced. a: it changed since");
    assert!(room.all().contains(&"r/a=mine".into()));
}

#[test]
fn a_file_whose_twin_came_meanwhile_is_not_thrown() {
    let room = Room::new(&["l/", "r/a"]);
    let sync = Bring {
        missing: Some(room.at("l/a")),
        ..gone(&room, "r/a")
    };
    room.write("l/a", "mine");
    let outcome = able().work(Task::Sync(vec![sync.clone()]));
    assert_eq!(outcome.words, "Nothing synced. a: it changed since");
    std::fs::remove_file(room.at("l/a")).unwrap();
    let outcome = able().work(Task::Sync(vec![sync]));
    assert_eq!(outcome.words, "Synced 1 item");
}

#[test]
fn a_folder_that_cannot_be_written_to_is_told_and_a_stop_ends_it() {
    let room = Room::new(&["l/a", "l/b", "r/"]);
    let sync = |to: &str| Bring {
        there: None,
        ..bring(&room, "l/a", to)
    };
    let outcome = able().work(Task::Sync(vec![sync("no/a"), sync("r/a")]));
    let words = "Synced 1 of 2 items. no: it is not there any more";
    assert_eq!(outcome.words, words);
    let stopped = able();
    stopped.stop.store(true, Ordering::Relaxed);
    let outcome = stopped.work(Task::Sync(vec![bring(&room, "l/b", "r/b")]));
    assert_eq!(outcome.words, "Nothing synced");
    let outcome = desk(None).0.work(Task::Sync(vec![sync("r/c")]));
    assert_eq!(outcome.words, "Nothing synced");
    assert!(!room.at("r/b").exists() && !room.at("r/c").exists());
}

#[test]
fn work_on_the_same_files_waits() {
    let room = Room::new(&["l/a", "r/a"]);
    let sync = Task::Sync(vec![bring(&room, "l/a", "r/a")]);
    let on = |path: &str| Reach::of(&Task::Trash(vec![room.at(path)]));
    let reach = Reach::of(&sync);
    assert!(reach.meets(&on("l/a")) && reach.meets(&on("r/a")));
    assert!(!reach.meets(&on("r/b")));
    let disks = Disks::of(&sync);
    assert!(!disks.is_empty() && disks.meets(&Disks::of(&sync)));
    let thrown = Task::Sync(vec![gone(&room, "r/a")]);
    assert!(Disks::of(&thrown).is_empty());
}
