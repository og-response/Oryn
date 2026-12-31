use std::fs;
use std::sync::mpsc::Receiver;

use super::super::tests::{Room, to_trash};
use super::*;
use crate::{Change, Remake, Seal, Secret, Unseal};

fn worker(permit: Option<Permit>) -> (Worker, Receiver<News>) {
    worker_that_tells(permit, |said| !matches!(said, News::Works(_)))
}

fn worker_that_tells(permit: Option<Permit>, keeps: fn(&News) -> bool) -> (Worker, Receiver<News>) {
    let (news, told) = channel();
    let mut worker = Worker::start(
        None,
        Tools {
            permit,
            ..Tools::default()
        },
        Arc::default(),
        move |said| {
            if keeps(&said) {
                let _ = news.send(said);
            }
        },
    );
    let crew = Arc::get_mut(&mut worker.crew).expect("nothing runs yet");
    crew.trash = to_trash;
    (worker, told)
}

fn answer(told: &Receiver<News>) -> News {
    loop {
        let said = told.recv_timeout(Duration::from_secs(20)).expect("news");
        if !matches!(said, News::Working { .. }) {
            return said;
        }
    }
}

fn done(told: &Receiver<News>) -> String {
    match answer(told) {
        News::Done(outcome) => outcome.words,
        other => panic!("{other:?}"),
    }
}

fn make(room: &Room, name: &str) -> Task {
    Task::NewFolder {
        folder: room.at(""),
        name: name.into(),
    }
}

fn rename(room: &Room, old: &str, new: &str) -> Task {
    Task::Rename {
        folder: room.at(""),
        names: vec![(old.into(), new.into())],
    }
}

fn asking(room: &Room) -> (Worker, Receiver<News>) {
    let (worker, told) = worker(None);
    worker.ask(room.put(&["a.txt"], "Work", false));
    assert!(matches!(answer(&told), News::Ask(_)));
    (worker, told)
}

fn room() -> Room {
    Room::new(&["Work/a.txt", "a.txt", "b.txt"])
}

#[test]
fn small_work_is_done_while_a_copy_goes_on() {
    let room = room();
    let (worker, told) = asking(&room);
    worker.ask(make(&room, "New"));
    assert_eq!(done(&told), "Made the folder New");
    worker.ask(rename(&room, "b.txt", "c.txt"));
    assert_eq!(done(&told), "Renamed b.txt to c.txt");
    worker.ask(Task::Delete(room.paths(&["c.txt"])));
    assert_eq!(done(&told), "Deleted 1 item");
    assert!(worker.is_busy(), "the copy waits for an answer");
    worker.settle(Some(vec![Choice::KeepBoth]));
    assert_eq!(done(&told), "Copied 1 item to Work");
    assert!(!worker.is_busy() && room.at("Work/a 2.txt").exists());
    worker.close();
}

#[test]
fn work_on_the_folder_of_a_copy_and_a_second_copy_wait_for_the_first() {
    let room = room();
    let (worker, told) = asking(&room);
    worker.ask(rename(&room, "Work", "Play"));
    worker.ask(room.put(&["b.txt"], "", false));
    let silence = Duration::from_millis(80);
    assert!(told.recv_timeout(silence).is_err());
    assert!(room.at("Work").exists());
    worker.settle(None);
    let mut words: Vec<_> = (0..3).map(|_| done(&told)).collect();
    assert_eq!(words.remove(0), "Nothing copied");
    assert!(words.contains(&"Renamed Work to Play".into()));
    assert!(room.at("Play/a.txt").exists() && room.at("b 2.txt").exists());
    worker.close();
}

#[test]
fn undo_takes_back_the_last_thing_that_is_done_but_nothing_before_a_copy_that_goes_on() {
    let room = room();
    let (worker, told) = worker(None);
    worker.ask(make(&room, "One"));
    done(&told);
    worker.ask(room.put(&["a.txt"], "Work", false));
    assert!(matches!(answer(&told), News::Ask(_)));
    worker.ask(Task::Undo(None));
    assert_eq!(done(&told), UNFINISHED);
    assert!(room.at("One").exists());
    worker.ask(make(&room, "Two"));
    worker.ask(Task::Undo(None));
    assert_eq!(done(&told), "Made the folder Two");
    assert_eq!(done(&told), "Undone");
    assert!(room.at("One").exists() && !room.at("Two").exists());
    worker.ask(Task::Undo(Some(1)));
    assert_eq!(done(&told), "Undone", "its own button names it");
    worker.settle(Some(vec![Choice::KeepBoth]));
    assert_eq!(done(&told), "Copied 1 item to Work");
    worker.ask(Task::Undo(None));
    assert!(done(&told).starts_with("Undone. The copy is in the"));
    for (task, words) in [(Task::Redo(None), "Redone"), (Task::Undo(None), "Undone")] {
        worker.ask(task);
        assert!(done(&told).starts_with(words));
    }
    worker.ask(Task::Undo(None));
    assert_eq!(done(&told), "There is nothing to undo");
    worker.close();
}

