use std::sync::Arc;

use super::super::tests::{Room, desk};
use super::super::{Task, unfinished};
use super::*;
use crate::host::shed::{Fake, fake, pack, puts};
use crate::system::trash;
use crate::{Selected, Trouble};

fn with(archives: Fake) -> Desk {
    Desk {
        stop: archives.stops.clone(),
        archives: Some(Arc::new(archives)),
        ..desk(None).0
    }
}

fn made(room: &Room, names: &[&str]) -> Option<Selected> {
    let names = names.iter().map(|name| name.to_string()).collect();
    selected(&room.0, names)
}

#[test]
fn an_archive_goes_into_a_new_folder_beside_it_and_undo_takes_it_away() {
    let room = Room::new(&["a.tar.gz", "a/"]);
    let before = room.all();
    let desk = with(puts(&["x.txt", "in/y.txt"]));
    let outcome = desk.work(Task::Extract(room.paths(&["a.tar.gz"])));
    assert_eq!(outcome.words, "Extracted 1 item to a 2");
    assert_eq!(outcome.made, made(&room, &["a 2"]));
    let there = [
        "a 2/",
        "a 2/in/",
        "a 2/in/y.txt=in/y.txt",
        "a 2/x.txt=x.txt",
    ];
    assert_eq!(room.all()[..4], there);
    let outcome = desk.work(Task::Undo(outcome.undo));
    assert_eq!(
        outcome.words,
        format!("Undone. The copy is in the {}", trash())
    );
    assert_eq!(room.all(), before);
}

#[test]
fn a_folder_with_the_name_of_the_archive_is_not_put_into_another() {
    let room = Room::new(&["Set.zip"]);
    let desk = with(puts(&["Set/a"]));
    desk.work(Task::Extract(room.paths(&["Set.zip"])));
    assert_eq!(room.all(), ["Set.zip", "Set/", "Set/a"]);
    let room = Room::new(&["Set.zip"]);
    let desk = with(puts(&["Set/a", "b"]));
    desk.work(Task::Extract(room.paths(&["Set.zip"])));
    assert!(room.at("Set/Set/a").exists() && room.at("Set/b").exists());
}

#[test]
fn a_name_of_dots_does_not_lead_out_of_the_folder() {
    let room = Room::new(&["In/...zip", "In/a .zip"]);
    let desk = with(puts(&["x"]));
    let outcome = desk.work(Task::Extract(room.paths(&["In/...zip", "In/a .zip"])));
    assert_eq!(outcome.words, "Extracted 2 items");
    assert!(room.at("In/Archive/x").exists() && room.at("In/a/x").exists());
}

#[test]
fn an_archive_that_fails_leaves_nothing_and_the_others_go_on() {
    let room = Room::new(&["bad.zip", "good.zip", "none.zip", "plain.txt"]);
    let desk = with(fake(|archive, to| {
        let trouble = Trouble {
            path: "pipe".into(),
            why: "a special file".into(),
        };
        if archive.ends_with("none.zip") {
            return Ok(Troubles {
                count: 1,
                list: vec![trouble],
            });
        }
        fs::write(to.join("x"), "x").expect("a file");
        if archive.ends_with("bad.zip") {
            return Err("The disk is full".into());
        }
        Ok(Troubles {
            count: 1,
            list: vec![trouble],
        })
    }));
    let files = room.paths(&["bad.zip", "good.zip", "none.zip", "plain.txt"]);
    let outcome = desk.work(Task::Extract(files));
    let words = "Extracted 1 of 4 items. bad.zip: The disk is full, and 3 more";
    assert_eq!(outcome.words, words);
    let whys: Vec<_> = outcome.troubles.list.iter().map(|t| &t.why[..]).collect();
    let none = "pipe was not extracted, as a special file";
    assert_eq!(
        whys,
        [
            "The disk is full",
            "a special file",
            none,
            "it is no archive"
        ]
    );
    assert!(room.at("good/x").exists());
    assert_eq!(fs::read_dir(&room.0).expect("a folder").count(), 6);
}

