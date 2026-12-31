use std::sync::atomic::{AtomicBool, AtomicUsize};

use super::*;
use crate::host::shed::{Fake, made_up, pack, puts};

const NEVER: fn(&Path) -> bool = |_| false;

#[derive(Clone, Copy)]
enum Answer {
    Right,
    Other,
}

use Answer::{Other, Right};

struct Room(PathBuf);

impl Room {
    fn new(name: &str) -> Room {
        let room = std::env::temp_dir().join(format!("oryn-locks-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(room.join("in")).expect("a folder");
        fs::create_dir(room.join("to")).expect("a folder");
        fs::write(room.join("in/a.txt"), "alpha").expect("a file");
        pack(&room.join("a.zip"), &room.join("in"));
        Room(room)
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn file(&self) -> Inside {
        Inside {
            archive: self.at("a.zip"),
            folder: String::new(),
            names: vec!["a.txt".into()],
        }
    }

    fn locks(&self, answers: &[Answer]) -> Rig {
        let mut fake = puts(&["b.txt"]);
        let right = made_up();
        fake.password = Some(right.clone());
        let (fake, asked) = (Arc::new(fake), Arc::new(Mutex::new(Vec::new())));
        let (answers, heard) = (answers.to_vec(), asked.clone());
        let ask = move |wanted: Locked, solved: Solver| {
            let mut heard = locked(&heard);
            if let Some(answer) = answers.get(heard.len()) {
                solved.send(Secret::new(&match answer {
                    Answer::Right => right.clone(),
                    Answer::Other => made_up(),
                }));
            }
            heard.push(wanted.entry);
        };
        Rig {
            locks: Locks::new(fake.clone(), Some(&self.at("notes")), || {}, ask),
            fake,
            asked,
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    locks: Locks,
    fake: Arc<Fake>,
    asked: Arc<Mutex<Vec<Option<String>>>>,
}

impl Rig {
    fn times(&self) -> usize {
        locked(&self.asked).len()
    }

    fn knows(&self) -> usize {
        locked(&self.fake.known).len()
    }
}

fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<_> = files
        .map(|file| file.file_name().to_string_lossy().into())
        .collect();
    names.sort();
    names
}

#[test]
fn a_password_is_asked_once_and_forgotten_when_the_archive_is_left() {
    let room = Room::new("once");
    let rig = room.locks(&[Right]);
    let zip = room.at("a.zip");
    assert_eq!(rig.locks.list(&zip, "").expect("its files").len(), 1);
    let step = &mut |_| true;
    let taken = rig.locks.take_out(&room.file(), &room.at("to"), step);
    assert_eq!(taken, Ok(Troubles::default()));
    assert_eq!(rig.times(), 1);
    rig.locks.sweep(|archive| archive == zip);
    assert_eq!(rig.knows(), 1);
    let hold = rig.locks.hold(&zip);
    rig.locks.sweep(NEVER);
    assert_eq!(rig.knows(), 1, "something still needs it");
    drop(hold);
    rig.locks.sweep(NEVER);
    assert_eq!(rig.knows(), 0);
    assert!(rig.locks.list(&zip, "").is_err());
    assert_eq!(rig.times(), 2);
}

#[test]
fn a_file_with_another_password_is_asked_for_and_starts_anew() {
    let room = Room::new("anew");
    let rig = room.locks(&[Other, Right]);
    let step = &mut |_| true;
    let done = rig.locks.extract(&room.at("a.zip"), &room.at("to"), step);
    assert_eq!(done, Ok(Troubles::default()));
    assert_eq!(names(&room.at("to")), ["b.txt"], "nothing half made stays");
    assert_eq!(*locked(&rig.asked), [None, Some("a.txt".into())]);
}

#[test]
fn an_archive_stays_locked_when_no_password_is_given() {
    let room = Room::new("no");
    let rig = room.locks(&[]);
    let why = rig.locks.list(&room.at("a.zip"), "");
    assert_eq!(why, Err("it is locked with a password".into()));
    let step = &mut |_| true;
    let done = rig.locks.extract(&room.at("a.zip"), &room.at("to"), step);
    assert!(matches!(done, Err(Refusal::Locked(_))));
    assert!(names(&room.at("to")).is_empty());
    assert_eq!(rig.knows(), 0);
}

#[test]
fn many_that_wait_for_one_password_ask_once() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    let room = Room::new("many");
    let mut fake = puts(&[]);
    let right = made_up();
    fake.password = Some(right.clone());
    let ask = move |_, solved: Solver| {
        ASKED.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(50));
        solved.send(Secret::new(&right));
    };
    let locks = Locks::new(Arc::new(fake), None, || {}, ask);
    let zip = room.at("a.zip");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| assert!(locks.list(&zip, "").is_ok()));
        }
    });
    assert_eq!(ASKED.load(Ordering::Relaxed), 1);
}

