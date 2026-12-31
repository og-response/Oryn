use std::fs::{self, File};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use super::super::Task;
use super::super::reach::Reach;
use super::super::tests::{Room, desk};
use super::*;
use crate::host::Dates;

struct Plain;

impl Dates for Plain {
    fn time_of(&self, at: Moment) -> Result<SystemTime, String> {
        match at.year {
            0 => Err("There is no such day".into()),
            year => Ok(UNIX_EPOCH + Duration::from_secs(year as u64 * 1000)),
        }
    }

    fn set(&self, path: &Path, at: SystemTime) -> io::Result<SystemTime> {
        let file = match path.is_dir() {
            true => File::open(path)?,
            false => File::options().write(true).open(path)?,
        };
        file.set_modified(at)?;
        date_of(path)
    }
}

fn year(year: i32) -> Moment {
    Moment {
        year,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    }
}

fn able() -> Desk {
    Desk {
        dates: Some(Arc::new(Plain)),
        ..desk(None).0
    }
}

#[test]
fn dates_change_and_come_back_unless_the_file_changed_since() {
    let room = Room::new(&["a", "b"]);
    let desk = able();
    let old = ["a", "b"].map(|name| date_of(&room.at(name)).unwrap());
    let files = room.paths(&["a", "gone", "b"]);

    let outcome = desk.work(Task::Date(files, year(2024)));

    let words = "Changed the dates of 2 of 3 items. gone: it is not there any more";
    assert_eq!(outcome.words, words);
    let new = UNIX_EPOCH + Duration::from_secs(2_024_000);
    assert_eq!(date_of(&room.at("a")).unwrap(), new);
    let later = new + Duration::from_secs(60);
    Plain.set(&room.at("b"), later).unwrap();
    let outcome = desk.work(Task::Undo(outcome.undo));
    let words = "Undone 1 of 2 items. b: it changed since";
    assert_eq!(outcome.words, words);
    assert_eq!(date_of(&room.at("a")).unwrap(), old[0]);
    assert_eq!(date_of(&room.at("b")).unwrap(), later);
    assert_eq!(desk.work(Task::Redo(None)).words, "Redone");
    assert_eq!(date_of(&room.at("a")).unwrap(), new);
}

#[test]
fn the_date_that_a_file_has_already_needs_no_undo() {
    let room = Room::new(&["a"]);
    let desk = able();
    let change = |at| desk.work(Task::Date(room.paths(&["a"]), year(at)));
    assert!(change(2024).undo.is_some());
    let outcome = change(2024);
    assert_eq!(outcome.words, "Changed the date of 1 item");
    assert_eq!(outcome.undo, None);
    assert_eq!(change(0).words, "There is no such day");
}

#[test]
fn nothing_changes_after_a_stop_or_without_a_way_to_do_it() {
    let room = Room::new(&["a"]);
    let before = date_of(&room.at("a")).unwrap();
    let task = || Task::Date(room.paths(&["a"]), year(2024));
    let nothing = "No date was changed";
    assert_eq!(desk(None).0.work(task()).words, nothing);
    let desk = able();
    desk.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(desk.work(task()).words, nothing);
    assert_eq!(date_of(&room.at("a")).unwrap(), before);
    fs::remove_file(room.at("a")).unwrap();
}

#[test]
fn a_change_of_a_date_and_its_undo_wait_for_other_work_on_the_file() {
    let room = Room::new(&["a"]);
    let one = Reach::of(&Task::Date(room.paths(&["a"]), year(2024)));
    let step = Step::Dated {
        path: room.at("a"),
        before: UNIX_EPOCH,
        after: UNIX_EPOCH,
    };
    assert!(one.meets(&Reach::back(&[step])));
}

#[cfg(unix)]
#[test]
fn the_date_of_a_folder_is_set_again_after_what_was_done_in_it() {
    let room = Room::new(&["a", "Work/x"]);
    let desk = able();
    let time = |name: &str| date_of(&room.at(name)).expect("it has one");
    desk.work(Task::NewFolder {
        folder: room.0.clone(),
        name: "New".into(),
    });
    desk.work(room.put(&["a"], "Work", true));
    for at in [year(1), year(2)] {
        desk.work(Task::Date(room.paths(&["New", "Work"]), at));
    }
    for _ in 0..4 {
        assert!(desk.work(Task::Undo(None)).words.starts_with("Undone"));
    }
    std::thread::sleep(Duration::from_millis(20));
    for _ in 0..4 {
        assert_eq!(desk.work(Task::Redo(None)).words, "Redone");
    }
    let set = UNIX_EPOCH + Duration::from_secs(2000);
    assert_eq!([time("New"), time("Work")], [set; 2]);
}