#[test]
fn work_that_is_stopped_leaves_nothing_half_made() {
    let room = Room::new(&["a.zip", "b.zip"]);
    let before = room.all();
    let mut archives = puts(&["x"]);
    let stop = archives.stops.clone();
    let presses = stop.clone();
    archives.extract = Box::new(move |_, to| {
        fs::write(to.join("x"), "x").expect("a file");
        presses.store(true, Ordering::Relaxed);
        Err("Cancelled".into())
    });
    let desk = with(archives);
    let outcome = desk.work(Task::Extract(room.paths(&["a.zip", "b.zip"])));
    assert_eq!(
        (&outcome.words[..], outcome.undo),
        ("Nothing extracted", None)
    );
    let compress = || Task::Compress {
        files: room.paths(&["a.zip"]),
        name: "c.zip".into(),
        packing: Packing::default(),
        password: None,
    };
    assert_eq!(desk.work(compress()).words, "Nothing compressed");
    assert_eq!(
        desk.work(Task::Extract(room.paths(&["a.zip"]))).words,
        "Nothing extracted"
    );
    assert_eq!(room.all(), before);
}

#[test]
fn files_go_into_one_archive_with_a_free_name() {
    let room = Room::new(&["a", "b", "c.tar.gz"]);
    let desk = with(puts(&[]));
    let compress = || Task::Compress {
        files: room.paths(&["a", "b"]),
        name: "c.tar.gz".into(),
        packing: Packing::default(),
        password: None,
    };
    let outcome = desk.work(compress());
    assert_eq!(outcome.words, "Compressed 2 items to c 2.tar.gz");
    assert_eq!(outcome.made, made(&room, &["c 2.tar.gz"]));
    assert_eq!(room.all()[2], "c 2.tar.gz=a b Normal");
    desk.work(Task::Undo(None));
    assert_eq!((room.all().len(), room.trashed()), (3, 1));

    let mut archives = puts(&[]);
    archives.fails = Some("Cannot read a");
    let outcome = with(archives).work(compress());
    assert_eq!(outcome.words, "Nothing compressed. Cannot read a");
    assert_eq!(room.all().len(), 3);
}

#[test]
fn a_window_without_archives_says_so() {
    let (desk, _) = desk(None);
    let compress = |files| Task::Compress {
        files,
        name: "a.zip".into(),
        packing: Packing::default(),
        password: None,
    };
    assert_eq!(desk.work(Task::Extract(Vec::new())).words, NO_ARCHIVES);
    assert_eq!(desk.work(compress(Vec::new())).words, NO_ARCHIVES);
    let outcome = with(puts(&[])).work(compress(Vec::new()));
    assert_eq!(outcome.words, "Nothing compressed");
}

#[test]
fn what_a_program_that_was_killed_left_is_cleared() {
    let room = Room::new(&["Work/"]);
    let aside = Aside::new(&room.at("Work"));
    fs::create_dir_all(aside.0.join("in")).expect("a folder");
    let name = name_of(&aside.0);
    let killed = name.replace(&std::process::id().to_string(), "4000000000");
    fs::rename(&aside.0, room.at("Work").join(killed)).expect("another name");
    let notes = room.at("notes");
    fs::create_dir(&notes).expect("a folder");
    let work = room.at("Work");
    let work = work.to_str().expect("a path");
    fs::write(notes.join("copying-4000000000"), format!("{work}\0")).expect("a note");
    unfinished::clear(&notes);
    assert_eq!(room.all(), ["Work/", "notes/"]);
}

fn packed(room: &Room, names: &[&str]) -> Vec<PathBuf> {
    let contents = room.0.join("contents");
    fs::create_dir_all(contents.join("docs/deep")).expect("a folder");
    fs::write(contents.join("docs/deep/b.txt"), "bee").expect("a file");
    fs::write(contents.join("docs/a.txt"), "alpha").expect("a file");
    pack(&room.0.join("a.zip"), &contents);
    fs::create_dir_all(room.0.join("out")).expect("a folder");
    let inside = room.0.join("a.zip/docs");
    names.iter().map(|name| inside.join(name)).collect()
}