#[test]
fn a_stop_ends_the_wait_for_a_password_and_for_the_turn() {
    let room = Room::new("stopped");
    let mut fake = puts(&[]);
    fake.password = Some(made_up());
    let (asks, asked) = std::sync::mpsc::channel();
    let ask = move |_, solver: Solver| asks.send(solver).expect("it is heard");
    let locks = Locks::new(Arc::new(fake), None, || {}, ask);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let work = |to: &'static str| {
            let step = &mut |_| !stop.load(Ordering::Relaxed);
            let done = locks.extract(&room.at("a.zip"), &room.at(to), step);
            assert!(matches!(done, Err(Refusal::Locked(_))));
        };
        scope.spawn(move || work("to"));
        let solver = asked.recv().expect("a question");
        scope.spawn(move || work("in"));
        assert!(solver.is_awaited());
        std::thread::sleep(LOOK * 2);
        assert!(asked.try_recv().is_err(), "one question at a time");
        stop.store(true, Ordering::Relaxed);
        while solver.is_awaited() {
            std::thread::sleep(LOOK / 10);
        }
    });
}

#[test]
fn copies_of_a_locked_archive_go_when_it_is_left() {
    let room = Room::new("copies");
    let rig = room.locks(&[Right, Right]);
    let (zip, usual) = (room.at("a.zip"), || Shelf::at(room.at("usual")));
    let open = || {
        let shelf = rig.locks.shelf(&zip, usual()).expect("a shelf");
        let taken = shelf.take(&rig.locks, &room.file()).expect("a file");
        rig.locks.keep(&zip, taken.place());
        taken.keep().remove(0)
    };
    let first = open();
    assert!(
        first.starts_with(room.at("notes/unlocked")),
        "already locked"
    );
    let second = open();
    assert!(second.starts_with(room.at("notes/unlocked")));
    rig.locks.sweep(|_| true);
    assert!(first.exists() && second.exists());
    clear(&room.at("notes"));
    assert!(second.exists(), "a running Oryn has it");
    rig.locks.sweep(NEVER);
    assert!(!first.exists() && !second.exists());

    let third = open();
    rig.locks.close();
    assert!(!third.exists() && rig.knows() == 0);
    assert!(names(&room.at("notes/unlocked")).is_empty());
}

#[test]
fn copies_that_a_broken_off_oryn_left_go_at_the_next_start() {
    let room = Room::new("left");
    let den = Den::new(&room.at("notes/unlocked")).expect("a den");
    let folder = den.folder.clone();
    fs::write(folder.join("a.txt"), "alpha").expect("a file");
    clear(&room.at("notes"));
    assert!(folder.join("a.txt").exists());
    drop(den);
    clear(&room.at("notes"));
    assert!(!folder.exists());
}

#[test]
fn an_archive_without_a_password_is_never_asked_about() {
    let room = Room::new("plain");
    let locks = Locks::new(
        Arc::new(puts(&[])),
        Some(&room.at("file")),
        || {},
        |_, _| panic!("it is not locked"),
    );
    let zip = room.at("a.zip");
    let (files, new) = ([room.at("in/a.txt")], room.at("new.zip"));
    let password = Secret::new(&made_up());
    let step = &mut |_| true;
    let made = locks.compress(&files, &new, Packing::default(), Some(&password), step);
    assert_eq!(made, Ok(()));
    assert_eq!(fs::read(&new).expect("a file"), b"a.txt Normal locked");
    assert!(locks.list(&zip, "").is_ok() && !locks.is_locked(&zip));
    let shelf = locks.shelf(&zip, Shelf::at(room.at("usual")));
    let taken = shelf.expect("a shelf").take(&locks, &room.file());
    let taken = taken.expect("a file");
    locks.keep(&zip, taken.place());
    let file = taken.keep().remove(0);
    locks.sweep(NEVER);
    assert!(file.exists(), "it may still be open in a program");
}

#[test]
fn a_den_that_cannot_be_made_is_told() {
    let room = Room::new("nowhere");
    let mut rig = room.locks(&[Right]);
    fs::write(room.at("notes"), "").expect("a file");
    rig.locks
        .remember(&room.at("a.zip"), &Secret::new(&made_up()));
    rig.locks.forget(&room.at("a.zip"));
    rig.locks.list(&room.at("a.zip"), "").expect("its files");
    rig.locks.root = room.at("notes/unlocked");
    let shelf = rig
        .locks
        .shelf(&room.at("a.zip"), Shelf::at(room.at("usual")));
    assert!(shelf.is_err());
}
