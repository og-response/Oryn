use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::super::tests::{Room, desk};
use super::super::{Desk, Task, selected};
use crate::host::Remakes;
use crate::{PictureFormat, Remake};

#[derive(Default)]
pub struct Paints {
    stop_after: Option<usize>,
}

impl Remakes for Paints {
    fn remake(
        &self,
        files: &[PathBuf],
        _: Remake,
        to: &Path,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(usize, Result<(), String>),
    ) {
        for (index, file) in files.iter().enumerate().rev() {
            if file.ends_with("bad.png") {
                tell(index, Err("it is damaged".into()));
                continue;
            }
            fs::write(to.join(index.to_string()), "new").expect("a picture");
            tell(index, Ok(()));
            if self.stop_after == Some(index) {
                stop.store(true, Ordering::Relaxed);
                return;
            }
        }
    }

    fn png(&self, picture: Vec<u8>) -> Result<Vec<u8>, String> {
        match picture.is_empty() {
            true => Err("it is damaged".into()),
            false => Ok([b"PNG ", &picture[..]].concat()),
        }
    }
}

pub fn able(paints: Paints) -> Desk {
    Desk {
        remakes: Some(Arc::new(paints)),
        ..desk(None).0
    }
}

fn task(room: &Room, names: &[&str], how: Remake) -> Task {
    Task::Remake(room.paths(names), how)
}

fn content(room: &Room, name: &str) -> String {
    fs::read_to_string(room.at(name)).expect("the file")
}

#[test]
fn new_pictures_go_beside_the_originals_and_undo_takes_them_away() {
    let room = Room::new(&["a.jpg", "b.gif", "bad.png"]);
    let before = room.all();
    let desk = able(Paints::default());
    let names = ["a.jpg", "b.gif", "bad.png"];
    let outcome = desk.work(task(&room, &names, Remake::default()));
    assert_eq!(
        outcome.words,
        "Made 2 of 3 pictures. bad.png: it is damaged"
    );
    let made = vec!["b.png".into(), "a 2.jpg".into()];
    assert_eq!(outcome.made, selected(&room.0, made));
    assert_eq!(content(&room, "a 2.jpg"), "new");
    assert_eq!(room.all().len(), 5);
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), before);
}

#[test]
fn the_originals_go_to_the_trash_when_they_are_replaced() {
    let room = Room::new(&["a.jpg", "b.webp", "c.webp", "b.png"]);
    let before = room.all();
    let desk = able(Paints::default());
    let how = Remake {
        format: Some(PictureFormat::WebP),
        replace: true,
        ..Remake::default()
    };
    let outcome = desk.work(task(&room, &["a.jpg", "b.png", "c.webp"], how));
    assert_eq!(outcome.words, "Made 3 pictures");
    let right = ["a.webp=new", "b 2.webp=new", "b.webp", "c.webp=new"];
    assert_eq!(room.all(), right);
    assert_eq!(room.trashed(), 3);
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), before);
}

#[test]
fn a_stop_keeps_what_is_made_and_nothing_else() {
    let room = Room::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let paints = Paints {
        stop_after: Some(1),
    };
    let names = ["a.jpg", "b.jpg", "c.jpg"];
    let outcome = able(paints).work(task(&room, &names, Remake::default()));
    assert_eq!(outcome.words, "Made 2 of 3 pictures");
    assert_eq!(room.all().len(), 5);
}

#[test]
fn a_window_that_makes_no_pictures_changes_nothing() {
    let room = Room::new(&["a.jpg"]);
    let (none, _) = desk(None);
    let how = Remake::default();
    let nothing = "No picture was made";
    assert_eq!(none.work(task(&room, &["a.jpg"], how)).words, nothing);
    assert_eq!(
        able(Paints::default()).work(task(&room, &[], how)).words,
        nothing
    );
    let gone = able(Paints::default()).work(task(&room, &["none/a.jpg"], how));
    assert!(gone.words.starts_with(nothing) && gone.words != nothing);
}
