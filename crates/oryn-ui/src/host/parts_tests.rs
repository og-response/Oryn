use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::super::tests::{Room, desk};
use super::super::{Desk, Task, selected};
use crate::host::{Joined, Parts, Step};
use crate::system::trash;

#[derive(Default)]
struct Cuts {
    fails: Option<&'static str>,
    unchecked: bool,
    stop: Arc<AtomicBool>,
    meanwhile: Option<PathBuf>,
}

impl Cuts {
    fn end<T>(&self, done: T) -> Result<T, String> {
        if let Some(path) = &self.meanwhile {
            fs::write(path, "mine").expect("a file");
        }
        self.fails.map_or(Ok(done), |why| Err(why.into()))
    }
}

impl Parts for Cuts {
    fn split(
        &self,
        file: &Path,
        size: u64,
        to: &Path,
        step: &mut Step,
    ) -> Result<Vec<PathBuf>, String> {
        assert!(step(size) || self.stop.load(Ordering::Relaxed));
        let name = file.file_name().expect("a name").to_string_lossy();
        let names =
            ["001", "002", "sha256"].map(|ending| PathBuf::from(format!("{name}.{ending}")));
        for name in &names {
            fs::write(to.join(name), "part").expect("a part");
        }
        self.end(names.into())
    }

    fn weigh(&self, _: &Path) -> u64 {
        8
    }

    fn join(&self, _: &Path, to: &Path, step: &mut Step) -> Result<Joined, String> {
        assert!(step(8) || self.stop.load(Ordering::Relaxed));
        fs::write(to, "whole").expect("a file");
        self.end(Joined {
            parts: 2,
            checked: !self.unchecked,
        })
    }
}

fn with(cuts: Cuts) -> Desk {
    Desk {
        stop: cuts.stop.clone(),
        parts: Some(Arc::new(cuts)),
        ..desk(None).0
    }
}

fn split(room: &Room) -> Task {
    Task::Split {
        file: room.at("a.txt"),
        size: 4,
    }
}

#[test]
fn a_file_is_split_beside_itself_and_undo_takes_the_parts_away() {
    let room = Room::new(&["a.txt"]);
    let before = room.all();
    let desk = with(Cuts::default());
    let outcome = desk.work(split(&room));
    assert_eq!(outcome.words, "Split a.txt into 2 parts");
    let names = ["a.txt.001", "a.txt.002", "a.txt.sha256"];
    assert_eq!(
        outcome.made,
        selected(&room.0, names.map(String::from).into())
    );
    assert_eq!(room.all().len(), 4);
    let outcome = desk.work(Task::Undo(outcome.undo));
    assert_eq!(
        outcome.words,
        format!("Undone. The copies are in the {}", trash())
    );
    assert_eq!((room.all(), room.trashed()), (before, 3));
}

#[test]
fn parts_are_joined_under_a_free_name() {
    let room = Room::new(&["a.txt", "a.txt.001"]);
    let join = || Task::Join(room.at("a.txt.001"));
    let outcome = with(Cuts::default()).work(join());
    assert_eq!(
        outcome.words,
        "Joined 2 parts to a 2.txt. The checksum is right"
    );
    assert_eq!(outcome.made, selected(&room.0, vec!["a 2.txt".into()]));
    assert!(outcome.undo.is_some());
    let unchecked = Cuts {
        unchecked: true,
        ..Cuts::default()
    };
    let outcome = with(unchecked).work(join());
    assert_eq!(
        outcome.words,
        "Joined 2 parts to a 3.txt. There was no checksum to check it with"
    );
}

#[test]
fn what_fails_or_is_stopped_leaves_nothing_half_made() {
    let room = Room::new(&["a.txt", "a.txt.001"]);
    let before = room.all();
    let join = || Task::Join(room.at("a.txt.001"));
    let fails = || Cuts {
        fails: Some("The disk is full"),
        ..Cuts::default()
    };
    let words = with(fails()).work(split(&room)).words;
    assert_eq!(words, "Nothing was split. The disk is full");
    let words = with(fails()).work(join()).words;
    assert_eq!(words, "Nothing was joined. The disk is full");
    let stopped = || Cuts {
        stop: Arc::new(AtomicBool::new(true)),
        ..Cuts::default()
    };
    let outcome = with(stopped()).work(split(&room));
    assert_eq!((&*outcome.words, outcome.undo), ("Nothing was split", None));
    assert_eq!(with(stopped()).work(join()).words, "Nothing was joined");
    assert_eq!(room.all(), before);
}

#[test]
fn a_name_that_is_taken_meanwhile_takes_the_other_parts_back() {
    let room = Room::new(&["a.txt"]);
    let taken = room.at("a.txt.002");
    let desk = with(Cuts {
        meanwhile: Some(taken.clone()),
        ..Cuts::default()
    });
    let outcome = desk.work(split(&room));
    assert!(outcome.words.starts_with("Nothing was split. "));
    assert_eq!(outcome.undo, None);
    assert_eq!(room.all().len(), 2);
    assert_eq!(fs::read_to_string(taken).expect("the file"), "mine");
}

#[test]
fn a_window_that_cannot_split_changes_nothing() {
    let room = Room::new(&["a.txt", "a.txt.002"]);
    let (none, _) = desk(None);
    assert_eq!(none.work(split(&room)).words, "Nothing was split");
    let second = Task::Join(room.at("a.txt.002"));
    let words = with(Cuts::default()).work(second).words;
    assert_eq!(words, "Nothing was joined");
}
