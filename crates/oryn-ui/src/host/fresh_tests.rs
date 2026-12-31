use super::super::Task;
use super::super::remake::tests::{Paints, able};
use super::super::tests::{Room, desk};
use super::*;

fn file(room: &Room, name: &str) -> Task {
    Task::NewFile {
        folder: room.0.clone(),
        name: name.into(),
    }
}

fn gather(room: &Room, names: &[&str], name: &str) -> Task {
    Task::Gather {
        files: room.paths(names),
        name: name.into(),
    }
}

#[test]
fn a_new_file_never_replaces_one_and_can_be_taken_back() {
    let room = Room::new(&["a.txt"]);
    let (desk, _) = desk(None);
    let outcome = desk.work(file(&room, "a.txt"));
    assert_eq!(outcome.words, "Cannot make a.txt: the name is taken");
    assert_eq!((outcome.undo, room.all()), (None, vec!["a.txt".into()]));
    let outcome = desk.work(file(&room, "Ёлка.txt"));
    assert_eq!(outcome.words, "Made the file Ёлка.txt");
    assert_eq!(outcome.made, selected(&room.0, vec!["Ёлка.txt".into()]));
    assert_eq!(fs::read(room.at("Ёлка.txt")).expect("it is there"), b"");
    desk.work(Task::Undo(None));
    assert_eq!(room.all(), ["a.txt"]);
}

#[test]
fn a_pasted_text_gets_a_free_name_and_can_be_taken_back() {
    let room = Room::new(&["Pasted text.txt", "Pasted text 2.txt/"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let text = |folder: PathBuf| Task::PasteAsFile {
        folder,
        pasted: Pasted::Text("héllo\nworld".into()),
    };
    let outcome = desk.work(text(room.0.clone()));
    assert_eq!(outcome.words, "Made the file Pasted text 3.txt");
    let made = vec!["Pasted text 3.txt".into()];
    assert_eq!(outcome.made, selected(&room.0, made));
    let read = fs::read_to_string(room.at("Pasted text 3.txt"));
    assert_eq!(read.expect("it is there"), "héllo\nworld");
    desk.work(Task::Undo(outcome.undo));
    assert_eq!(room.all(), before);
    let outcome = desk.work(text(room.at("gone")));
    let words = "Cannot make Pasted text.txt: it is not there any more";
    assert_eq!((outcome.words.as_str(), outcome.undo), (words, None));
}

#[test]
fn a_pasted_picture_becomes_a_png_and_one_that_cannot_be_read_is_told() {
    let room = Room::new(&["Pasted picture.png"]);
    let desk = able(Paints::default());
    let picture = |bytes: &[u8]| Task::PasteAsFile {
        folder: room.0.clone(),
        pasted: Pasted::Picture(bytes.into()),
    };
    let outcome = desk.work(picture(b""));
    let words = "Cannot make Pasted picture.png: it is damaged";
    assert_eq!((outcome.words.as_str(), outcome.undo), (words, None));
    let outcome = desk.work(picture(b"BM"));
    assert_eq!(outcome.words, "Made the file Pasted picture 2.png");
    let made = fs::read(room.at("Pasted picture 2.png"));
    assert_eq!(made.expect("it is there"), b"PNG BM");
    desk.work(Task::Undo(None));
    assert_eq!(room.all(), ["Pasted picture.png"]);
}

#[test]
fn files_go_into_a_new_folder_and_come_back_out_of_it() {
    let room = Room::new(&["a.txt", "b.txt", "c.txt", "Set/"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let outcome = desk.work(gather(&room, &["a.txt", "Set"], "New"));
    assert_eq!(outcome.words, "Moved 2 items to New");
    assert_eq!(outcome.made, selected(&room.0, vec!["New".into()]));
    assert!(room.at("New/a.txt").exists() && room.at("New/Set").is_dir());
    assert!(!room.at("a.txt").exists() && room.at("b.txt").exists());
    desk.work(Task::Undo(None));
    assert_eq!(room.all(), before);
}

#[test]
fn what_cannot_go_into_the_new_folder_is_told() {
    let room = Room::new(&["a.txt"]);
    let (desk, _) = desk(None);
    let outcome = desk.work(gather(&room, &["a.txt", "gone"], "New"));
    let words = "Moved 1 of 2 items to New. gone: it is not there any more";
    assert_eq!(outcome.words, words);
    desk.work(Task::Undo(None));
    assert_eq!(room.all(), ["a.txt"]);
}

#[test]
fn no_folder_stays_when_nothing_went_into_it() {
    let room = Room::new(&["a.txt"]);
    let (desk, _) = desk(None);
    let taken = desk.work(gather(&room, &["a.txt"], "a.txt"));
    assert_eq!(taken.words, "Cannot make a.txt: the name is taken");
    let gone = desk.work(gather(&room, &["gone"], "New"));
    assert_eq!((gone.undo, gone.made), (None, None));
    assert_eq!(desk.work(gather(&room, &[], "New")).undo, None);
    desk.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let stopped = desk.work(gather(&room, &["a.txt"], "New"));
    assert_eq!(stopped.undo, None);
    assert_eq!(room.all(), ["a.txt"]);
}