#[test]
fn a_stop_ends_the_work_that_is_shown_and_no_other() {
    let room = Room::new(&["a", "b"]);
    let slow: Permit = Arc::new(|path, _, told| while told(path, Some(Ok(()))) {});
    let (worker, told) = worker(Some(slow));
    let change = |name| Task::Permit(room.paths(&[name]), Change::default());
    let shown = |told: &Receiver<News>| loop {
        match told.recv_timeout(Duration::from_secs(20)).expect("news") {
            News::Working { job, words, .. } if words.ends_with("1 more to do") => return job,
            _ => {}
        }
    };
    worker.ask(change("a"));
    worker.ask(change("b"));
    assert_eq!(shown(&told), 1);
    worker.stop(1);
    assert!(done(&told).starts_with("Changed"));
    let next = told.recv_timeout(Duration::from_secs(20)).expect("news");
    assert!(matches!(next, News::Working { job: 2, .. }), "{next:?}");
    assert!(worker.is_busy());
    worker.stop(1);
    worker.stop(2);
    assert!(done(&told).starts_with("Changed"));
    worker.close();
}

#[test]
fn work_that_breaks_is_told_and_the_next_one_goes_on() {
    let room = Room::new(&["a"]);
    let (worker, told) = worker(Some(Arc::new(|_, _, _| panic!("on purpose"))));
    worker.ask(Task::Permit(room.paths(&["a"]), Change::default()));
    assert_eq!(done(&told), BROKEN);
    assert!(!worker.is_busy());
    worker.ask(Task::Trash(room.paths(&["a"])));
    assert!(done(&told).starts_with("Moved 1 item"));
    worker.close();
}

#[test]
fn the_board_shows_the_oldest_work_and_says_the_same_only_once() {
    let (news, told) = channel();
    let board = Board::new(move |said| {
        let _ = news.send(said);
    });
    let working = |job, words: &str| News::Working {
        job,
        words: words.into(),
        paused: false,
    };
    board.show(2, "B".into(), 0);
    board.show(1, "A".into(), 1);
    board.show(2, "B, 5%".into(), 1);
    board.end(1, Outcome::default(), 0);
    board.end(2, Outcome::default(), 0);
    let said: Vec<_> = told.try_iter().collect();
    let right = [
        working(2, "B"),
        working(1, "A. 2 more to do"),
        News::Done(Outcome::default()),
        working(2, "B, 5%"),
        News::Done(Outcome::default()),
    ];
    assert_eq!(said, right);
}

#[test]
fn a_question_ends_with_the_program() {
    let room = room();
    let (worker, _told) = asking(&room);
    let start = Instant::now();
    worker.close();
    assert!(start.elapsed() < PARTING, "all have ended");
    assert_eq!(fs::read_dir(room.at("Work")).expect("it").count(), 1);
}

#[test]
fn nothing_begins_after_the_close() {
    let room = room();
    let (worker, told) = asking(&room);
    worker.ask(room.put(&["b.txt"], "", false));
    worker.close();
    assert!(!room.at("b 2.txt").exists());
    let ended = |said: &News| matches!(said, News::Done(_));
    assert_eq!(told.try_iter().filter(ended).count(), 1, "the first one");
}

#[test]
fn a_crowd_of_works_is_done_by_a_few_threads() {
    let room = room();
    let (worker, told) = worker(None);
    let (number, stop) = worker.crew.queue.join(true);
    let first = worker.crew.queue.turn(number, stop);
    let all = 3 * HANDS;
    for i in 0..all {
        worker.ask(make(&room, &i.to_string()));
    }
    let hired = locked(&worker.crew.roster).hands;
    assert_eq!((hired, worker.crew.queue.waiting()), (HANDS, all + 1));
    drop(first);
    let mut words: Vec<_> = (0..all).map(|_| done(&told)).collect();
    words.sort();
    let mut right: Vec<_> = (0..all).map(|i| format!("Made the folder {i}")).collect();
    right.sort();
    assert_eq!(words, right);
}

#[test]
fn work_without_a_thread_is_told_unless_another_thread_can_take_it() {
    let room = room();
    let (worker, told) = worker(None);
    let error = io::Error::other("no more threads");
    assert!(worker.crew.enlist(make(&room, "a")) && worker.crew.enlist(make(&room, "b")));
    worker.crew.dismiss(&error);
    assert!(worker.is_busy() && told.try_recv().is_err());
    worker.crew.dismiss(&error);
    for _ in 0..2 {
        assert_eq!(done(&told), "Nothing was done: no more threads");
    }
    assert!(!worker.is_busy());
    worker.ask(make(&room, "c"));
    assert_eq!(done(&told), "Made the folder c");
}

