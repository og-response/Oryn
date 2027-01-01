use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;

use super::super::Task;
use super::*;

const SOON: Duration = Duration::from_millis(60);
const LONG: Duration = Duration::from_secs(20);

fn copy(name: &str) -> Task {
    Task::Put {
        files: vec![std::env::temp_dir().join(name)],
        to: std::env::temp_dir(),
        moves: false,
        checks: None,
    }
}

fn trash(name: &str) -> Task {
    Task::Trash(vec![std::env::temp_dir().join(name)])
}

fn join(queue: &Queue, undoable: bool) -> Turn<'_> {
    let (number, stop) = queue.join(undoable);
    queue.turn(number, stop)
}

fn known<'a>(queue: &'a Queue, task: &Task) -> Turn<'a> {
    let turn = join(queue, true);
    turn.claim(Reach::of(task));
    assert!(turn.begin(Disks::of(task)));
    turn
}

fn waits(heard: &Receiver<bool>) {
    let nothing = Err(RecvTimeoutError::Timeout);
    assert_eq!(heard.recv_timeout(SOON), nothing);
}

#[test]
fn copies_on_one_disk_take_turns_and_small_work_passes_them() {
    let queue = Queue::default();
    let first = known(&queue, &copy("a"));
    let second = join(&queue, true);
    second.claim(Reach::of(&copy("b")));
    drop(known(&queue, &trash("c")));
    thread::scope(|scope| {
        let (sender, heard) = channel();
        let second = &second;
        scope.spawn(move || sender.send(second.begin(Disks::of(&copy("b")))));
        waits(&heard);
        assert_eq!(queue.waiting(), 1);
        drop(first);
        assert_eq!(heard.recv_timeout(LONG), Ok(true));
        assert_eq!(queue.waiting(), 0);
    });
}

#[test]
fn work_on_the_same_files_keeps_its_order() {
    let queue = Queue::default();
    let first = known(&queue, &trash("a"));
    let (second, third) = (join(&queue, true), join(&queue, true));
    third.claim(Reach::of(&trash("a")));
    thread::scope(|scope| {
        let (sender, heard) = channel();
        let third = &third;
        scope.spawn(move || sender.send(third.begin(Disks::default())));
        waits(&heard);
        drop(first);
        waits(&heard);
        second.claim(Reach::of(&trash("a")));
        waits(&heard);
        drop(second);
        assert_eq!(heard.recv_timeout(LONG), Ok(true));
    });
}

#[test]
fn a_disk_that_does_not_answer_holds_a_copy_for_a_while_only() {
    let queue = Queue::default();
    let silent = join(&queue, true);
    silent.claim(Reach::of(&copy("a")));
    drop(known(&queue, &trash("b")));
    let start = Instant::now();
    drop(known(&queue, &copy("b")));
    assert!(start.elapsed() >= GRACE - Duration::from_millis(200));
    assert!(queue.is_busy());
    drop(silent);
    assert!(!queue.is_busy());
}

#[test]
fn undo_waits_for_small_work_and_sees_a_large_one() {
    let queue = Queue::default();
    let (large, small) = (known(&queue, &copy("a")), known(&queue, &trash("b")));
    let deletes = join(&queue, false);
    let undo = join(&queue, true);
    thread::scope(|scope| {
        let (sender, heard) = channel();
        let undo = &undo;
        scope.spawn(move || sender.send(undo.wait_for_small_ones()));
        waits(&heard);
        drop(small);
        assert_eq!(heard.recv_timeout(LONG), Ok(true));
    });
    assert!(undo.follows_later_than(large.number - 1));
    assert!(!undo.follows_later_than(large.number));
    drop(deletes);
}

#[test]
fn a_stop_ends_one_work_and_a_close_all() {
    let queue = Queue::default();
    let (first, second) = (known(&queue, &trash("a")), known(&queue, &trash("b")));
    let stopped = |turn: &Turn| turn.stop.load(Ordering::SeqCst);
    queue.stop(second.number);
    queue.stop(99);
    assert!(!stopped(&first) && stopped(&second));
    let late = join(&queue, true);
    late.claim(Reach::of(&trash("a")));
    thread::scope(|scope| {
        let (sender, heard) = channel();
        let late = &late;
        scope.spawn(move || sender.send(late.begin(Disks::default())));
        waits(&heard);
        queue.close();
        assert_eq!(heard.recv_timeout(LONG), Ok(false));
    });
    assert!(stopped(&first) && !late.wait_for_small_ones());
    assert!(!late.begin(Disks::default()));
    let start = Instant::now();
    queue.wait_until_empty(start + SOON);
    assert!(start.elapsed() >= SOON, "they have not left yet");
    drop((first, second, late));
    queue.wait_until_empty(start + LONG);
    assert!(start.elapsed() < LONG);
}

#[test]
fn a_file_without_a_folder_above_it_holds_nobody() {
    let queue = Queue::default();
    drop(known(&queue, &Task::Trash(vec![PathBuf::from("/")])));
    assert!(!queue.is_busy());
}

#[test]
fn work_that_has_ended_holds_the_next_one_until_it_is_told() {
    let queue = Queue::default();
    let first = known(&queue, &trash("a"));
    first.end();
    assert!(!queue.is_busy());
    let second = join(&queue, true);
    assert!(!second.follows_later_than(0));
    second.claim(Reach::of(&trash("a")));
    thread::scope(|scope| {
        let (sender, heard) = channel();
        let second = &second;
        scope.spawn(move || sender.send(second.begin(Disks::default())));
        waits(&heard);
        drop(first);
        assert_eq!(heard.recv_timeout(LONG), Ok(true));
    });
}
