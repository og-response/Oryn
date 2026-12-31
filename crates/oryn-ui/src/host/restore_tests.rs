use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::reach::{Disks, Reach};
use super::tests::{Room, desk, to_trash};
use super::{Desk, News, Task};
use crate::host::TrashCan;
use crate::system::trash;
use crate::{Choice, Stamp, Thrown};

#[derive(Default)]
struct Notes(Mutex<Vec<(PathBuf, PathBuf)>>);

impl TrashCan for Notes {
    fn note(&self, before: &Path, now: &Path) {
        self.0.lock().unwrap().push((before.into(), now.into()));
    }

    fn is_as_listed(&self, item: &Thrown) -> Result<(), String> {
        match item.name.contains("other") {
            true => Err("it changed since".into()),
            false => Ok(()),
        }
    }
}

fn able(choices: Option<Vec<Choice>>) -> (Desk, std::sync::mpsc::Receiver<News>) {
    let (desk, told) = desk(choices);
    let can = Some(Arc::<Notes>::default() as Arc<dyn TrashCan>);
    (Desk { can, ..desk }, told)
}

fn thrown(place: &Path, text: &str) -> Thrown {
    fs::write(place, text).unwrap();
    Thrown {
        path: to_trash(place).unwrap(),
        name: place.file_name().unwrap().to_string_lossy().into(),
        place: Some(place.into()),
        gone: 1,
        folder: false,
        size: text.len() as u64,
        inside: None,
        stamp: Stamp::default(),
    }
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn files_go_back_to_folders_that_are_gone_and_undo_throws_them_away_again() {
    let room = Room::new(&["Work/In/x"]);
    let folder = room.at("Work/In");
    let items = vec![
        thrown(&folder.join("a.txt"), "a"),
        thrown(&folder.join("b.txt"), "b"),
    ];
    fs::remove_dir_all(room.at("Work")).unwrap();
    let (desk, told) = able(None);

    let outcome = desk.work(Task::Restore(items));

    assert_eq!(outcome.words, "Restored 2 items");
    assert_eq!(outcome.made.unwrap().names, ["a.txt", "b.txt"]);
    assert_eq!(text(&folder.join("b.txt")), "b");
    assert!(!told.try_iter().any(|news| matches!(news, News::Ask(_))));
    let back = desk.work(Task::Undo(outcome.undo));
    let right = format!("Undone. The items are back in the {}", trash());
    assert_eq!(back.words, right);
    assert!(!room.at("Work").exists());
    assert_eq!(desk.work(Task::Redo(None)).words, "Redone");
    assert_eq!(text(&folder.join("a.txt")), "a");
    assert_eq!(desk.work(Task::Undo(None)).words, right);
}

#[test]
fn a_taken_name_is_asked_about_and_what_is_replaced_goes_to_the_trash() {
    let room = Room::new(&["a.txt", "b.txt", "c.txt"]);
    let items = |text: &str| {
        ["a.txt", "b.txt", "c.txt"].map(|name| {
            let place = room.at(name);
            let aside = room.at("aside");
            fs::rename(&place, &aside).unwrap();
            let item = thrown(&place, text);
            fs::rename(aside, place).unwrap();
            item
        })
    };
    let choices = vec![Choice::Replace, Choice::KeepBoth, Choice::Skip];
    let (desk, told) = able(Some(choices));

    let outcome = desk.work(Task::Restore(items("old").into()));

    let asked = told.try_iter().find_map(|news| match news {
        News::Ask(clashes) => Some(clashes),
        _ => None,
    });
    let asked = asked.expect("a question");
    assert_eq!((asked.count, &asked.from[..]), (3, trash()));
    assert_eq!(asked.files.len(), 3);
    assert_eq!(outcome.words, "Restored 2 items");
    let texts = ["a.txt", "b.txt", "b 2.txt", "c.txt"].map(|name| text(&room.at(name)));
    let there = text(&room.at("c.txt"));
    assert_eq!([&texts[0][..], &texts[2]], ["old", "old"]);
    assert_eq!([&texts[1][..], &there], ["b.txt", "c.txt"]);
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(text(&room.at("a.txt")), "a.txt");
    assert!(!room.at("b 2.txt").exists());

    let (desk, _told) = able(None);
    let items = items("old");
    let outcome = desk.work(Task::Restore(items.clone().into()));
    assert_eq!(outcome.words, "Nothing restored");
    assert!(items.iter().all(|item| item.path.exists()));
}

#[test]
fn two_files_from_one_place_both_come_back() {
    let room = Room::new(&["x"]);
    let place = room.at("a.txt");
    let items = vec![thrown(&place, "new"), thrown(&place, "old")];
    let (desk, _told) = able(None);
    let outcome = desk.work(Task::Restore(items));
    assert_eq!(outcome.words, "Restored 2 items");
    assert_eq!(text(&place), "new");
    assert_eq!(text(&room.at("a 2.txt")), "old");
}

#[test]
fn what_changed_since_it_was_listed_stays_where_it_is() {
    let room = Room::new(&["x"]);
    let items = vec![
        thrown(&room.at("other"), "1"),
        thrown(&room.at("mine"), "2"),
    ];
    let words = |deed: &str| format!("{deed} 1 of 2 items. other: it changed since");
    let (desk, _told) = able(None);

    let outcome = desk.work(Task::Restore(items.clone()));
    assert_eq!(outcome.words, words("Restored"));
    assert!(items[0].path.exists() && room.at("mine").exists());

    let items = vec![items[0].clone(), thrown(&room.at("mine"), "2")];
    let outcome = desk.work(Task::Purge(items.clone()));
    assert!(outcome.words.starts_with("Deleted 1 of 2 items. "));
    assert!(outcome.words.ends_with("other: it changed since"));
    assert_eq!(outcome.undo, None);
    assert!(items[0].path.exists() && !items[1].path.exists());
}

#[test]
fn nothing_is_touched_when_nobody_can_check_it() {
    let room = Room::new(&["x"]);
    let item = thrown(&room.at("a"), "a");
    let desk = desk(None).0;
    let outcome = desk.work(Task::Restore(vec![item.clone()]));
    let why = "there is nothing that can check it";
    assert_eq!(outcome.words, format!("Nothing restored. a: {why}"));
    desk.work(Task::Purge(vec![item.clone()]));
    assert!(item.path.exists());
}

#[test]
fn the_trash_is_told_where_a_file_was() {
    let room = Room::new(&["a", "b"]);
    let notes = Arc::<Notes>::default();
    let desk = Desk {
        can: Some(notes.clone()),
        ..desk(None).0
    };
    desk.work(Task::Trash(room.paths(&["a"])));
    let told = notes.0.lock().unwrap();
    assert_eq!(told[0].0, room.at("a"));
    assert!(told[0].1.exists());
}

#[test]
fn a_restore_waits_for_what_is_done_at_the_old_place() {
    let room = Room::new(&["x"]);
    let item = thrown(&room.at("a"), "a");
    let there = Reach::of(&Task::Trash(vec![room.at("a")]));
    let bin = Reach::of(&Task::Purge(vec![item.clone()]));
    let task = Task::Restore(vec![item]);
    let reach = Reach::of(&task);
    assert!(reach.meets(&there) && reach.meets(&bin) && !bin.meets(&there));
    assert!(Disks::of(&task).is_empty());
    assert!(task.can_be_undone());
    assert_eq!(task.words(), "Restoring 1 item");
    assert_eq!(task.files(), "a");
}