fn put(files: Vec<PathBuf>, room: &Room, moves: bool) -> Task {
    let to = room.0.join("out");
    Task::Put {
        files,
        to,
        moves,
        checks: None,
    }
}

fn names_of(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).expect("a folder");
    let mut names: Vec<_> = files.map(|f| name_of(&f.expect("a file").path())).collect();
    names.sort();
    names
}

#[test]
fn files_are_copied_out_of_an_archive_and_taken_back() {
    let room = Room::new(&[]);
    let desk = with(puts(&[]));
    let out = room.0.join("out");
    for moves in [false, true] {
        let files = packed(&room, &["a.txt", "deep"]);
        let outcome = desk.work(put(files, &room, moves));
        assert_eq!(outcome.words, "Copied 2 items to out");
        assert_eq!(names_of(&out), ["a.txt", "deep"]);
        assert_eq!(fs::read(out.join("deep/b.txt")).expect("a file"), b"bee");
        assert_eq!(outcome.made.expect("they are new").names, ["a.txt", "deep"]);
        assert!(room.0.join("contents/docs/a.txt").exists());
        assert!(outcome.undo.is_some());
        desk.work(Task::Undo(outcome.undo));
        assert_eq!(names_of(&out), [""; 0]);
    }
}

#[test]
fn a_file_from_an_archive_asks_before_it_takes_a_name() {
    let room = Room::new(&[]);
    let answered = |choices| {
        let files = packed(&room, &["a.txt", "deep"]);
        fs::write(room.0.join("out/a.txt"), "mine").expect("a file");
        let desk = Desk {
            archives: Some(Arc::new(puts(&[]))),
            ..desk(choices).0
        };
        desk.work(put(files, &room, false)).words
    };
    let out = room.0.join("out");
    assert_eq!(answered(None), "Nothing copied");
    assert_eq!(names_of(&out), ["a.txt"]);
    assert_eq!(answered(Some(vec![Choice::Skip])), "Copied 1 item to out");
    assert_eq!(fs::read(out.join("a.txt")).expect("a file"), b"mine");
    fs::remove_dir_all(out.join("deep")).expect("it goes");
    let both = answered(Some(vec![Choice::KeepBoth]));
    assert_eq!(both, "Copied 2 items to out");
    assert_eq!(names_of(&out).len(), 3);
}

#[test]
fn nothing_stays_of_a_copy_out_that_fails_or_is_stopped() {
    let room = Room::new(&[]);
    let out = room.0.join("out");
    let copied = |archives: Fake, names: &[&str]| {
        let files = packed(&room, names);
        with(archives).work(put(files, &room, false))
    };
    let mut full = puts(&[]);
    full.fails = Some("The disk is full");
    let words = copied(full, &["a.txt"]).words;
    assert_eq!(words, "Nothing copied. The disk is full");
    assert_eq!(names_of(&out), [""; 0]);
    let stopped = puts(&[]);
    stopped.stops.store(true, Ordering::Relaxed);
    assert_eq!(copied(stopped, &["a.txt"]).words, "Nothing copied");
    assert_eq!(names_of(&out), [""; 0]);

    let some = copied(puts(&[]), &["a.txt", "gone.txt"]);
    let right = "Copied 1 of 2 items to out. gone.txt: it is not in the archive any more";
    assert_eq!(some.words, right);
    assert_eq!(names_of(&out), ["a.txt"]);

    let mut partly = puts(&[]);
    partly.troubles.count = 1;
    partly.troubles.list.push(Trouble {
        path: "docs/deep/link".into(),
        why: "a link that points outside this folder".into(),
    });
    let some = copied(partly, &["deep"]);
    let right = "Copied 1 item to out. link: a link that points outside this folder";
    assert_eq!(some.words, right);
}
