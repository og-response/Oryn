use std::fs;

use super::super::Task;
use super::super::tests::{Room, desk};
use super::*;

#[test]
fn links_go_beside_the_files_and_undo_takes_only_them() {
    let room = Room::new(&["a.tar.gz", "Set/", "Set/in.txt", "a.tar link.gz"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let outcome = desk.work(Task::Link(room.paths(&["a.tar.gz", "Set", "gone"])));
    let words = "Made 2 of 3 links. gone: it is not there any more";
    assert_eq!(outcome.words, words);
    let made = vec!["a.tar link 2.gz".into(), "Set link".into()];
    assert_eq!(outcome.made, selected(&room.0, made));
    let target = fs::read_link(room.at("a.tar link 2.gz")).expect("a link");
    assert_eq!(target, room.at("a.tar.gz"));
    assert!(room.at("Set link/in.txt").exists(), "it leads there");
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), before);
}

#[test]
fn nothing_is_linked_after_a_stop_or_without_files() {
    let room = Room::new(&["a.txt"]);
    let (desk, _) = desk(None);
    assert_eq!(desk.work(Task::Link(Vec::new())).words, "No link was made");
    desk.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let outcome = desk.work(Task::Link(room.paths(&["a.txt"])));
    assert_eq!((outcome.undo, room.all()), (None, vec!["a.txt".into()]));
}

#[test]
fn a_link_that_the_system_forbids_says_why() {
    let error = explained(io::Error::from_raw_os_error(1314)).to_string();
    assert_eq!(error.contains("Developer Mode"), cfg!(windows));
}