#[test]
fn a_paused_copy_waits_and_lets_others_on_the_disk_go() {
    let (go, waits) = channel::<()>();
    let waits = Mutex::new(waits);
    let permit: Permit = Arc::new(move |file: &Path, _, told: &mut crate::host::Permitted| {
        let _ = locked(&waits).recv_timeout(Duration::from_secs(20));
        while told(file, None) {
            thread::sleep(Duration::from_millis(5));
        }
    });
    let (worker, told) = worker(Some(permit));
    let room = Room::new(&["a"]);
    worker.pause(7, true);
    worker.ask(Task::Permit(room.paths(&["a"]), Change::default()));
    go.send(()).expect("it listens");
    let next = || match told.recv_timeout(Duration::from_secs(20)).expect("news") {
        News::Working { words, paused, .. } => (words, paused),
        other => panic!("{other:?}"),
    };
    assert!(!next().1);
    worker.pause(1, true);
    let mut said = next();
    while !said.1 {
        said = next();
    }
    assert!(said.0.starts_with("Paused: "), "{}", said.0);
    worker.pause(1, false);
    assert!(!next().1);
    worker.pause(1, true);
    worker.stop(1);
    assert!(matches!(answer(&told), News::Done(_)));
    worker.close();
}

#[test]
fn several_works_are_listed_and_one_that_waits_can_be_left_out() {
    let (worker, told) = worker_that_tells(None, |said| matches!(said, News::Works(_)));
    let busy = worker.crew.queue.join(true).0;
    let turn = worker.crew.queue.turn(busy, Arc::default());
    let room = Room::new(&["a", "b", "to/"]);
    turn.claim(Reach::of(&room.put(&["a"], "to", false)));
    worker.ask(room.put(&["a"], "to", false));
    worker.ask(room.put(&["a", "b"], "to", true));
    let next = || match told.recv_timeout(Duration::from_secs(20)).expect("news") {
        News::Works(list) => list,
        other => panic!("{other:?}"),
    };
    let row = |job, words: &str, files: &str| Running {
        job,
        words: words.into(),
        files: files.into(),
        stage: Phase::Waits,
    };
    let (first, second) = (
        row(2, "Copying 1 item to to", "a"),
        row(3, "Moving 2 items to to", "a, …"),
    );
    assert_eq!(next(), [first, second.clone()]);
    worker.stop(2);
    assert_eq!(next(), [second]);
    worker.stop(3);
    assert_eq!(next(), []);
    drop(turn);
    worker.close();
    assert_eq!(room.all(), ["a", "b", "to/"]);
}

#[test]
fn every_work_has_words_for_the_list() {
    let files = |count| vec![PathBuf::from("/x/a"); count];
    let to = PathBuf::from("/x");
    for (task, words) in [
        (Task::Extract(files(2)), "Extracting 2 items"),
        (
            Task::Encrypt {
                files: files(2),
                with: Seal::Passphrase(Secret::new("abc")),
            },
            "Encrypting 2 items",
        ),
        (
            Task::Decrypt {
                files: files(1),
                with: Unseal::Passphrase(Secret::new("abc")),
            },
            "Decrypting 1 file",
        ),
        (
            Task::Split {
                file: "/x/a".into(),
                size: 1,
            },
            "Splitting a",
        ),
        (Task::Join("/x/a".into()), "Joining a"),
        (Task::Link(files(1)), "Making 1 link"),
        (
            Task::PasteAsFile {
                folder: to.clone(),
                pasted: crate::host::work::Pasted::Text("a".into()),
            },
            "Making Pasted text",
        ),
        (
            Task::NewFile {
                folder: to.clone(),
                name: "a.txt".into(),
            },
            "Making a.txt",
        ),
        (
            Task::Gather {
                files: files(2),
                name: "Set".into(),
            },
            "Moving 2 items to Set",
        ),
        (
            Task::Remake(vec!["/x/a.png".into()], Remake::default()),
            "Making 1 picture",
        ),
        (Task::TrashSpares(vec![]), "Moving 0 items to the"),
        (Task::Trash(files(1)), "Moving 1 item to the"),
        (Task::Sync(vec![]), "Syncing 0 items"),
        (Task::Rewrite(vec![]), "Replacing text in 0 files"),
        (Task::Undo(None), "Undoing"),
        (Task::Redo(None), "Redoing"),
        (
            Task::NewFolder {
                folder: to.clone(),
                name: "New".into(),
            },
            "Making New",
        ),
        (
            Task::Rename {
                folder: to,
                names: vec![],
            },
            "Renaming 0 items",
        ),
        (Task::Delete(files(1)), "Deleting 1 item"),
        (Task::Permit(files(1), Change::default()), "Changing 1 item"),
    ] {
        assert!(task.words().starts_with(words), "{}", task.words());
    }
}
