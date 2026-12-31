use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::super::tests::{Room, desk};
use super::super::{Task, unfinished};
use super::*;
use crate::system::TRASH;
use crate::{Selected, Trouble};

type Extract = dyn Fn(&Path, &Path) -> Result<Troubles, String> + Send + Sync;

struct Fake {
    extract: Box<Extract>,
    fails: Option<&'static str>,
    stops: Arc<AtomicBool>,
}

impl Archives for Fake {
    fn extract(
        &self,
        archive: &Path,
        to: &Path,
        step: &mut super::super::super::Step,
    ) -> Result<Troubles, String> {
        let done = (self.extract)(archive, to);
        step(1);
        done
    }

    fn compress(
        &self,
        files: &[PathBuf],
        to: &Path,
        packing: Packing,
        step: &mut super::super::super::Step,
    ) -> Result<(), String> {
        let names: Vec<_> = files.iter().map(|file| name_of(file)).collect();
        let text = format!("{} {:?}", names.join(" "), packing.level);
        fs::write(to, text).map_err(|error| error.to_string())?;
        if self.stops.load(Ordering::Relaxed) || !step(1) {
            return Err("Cancelled".into());
        }
        self.fails.map_or(Ok(()), |why| Err(why.into()))
    }
}

fn puts(names: &'static [&'static str]) -> Fake {
    fake(move |_, to| {
        for name in names {
            let path = to.join(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, *name).expect("a file");
        }
        Ok(Troubles::default())
    })
}

fn fake(
    extract: impl Fn(&Path, &Path) -> Result<Troubles, String> + Send + Sync + 'static,
) -> Fake {
    Fake {
        extract: Box::new(extract),
        fails: None,
        stops: Arc::default(),
    }
}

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
    assert_eq!(outcome.words, format!("Undone. The copy is in the {TRASH}"));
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
