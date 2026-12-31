use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::tests::{Room, desk};
use super::*;
use crate::host::Utilities;
use crate::{Finding, Job, Rewrite, Seen, SumKind, Twin};

#[derive(Default)]
struct Pretended(Arc<AtomicBool>);

impl Utilities for Pretended {
    fn run(&self, _: &Job, _: &AtomicBool, _: &mut dyn FnMut(Finding)) {}

    fn may_go(&self, spares: &Spares, index: usize) -> Result<(), String> {
        let last = spares.paths()[index].ends_with("last");
        self.0.store(last, Ordering::Relaxed);
        match spares.paths()[index].ends_with("changed") {
            true => Err("it changed since".into()),
            false => Ok(()),
        }
    }

    fn is_as_seen(&self, _: &Path, _: Option<Seen>) -> Result<(), String> {
        Ok(())
    }

    fn rewrite(&self, file: &Rewrite) -> Result<Rewrite, String> {
        Ok(file.clone())
    }

    fn list(&self, sums: &[Sum]) -> Vec<u8> {
        sums.iter()
            .flat_map(|sum| sum.name.as_encoded_bytes().to_vec())
            .collect()
    }
}

fn able() -> Desk {
    Desk {
        utilities: Some(Arc::<Pretended>::default()),
        ..desk(None).0
    }
}

fn twins(paths: Vec<PathBuf>) -> Vec<Twin> {
    let twin = |path| Twin {
        path,
        stamp: Default::default(),
    };
    paths.into_iter().map(twin).collect()
}

fn keep(room: &Room, name: &str) -> Task {
    let sum = Sum {
        name: "line".into(),
        kind: SumKind::Sha256,
        value: Ok("aa".into()),
    };
    Task::KeepSums {
        folder: room.at("Set"),
        name: name.into(),
        sums: vec![sum],
    }
}

#[test]
fn spares_go_to_the_trash_together_and_those_that_changed_stay() {
    let room = Room::new(&["a", "b", "changed", "Bare/"]);
    let before = room.all();
    let desk = able();
    let copies = Spares::Copies {
        goes: twins(room.paths(&["changed", "b"])),
        stays: twins(room.paths(&["a"])),
    };
    let task = Task::TrashSpares(vec![copies, Spares::Empty(room.paths(&["Bare"]))]);
    let outcome = desk.work(task);
    let words = format!(
        "Moved 2 of 3 items to the {}. changed: it changed since",
        trash()
    );
    assert_eq!(outcome.words, words);
    assert_eq!(room.all(), ["a", "changed"]);
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), before);
}

#[test]
fn a_stop_while_a_file_is_looked_at_keeps_it() {
    let room = Room::new(&["a", "last", "z"]);
    let mut desk = able();
    desk.utilities = Some(Arc::new(Pretended(desk.stop.clone())));
    let spares = Spares::Empty(room.paths(&["a", "last", "z"]));
    desk.work(Task::TrashSpares(vec![spares]));
    assert_eq!(room.all(), ["last", "z"]);
}

#[test]
fn a_checksum_file_never_takes_the_place_of_another() {
    let room = Room::new(&["Set/a.sha256"]);
    let desk = able();
    let outcome = desk.work(keep(&room, "a.sha256"));
    assert_eq!(outcome.words, "Made a 2.sha256");
    let right = ["Set/", "Set/a 2.sha256=line", "Set/a.sha256"];
    assert_eq!(room.all(), right);
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), ["Set/", "Set/a.sha256"]);
    let outcome = desk.work(keep(&room, "b.sha256"));
    assert_eq!(outcome.words, "Made b.sha256");
    let outcome = desk.work(keep(&room, "no/b"));
    assert!(outcome.words.starts_with("Cannot make no/b: "));
}

#[test]
fn a_window_without_utilities_changes_nothing() {
    let room = Room::new(&["Set/a"]);
    let (desk, _told) = desk(None);
    let outcome = desk.work(keep(&room, "a.sha256"));
    assert_eq!(outcome.words, "Nothing was made");
    let spares = Spares::Empty(room.paths(&["Set"]));
    let outcome = desk.work(Task::TrashSpares(vec![spares]));
    assert_eq!(outcome.words, "Nothing moved");
    assert_eq!(room.all(), ["Set/", "Set/a"]);
}
