use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::super::Task;
use super::super::tests::{Room, desk};
use super::*;
use crate::Secret;
use crate::host;
use crate::system::trash;

struct Fake {
    stop: Option<Arc<AtomicBool>>,
}

impl Fake {
    fn turn(&self, file: &Path, to: &Path, step: &mut host::Step) -> Result<(), String> {
        fs::write(to, "done").expect("a file");
        assert!(step(1));
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
            assert!(!step(1));
        }
        if name_of(file).starts_with("bad") {
            return Err("The file is damaged".into());
        }
        Ok(())
    }
}

impl Seals for Fake {
    fn seal(
        &self,
        file: &Path,
        to: &Path,
        with: &Seal,
        step: &mut host::Step,
    ) -> Result<(), String> {
        assert!(matches!(with, Seal::Passphrase(secret) if secret.text() == "abc"));
        self.turn(file, to, step)
    }

    fn unseal(
        &self,
        file: &Path,
        to: &Path,
        with: &Unseal,
        step: &mut host::Step,
    ) -> Result<(), String> {
        assert!(matches!(with, Unseal::Passphrase(secret) if secret.text() == "abc"));
        self.turn(file, to, step)
    }
}

fn with(fake: Fake) -> Desk {
    let (desk, _) = desk(None);
    Desk {
        stop: fake.stop.clone().unwrap_or_default(),
        seals: Some(Arc::new(fake)),
        ..desk
    }
}

fn works() -> Desk {
    with(Fake { stop: None })
}

fn encrypt(files: Vec<PathBuf>) -> Task {
    let with = Seal::Passphrase(Secret::new("abc"));
    Task::Encrypt { files, with }
}

fn decrypt(files: Vec<PathBuf>) -> Task {
    let with = Unseal::Passphrase(Secret::new("abc"));
    Task::Decrypt { files, with }
}

fn made(outcome: &Outcome) -> Vec<&str> {
    let made = outcome.made.iter().flat_map(|made| &made.names);
    made.map(String::as_str).collect()
}

#[test]
fn encrypted_copies_are_put_beside_the_files_and_undo_takes_them_away() {
    let room = Room::new(&["a.txt", "a.txt.age", "Set/b.txt"]);
    let before = room.all();
    let desk = works();
    let outcome = desk.work(encrypt(room.paths(&["a.txt", "Set"])));
    assert_eq!(outcome.words, "Encrypted 2 items");
    let mut names = made(&outcome);
    names.sort_unstable();
    assert_eq!(names, ["Set.tar.age", "a 2.txt.age"]);
    assert_eq!(room.all().len(), before.len() + 2);
    let outcome = desk.work(Task::Undo(outcome.undo));
    let words = format!("Undone. The copies are in the {}", trash());
    assert_eq!((outcome.words, room.all()), (words, before));
}

#[test]
fn decrypted_files_get_the_name_from_before() {
    let files = [
        "a.txt.age",
        "a.txt",
        "Set.tar.age",
        "b.tar.gz.age",
        "..age",
        "plain",
    ];
    let room = Room::new(&files);
    let desk = works();
    let outcome = desk.work(decrypt(room.paths(&[
        "a.txt.age",
        "Set.tar.age",
        "b.tar.gz.age",
        "..age",
        "plain",
    ])));
    assert_eq!(outcome.words, "Decrypted 5 files");
    let mut names = made(&outcome);
    names.sort_unstable();
    let right = [
        "Decrypted file",
        "Set.tar",
        "a 2.txt",
        "b.tar.gz",
        "plain 2",
    ];
    assert_eq!(names, right);
}

#[test]
fn a_file_that_fails_leaves_nothing_and_the_others_go_on() {
    let room = Room::new(&["bad.age", "good.age"]);
    let files = room.paths(&["bad.age", "gone.age", "good.age"]);
    let outcome = works().work(decrypt(files));
    let words = "Decrypted 1 of 3 files. bad.age: The file is damaged, and 1 more";
    assert_eq!(outcome.words, words);
    assert_eq!(room.all(), ["bad.age", "good.age", "good=done"]);
    assert_eq!(fs::read_dir(room.at("")).expect("a folder").count(), 4);
}

#[test]
fn work_that_is_stopped_leaves_nothing_half_made() {
    let room = Room::new(&["a", "b"]);
    let stop = Some(Arc::default());
    let desk = with(Fake { stop });
    let outcome = desk.work(encrypt(room.paths(&["a", "b"])));
    assert_eq!((&*outcome.words, outcome.undo), ("Nothing encrypted", None));
    assert_eq!(room.all(), ["a", "b"]);
    assert_eq!(fs::read_dir(room.at("")).expect("a folder").count(), 3);
}

#[test]
fn files_of_two_folders_are_encrypted_each_in_its_own() {
    let room = Room::new(&["In/a", "Out/b"]);
    let outcome = works().work(encrypt(room.paths(&["In/a", "Out/b"])));
    assert_eq!(made(&outcome), ["b.age"]);
    assert!(room.at("In/a.age").exists() && room.at("Out/b.age").exists());
}

#[test]
fn a_window_without_encryption_says_so() {
    let room = Room::new(&["a"]);
    let (desk, _) = desk(None);
    let outcome = desk.work(encrypt(room.paths(&["a"])));
    assert_eq!(outcome.words, "This window does not encrypt files");
    assert_eq!(room.all(), ["a"]);
}
