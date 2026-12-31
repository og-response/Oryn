use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

use super::*;

const MANY: Duration = Duration::from_secs(20);
const MOMENT: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Fake {
    drives: Mutex<Vec<(String, PathBuf)>>,
    rooms: Mutex<Vec<(PathBuf, Option<Disk>)>>,
    slow: Mutex<Option<Receiver<()>>>,
    calls: Mutex<Vec<String>>,
}

impl Drives for Fake {
    fn list(&self) -> Vec<(String, PathBuf)> {
        self.calls.lock().unwrap().push("list".into());
        self.drives.lock().unwrap().clone()
    }

    fn room(&self, drive: &Path) -> Option<Disk> {
        self.calls.lock().unwrap().push(drive.display().to_string());
        if drive == Path::new("/slow") {
            let gate = self.slow.lock().unwrap().take();
            gate.inspect(|gate| gate.recv().unwrap());
        }
        let rooms = self.rooms.lock().unwrap();
        rooms.iter().find(|(path, _)| path == drive)?.1
    }
}

struct Bench {
    board: Board,
    fake: Arc<Fake>,
    outbox: Outbox,
    answers: Receiver<Answer>,
    now: Instant,
}

fn disk(free: u64) -> Option<Disk> {
    Some(Disk { free, total: 100 })
}

fn drive(name: &str) -> (String, PathBuf) {
    (name.into(), format!("/{name}").into())
}

impl Bench {
    fn new(names: &[&str]) -> Bench {
        let (sender, answers) = channel();
        let fake = Arc::new(Fake::default());
        let mut board = Board::new("system".into(), "/system".into());
        board.begin(Some(fake.clone()));
        let bench = Bench {
            board,
            fake,
            outbox: Outbox {
                sender,
                wake: || {},
            },
            answers,
            now: Instant::now(),
        };
        bench.have(names);
        for name in names {
            bench.fill(name, disk(10));
        }
        bench
    }

    fn have(&self, names: &[&str]) {
        *self.fake.drives.lock().unwrap() = names.iter().map(|name| drive(name)).collect();
    }

    fn fill(&self, name: &str, room: Option<Disk>) {
        let mut rooms = self.fake.rooms.lock().unwrap();
        let path = drive(name).1;
        rooms.retain(|(known, _)| *known != path);
        rooms.push((path, room));
    }

    fn hold(&self) -> Sender<()> {
        let (open, gate) = channel();
        *self.fake.slow.lock().unwrap() = Some(gate);
        open
    }

    fn look(&mut self) -> Option<Instant> {
        self.board.look(&self.outbox, self.now)
    }

    fn later(&mut self) {
        self.now += REST;
        assert_eq!(self.look(), None);
    }

    fn take(&mut self, wait: Duration) -> Option<bool> {
        Some(match self.answers.recv_timeout(wait).ok()? {
            Answer::Drives(drives) => self.board.listed(&self.outbox, drives),
            Answer::Room(path, room) => self.board.measured(&path, room),
            _ => unreachable!(),
        })
    }

    fn settle(&mut self, held: &[&str]) {
        let held = BTreeSet::from_iter(held.iter().map(|name| drive(name).1));
        while self.board.listing || self.board.asked != held {
            assert!(self.take(MANY).is_some(), "no answer");
        }
    }

    fn known(&self) -> Vec<(&str, Option<u64>)> {
        let known = self.board.known.iter();
        let known = known.map(|drive| (&drive.name[..], drive.room.map(|room| room.free)));
        known.collect()
    }

    fn calls(&self) -> Vec<String> {
        let mut calls = std::mem::take(&mut *self.fake.calls.lock().unwrap());
        calls.sort();
        calls
    }
}

#[test]
fn drives_come_with_their_room() {
    let mut bench = Bench::new(&["system", "stick"]);
    assert_eq!(bench.known(), [("system", None)]);
    assert_eq!(bench.look(), None);
    bench.settle(&[]);
    assert_eq!(bench.known(), [("system", Some(10)), ("stick", Some(10))]);
    assert_eq!(bench.calls(), ["/stick", "/system", "list"]);
}

#[test]
fn nothing_is_asked_again_before_its_time() {
    let mut bench = Bench::new(&["system"]);
    bench.look();
    bench.settle(&[]);
    bench.calls();
    bench.now += REST / 2;
    assert_eq!(bench.look(), None);
    assert!(bench.calls().is_empty());
    bench.board.expire();
    let due = bench.now + REST / 2;
    assert_eq!(bench.look(), Some(due));
    assert!(bench.calls().is_empty());
    bench.board.look_at_once();
    assert_eq!(bench.look(), None);
    bench.settle(&[]);
    assert_eq!(bench.calls(), ["/system", "list"]);
    assert_eq!(bench.look(), None);
}

#[test]
fn only_what_changed_is_news() {
    let mut bench = Bench::new(&["system"]);
    bench.look();
    bench.settle(&[]);
    bench.later();
    assert_eq!([bench.take(MANY), bench.take(MANY)], [Some(false); 2]);
    bench.fill("system", disk(7));
    bench.later();
    let news = [bench.take(MANY), bench.take(MANY)];
    assert_eq!(news.iter().filter(|news| **news == Some(true)).count(), 1);
    assert_eq!(bench.known(), [("system", Some(7))]);
}

#[test]
fn a_drive_that_does_not_answer_holds_up_nothing_and_is_asked_once() {
    let mut bench = Bench::new(&["system", "slow"]);
    let open = bench.hold();
    bench.look();
    bench.settle(&["slow"]);
    assert_eq!(bench.known(), [("system", Some(10)), ("slow", None)]);
    bench.fill("system", disk(5));
    bench.later();
    bench.settle(&["slow"]);
    assert_eq!(bench.known(), [("system", Some(5)), ("slow", None)]);
    open.send(()).unwrap();
    bench.settle(&[]);
    assert_eq!(bench.known(), [("system", Some(5)), ("slow", Some(10))]);
    let calls = bench.calls();
    assert_eq!(calls.iter().filter(|call| *call == "/slow").count(), 1);
}

#[test]
fn a_drive_that_is_gone_goes_and_its_late_answer_is_nothing() {
    let mut bench = Bench::new(&["system", "slow"]);
    let open = bench.hold();
    bench.look();
    bench.settle(&["slow"]);
    bench.have(&["system"]);
    bench.later();
    bench.settle(&["slow"]);
    assert_eq!(bench.known(), [("system", Some(10))]);
    open.send(()).unwrap();
    assert_eq!(bench.take(MANY), Some(false));
    bench.settle(&[]);
    assert_eq!(bench.known(), [("system", Some(10))]);
}

#[test]
fn another_drive_in_the_same_place_does_not_have_the_old_room() {
    let mut bench = Bench::new(&["system"]);
    bench.look();
    bench.settle(&[]);
    bench.fill("system", None);
    *bench.fake.drives.lock().unwrap() = vec![("new".into(), "/system".into())];
    bench.later();
    bench.settle(&[]);
    assert_eq!(bench.known(), [("new", None)]);
}

#[test]
fn without_a_source_nothing_is_asked() {
    let mut bench = Bench::new(&["system"]);
    bench.board.begin(None);
    bench.board.expire();
    assert_eq!(bench.look(), None);
    assert_eq!(bench.take(MOMENT), None);
    assert_eq!(bench.known(), [("system", None)]);
}
