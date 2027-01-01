use std::sync::atomic::AtomicU32;
use std::sync::mpsc::channel;

use super::past::{PAST, PAST_FILES};
use super::*;
use crate::host::Permitted;
use crate::system::WINDOWS;

/// No system has a folder of this name. `.trash` would be the Trash of the user on
/// a Mac, where small and capital letters are the same.
const TRASH: &str = ".oryn-trash-of-a-test";

pub struct Room(pub(super) PathBuf);

impl Room {
    pub fn new(files: &[&str]) -> Room {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("oryn-window-{}-{n}", std::process::id());
        let room = Room(std::env::temp_dir().join(name));
        fs::create_dir_all(room.at(TRASH)).expect("a folder");
        for file in files {
            room.write(file, file);
        }
        room
    }

    pub fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    pub fn paths(&self, paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(|path| self.at(path)).collect()
    }

    pub fn write(&self, path: &str, text: &str) {
        let at = self.at(path);
        let folder = if path.ends_with('/') {
            Some(at.as_path())
        } else {
            at.parent()
        };
        fs::create_dir_all(folder.expect("a folder")).expect("a folder");
        if !path.ends_with('/') {
            fs::write(at, text).expect("a file");
        }
    }

    pub fn all(&self) -> Vec<String> {
        let (mut found, mut open) = (Vec::new(), vec![self.0.clone()]);
        while let Some(folder) = open.pop() {
            for file in fs::read_dir(folder).expect("a folder").flatten() {
                let path = file.path();
                let name = path.strip_prefix(&self.0).expect("in it");
                let name = name.to_str().expect("a name").replace('\\', "/");
                if name == TRASH {
                    continue;
                }
                if path.is_dir() {
                    found.push(format!("{name}/"));
                    open.push(path);
                } else {
                    let text = fs::read_to_string(&path).expect("text");
                    found.push(if text == name {
                        name
                    } else {
                        format!("{name}={text}")
                    });
                }
            }
        }
        found.sort();
        found
    }

    pub(super) fn trashed(&self) -> usize {
        fs::read_dir(self.at(TRASH)).expect("it").count()
    }

    pub fn put(&self, files: &[&str], to: &str, moves: bool) -> Task {
        Task::Put {
            files: self.paths(files),
            to: self.at(to),
            moves,
            checks: None,
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("the room goes");
    }
}

/// A desk that changes files with `permit`.
fn permits(permit: impl Fn(&Path, Change, &mut Permitted) + Send + Sync + 'static) -> Desk {
    Desk {
        permit: Some(Arc::new(permit)),
        ..desk(None).0
    }
}

#[test]
fn what_may_be_done_with_files_is_changed_and_each_that_refuses_is_counted() {
    let what = if WINDOWS { "attributes" } else { "permissions" };
    let room = Room::new(&["a", "no", "b/no", "b/c", "b/d/e"]);
    let (sender, heard) = channel();
    let desk = permits(move |file, change, told| {
        sender
            .send((name_of(file), change))
            .expect("the test listens");
        let inside = ["no", "c", "d", "d/e"].map(|name| file.join(name));
        let inside = inside
            .into_iter()
            .filter(|_| change.contents && file.is_dir());
        for path in [file.to_path_buf()].into_iter().chain(inside) {
            let refuses = path.ends_with("no");
            let done = Err(ErrorKind::PermissionDenied.into());
            if !told(&path, Some(if refuses { done } else { Ok(()) })) {
                return;
            }
        }
    });
    let says = |files: &[&str], contents| {
        let change = Change {
            give: 1,
            contents,
            ..Change::default()
        };
        let outcome = desk.work(Task::Permit(room.paths(files), change));
        assert_eq!((outcome.undo, outcome.made), (None, None));
        let told: Vec<_> = heard.try_iter().collect();
        let names = files.iter().map(|name| (name.to_string(), change));
        assert_eq!(told, names.collect::<Vec<_>>());
        outcome.words
    };
    let changed = format!("Changed the {what} of");
    assert_eq!(says(&["a"], false), format!("{changed} 1 item"));
    assert_eq!(says(&["a", "b"], false), format!("{changed} 2 items"));
    let why = "no: there is no permission for it";
    assert_eq!(says(&["no"], false), format!("Nothing changed. {why}"));
    let words = format!("{changed} 1 of 2 items. {why}");
    assert_eq!(says(&["no", "a"], false), words);
    let words = format!("{changed} 5 of 7 items. {why}, and 1 more");
    assert_eq!(says(&["no", "b", "a"], true), words);
}

#[test]
fn each_file_that_refuses_is_listed_and_very_many_are_counted() {
    let room = Room::new(&["Set/a", "Other/a"]);
    let files = room.paths(&["gone", "Set", "Other/gone"]);
    let (desk, _told) = desk(None);
    let outcome = desk.work(Task::Trash(files.clone()));
    let trouble = |path: &PathBuf| Trouble {
        path: path.display().to_string(),
        why: "it is not there any more".into(),
    };
    let right = Troubles {
        count: 2,
        list: vec![trouble(&files[0]), trouble(&files[2])],
    };
    assert_eq!(outcome.troubles, right);
    let desk = permits(|file, _, told| {
        for _ in 0..1500 {
            told(file, Some(Err(ErrorKind::PermissionDenied.into())));
        }
    });
    let outcome = desk.work(Task::Permit(files[..1].to_vec(), Change::default()));
    assert_eq!(outcome.troubles.count, 1500);
    assert_eq!(outcome.troubles.list.len(), LISTED);
    let words = "Nothing changed. gone: there is no permission for it, and 1,499 more";
    assert_eq!(outcome.words, words);
}

#[test]
fn a_change_that_is_stopped_says_how_far_it_went() {
    let what = if WINDOWS { "attributes" } else { "permissions" };
    let room = Room::new(&["a", "b", "c"]);
    let stop = Arc::<AtomicBool>::default();
    let pressed = stop.clone();
    let mut desk = permits(move |file, _, told| {
        pressed.store(file.ends_with("b"), Ordering::Relaxed);
        assert_eq!(told(file, Some(Ok(()))), file.ends_with("a"));
    });
    desk.stop = stop;
    let files = room.paths(&["a", "b", "c"]);
    let outcome = desk.work(Task::Permit(files.clone(), Change::default()));
    assert_eq!(outcome.words, format!("Changed the {what} of 2 of 3 items"));
    let outcome = desk.work(Task::Permit(files, Change::default()));
    assert_eq!(outcome.words, "Nothing changed", "it is still stopped");
    let (without, _) = super::tests::desk(None);
    let outcome = without.work(Task::Permit(Vec::new(), Change::default()));
    assert_eq!(outcome.words, format!("This window does not change {what}"));
}

#[test]
fn a_folder_that_is_changed_but_cannot_be_read_is_one_item_and_a_link_is_none() {
    let what = if WINDOWS { "attributes" } else { "permissions" };
    let room = Room::new(&["a", "shut/b"]);
    let desk = permits(|file, _, told| {
        told(file, Some(Ok(())));
        if file.ends_with("shut") {
            told(file, Some(Err(ErrorKind::PermissionDenied.into())));
        } else {
            told(&file.join("link"), None);
        }
    });
    let says = |files: &[&str]| {
        let change = Change::default();
        desk.work(Task::Permit(room.paths(files), change)).words
    };
    let why = "shut: there is no permission for it";
    let words = format!("Changed the {what} of 1 item. {why}");
    assert_eq!(says(&["shut"]), words);
    let words = format!("Changed the {what} of 2 items. {why}");
    assert_eq!(says(&["shut", "a"]), words);
}

#[test]
fn a_link_in_a_folder_is_no_item_when_the_change_is_stopped() {
    let what = if WINDOWS { "attributes" } else { "permissions" };
    let room = Room::new(&["Far/a", "Set/a", "Set/b"]);
    link_folder(&room.at("Far"), &room.at("Set/link"));
    let stop = Arc::<AtomicBool>::default();
    let pressed = stop.clone();
    let mut desk = permits(move |file, _, told| {
        assert!(told(file, Some(Ok(()))));
        assert!(told(&file.join("link"), None));
        pressed.store(true, Ordering::Relaxed);
        assert!(!told(&file.join("a"), Some(Ok(()))));
    });
    desk.stop = stop;
    let change = Change {
        contents: true,
        ..Change::default()
    };
    let outcome = desk.work(Task::Permit(room.paths(&["Set"]), change));
    assert_eq!(outcome.words, format!("Changed the {what} of 2 of 3 items"));
}

pub fn to_trash(path: &Path) -> io::Result<PathBuf> {
    let mut rooms = path.ancestors().map(|above| above.join(TRASH));
    let trash = rooms.find(|trash| trash.is_dir()).expect("a room");
    fs::symlink_metadata(path)?;
    let name = path.file_name().expect("a name");
    let to = (0..).map(|n| trash.join(format!("{n} {}", name.display())));
    let to = to.into_iter().find(|to| !to.exists()).expect("a free name");
    fs::rename(path, &to).map(|()| to)
}

pub(super) fn desk(choices: Option<Vec<Choice>>) -> (Desk, Receiver<News>) {
    let ((news, told), (answer, answers)) = (channel(), channel());
    let desk = Desk {
        asked_checks: None,
        tell: Box::new(move |said| {
            if matches!(said, News::Ask(_)) {
                answer.send(choices.clone()).expect("the desk listens");
            }
            let _ = news.send(said);
        }),
        job: 1,
        answers: Arc::new(Mutex::new(answers)),
        stop: Arc::default(),
        pause: Arc::default(),
        ways: Arc::default(),
        checks: None,
        trash: to_trash,
        past: Arc::default(),
        notes: None,
        permit: None,
        tags: None,
        archives: None,
        utilities: None,
        seals: None,
        parts: None,
        remakes: None,
        dates: None,
        can: None,
    };
    (desk, told)
}

fn asked(told: &Receiver<News>) -> bool {
    told.try_iter().any(|said| matches!(said, News::Ask(_)))
}

fn made(outcome: &Outcome) -> Vec<&str> {
    let made = outcome.made.iter().flat_map(|made| &made.names);
    made.map(String::as_str).collect()
}

#[test]
fn files_are_copied_and_the_copies_go_again() {
    let room = Room::new(&["a.txt", "Set/b.txt", "Work/"]);
    let before = room.all();
    let (desk, told) = desk(None);
    let outcome = desk.work(room.put(&["a.txt", "Set"], "Work", false));
    assert_eq!(outcome.words, "Copied 2 items to Work");
    assert_eq!(made(&outcome), ["a.txt", "Set"]);
    assert_eq!(outcome.undo, Some(1));
    let copies = ["Work/Set/", "Work/Set/b.txt=Set/b.txt", "Work/a.txt=a.txt"];
    assert_eq!(room.all()[3..6], copies.map(String::from));
    let outcome = desk.work(Task::Undo(None));
    let right = format!("Undone. The copies are in the {}", trash());
    assert_eq!((outcome.words, outcome.undo), (right, None));
    assert_eq!((room.all(), room.trashed()), (before, 2));
    assert_eq!(
        desk.work(Task::Undo(None)).words,
        "There is nothing to undo"
    );
    assert!(!asked(&told), "no name is taken");
}

#[test]
fn files_are_moved_and_come_back() {
    let room = Room::new(&["a.txt", "Set/b.txt", "Work/c.txt"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let outcome = desk.work(room.put(&["a.txt", "Set", "Work/c.txt"], "Work", true));
    assert_eq!(outcome.words, "Moved 2 items to Work", "one was there");
    assert!(!room.at("a.txt").exists() && !room.at("Set").exists());
    let outcome = desk.work(Task::Undo(None));
    assert_eq!(made(&outcome), ["Set", "a.txt"]);
    assert_eq!((room.all(), room.trashed()), (before, 0));
    let outcome = desk.work(room.put(&["a.txt"], "", true));
    assert_eq!(
        (outcome.words.as_str(), outcome.undo),
        ("Nothing moved", None)
    );
}

#[test]
fn a_copy_in_the_same_folder_gets_the_next_free_name() {
    let room = Room::new(&["a.tar.gz", "a.tar 2.gz", "v1.2/", ".rc"]);
    let (desk, told) = desk(None);
    let outcome = desk.work(room.put(&["a.tar.gz", "v1.2", ".rc"], "", false));
    assert_eq!(made(&outcome), ["a.tar 3.gz", "v1.2 2", ".rc 2"]);
    assert!(!asked(&told), "there is nothing to ask");
}

#[test]
fn each_file_whose_name_is_taken_goes_as_the_user_chose() {
    let files = ["a.txt", "b.txt", "c.txt", "d.txt"];
    let room = Room::new(&["Work/a.txt", "Work/b.txt", "Work/c.txt"]);
    for file in files {
        room.write(file, file);
    }
    let before = room.all();
    for moves in [false, true] {
        let choices = vec![Choice::KeepBoth, Choice::Replace, Choice::Skip];
        let (desk, told) = desk(Some(choices));
        let outcome = desk.work(room.put(&files, "Work", moves));
        let Some(News::Ask(clashes)) = told.try_iter().next() else {
            panic!("no question");
        };
        assert_eq!((clashes.count, clashes.files.len()), (4, 3));
        assert_eq!(clashes.files[1].name, "b.txt");
        assert_eq!(clashes.to, "Work");
        assert_eq!(made(&outcome), ["a 2.txt", "b.txt", "d.txt"]);
        let there: Vec<_> = room.all();
        let there: Vec<_> = there.iter().filter(|f| f.starts_with("Work/")).collect();
        let right = [
            "Work/",
            "Work/a 2.txt=a.txt",
            "Work/a.txt",
            "Work/b.txt=b.txt",
            "Work/c.txt",
            "Work/d.txt=d.txt",
        ];
        assert_eq!(there, right);
        assert_eq!(room.at("a.txt").exists(), !moves);
        assert!(room.at("c.txt").exists());
        let undone = desk.work(Task::Undo(None)).words;
        assert!(undone.starts_with("Undone"), "{undone}");
        assert_eq!(room.all(), before);
    }
}

#[test]
fn a_question_that_is_cancelled_changes_nothing() {
    let room = Room::new(&["a.txt", "b.txt", "Work/a.txt"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let outcome = desk.work(room.put(&["a.txt", "b.txt"], "Work", false));
    assert_eq!(
        (outcome.words.as_str(), outcome.undo),
        ("Nothing copied", None)
    );
    assert_eq!(room.all(), before);
}

#[test]
fn a_file_that_cannot_go_there_is_told_and_the_others_go() {
    let room = Room::new(&["a.txt", "Set/In/", "Set/x.txt"]);
    let (desk, _) = desk(Some(vec![Choice::Replace]));
    for (moves, words) in [(false, "Copied"), (true, "Moved")] {
        let outcome = desk.work(room.put(&["gone", "Set", "a.txt"], "Set/In", moves));
        let right =
            format!("{words} 1 of 3 items to In. gone: it is not there any more, and 1 more");
        assert_eq!(outcome.words, right);
        desk.work(Task::Undo(None));
    }
    room.write("Set/Set/y.txt", "y");
    let before = room.all();
    let outcome = desk.work(room.put(&["Set/Set"], "", false));
    let right = "Nothing copied. Set: it is in the folder it would replace";
    assert_eq!((outcome.words.as_str(), room.all()), (right, before));
}

#[test]
fn a_replaced_file_comes_back_when_the_new_one_does_not_come() {
    let room = Room::new(&["Work/a.txt"]);
    room.write("a.txt", "new");
    let before = room.all();
    let (desk, _) = desk(Some(vec![Choice::Replace]));
    desk.stop.store(true, Ordering::Release);
    let mut progress = desk.progress(String::new(), 3);
    let (file, to) = (room.at("a.txt"), room.at("Work"));
    let done = desk.put_one(&file, &to, false, Choice::Replace, &mut progress);
    assert_eq!(done.err().map(|e| e.kind()), Some(ErrorKind::Interrupted));
    assert_eq!(room.all(), before);
    let outcome = desk.work(room.put(&["a.txt"], "Work", false));
    assert_eq!(outcome.words, "Nothing copied", "it was stopped");
}

#[test]
fn names_can_change_places_and_go_back() {
    let room = Room::new(&["a", "b", "c", "1", "2", "3", "x"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let names = [
        ("a", "b"),
        ("b", "c"),
        ("c", "a"),
        ("1", "2"),
        ("2", "3"),
        ("3", "4"),
        ("x", "X"),
    ];
    let rename = |names: &[(&str, &str)]| Task::Rename {
        folder: room.0.clone(),
        names: names
            .iter()
            .map(|&(old, new)| (old.into(), new.into()))
            .collect(),
    };
    let outcome = desk.work(rename(&names));
    assert_eq!(outcome.words, "Renamed 7 items");
    let right = ["2=1", "3=2", "4=3", "X=x", "a=c", "b=a", "c=b"];
    assert_eq!(room.all(), right);
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(room.all(), before);
    let outcome = desk.work(rename(&[("a", "z")]));
    assert_eq!(outcome.words, "Renamed a to z");
    assert_eq!(made(&outcome), ["z"]);
}

#[test]
fn all_files_get_their_names_or_none_does() {
    let room = Room::new(&["a", "b", "c", "taken"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let names = [("a", "b"), ("b", "a"), ("c", "taken")];
    let names = names.map(|(old, new)| (old.to_string(), new.to_string()));
    let outcome = desk.work(Task::Rename {
        folder: room.0.clone(),
        names: names.to_vec(),
    });
    assert_eq!(outcome.words, "Nothing renamed. c: the name is taken");
    assert_eq!((outcome.undo, room.all()), (None, before));
}

#[test]
fn a_new_folder_and_the_trash_can_be_taken_back() {
    let room = Room::new(&["a.txt", "b.txt"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let folder = |name: &str| Task::NewFolder {
        folder: room.0.clone(),
        name: name.into(),
    };
    let outcome = desk.work(folder("Ёлка"));
    assert_eq!(made(&outcome), ["Ёлка"]);
    let outcome = desk.work(folder("a.txt"));
    assert_eq!(outcome.words, "Cannot make a.txt: the name is taken");
    let outcome = desk.work(Task::Trash(room.paths(&["a.txt", "gone", "b.txt"])));
    let right = format!(
        "Moved 2 of 3 items to the {}. gone: it is not there any more",
        trash()
    );
    assert_eq!(outcome.words, right);
    assert_eq!(room.all(), ["Ёлка/"]);
    room.write("a.txt", "other");
    let outcome = desk.work(Task::Undo(None));
    let words = "Undone 1 of 2 items. 0 a.txt: the name is taken";
    assert_eq!((outcome.words.as_str(), outcome.undo), (words, Some(2)));
    assert_eq!(made(&outcome), ["b.txt"]);
    assert_eq!(room.all(), ["a.txt=other", "b.txt", "Ёлка/"]);
    fs::remove_file(room.at("a.txt")).expect("it is there");
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(room.all(), ["a.txt", "b.txt", "Ёлка/"]);
    room.write("Ёлка/later", "x");
    for undo in [Some(1), None] {
        let outcome = desk.work(Task::Undo(None));
        let words = "Nothing undone. Ёлка: there are files in it by now";
        assert_eq!((outcome.words.as_str(), outcome.undo), (words, undo));
    }
    assert!(room.at("Ёлка/later").exists());
    assert_eq!(
        desk.work(Task::Undo(None)).words,
        "There is nothing to undo"
    );
    fs::remove_dir_all(room.at("Ёлка")).expect("it is there");
    assert_eq!((room.all(), room.trashed()), (before, 0));
}

#[test]
fn undo_takes_back_what_was_done_and_nothing_else() {
    let room = Room::new(&["a.txt", "b.txt", "Work/"]);
    let (desk, _) = desk(None);
    let first = desk.work(room.put(&["a.txt"], "Work", false)).undo;
    assert_eq!(first, Some(1));
    let second = desk.work(room.put(&["b.txt"], "Work", true)).undo;
    let outcome = desk.work(Task::Undo(first));
    assert!(outcome.words.starts_with("Something else was done"));
    assert!(room.at("Work/b.txt").exists());
    assert_eq!(desk.work(Task::Undo(second)).words, "Undone");
    let copy = room.at("Work/a.txt");
    let facts = fs::metadata(&copy).expect("the copy");
    let kept = room.at("kept.txt");
    fs::rename(&copy, &kept).expect("the copy");
    room.write("Work/a.txt", "z.txt");
    let file = fs::File::options().write(true).open(&copy).expect("it");
    file.set_modified(facts.modified().expect("a time"))
        .expect("it");
    assert_eq!(fs::metadata(&copy).expect("it").len(), facts.len());
    let outcome = desk.work(Task::Undo(first));
    let words = "Nothing undone. a.txt: it is another file by now";
    assert_eq!((outcome.words.as_str(), room.trashed()), (words, 0));
}

#[test]
fn a_file_that_this_task_put_there_is_not_replaced_by_the_next_one() {
    let one = Room::new(&["A"]).at("a").exists();
    let old = if one { "Work/A.TXT" } else { "Work/a.txt" };
    let room = Room::new(&["x/a.txt", "y/a.txt", old]);
    let before = room.all();
    let (desk, _) = desk(Some(vec![Choice::Replace; 2]));
    let outcome = desk.work(room.put(&["x/a.txt", "y/a.txt"], "Work", true));
    assert_eq!(outcome.words, "Moved 2 items to Work");
    assert_eq!(made(&outcome), ["a.txt", "a 2.txt"]);
    assert_eq!(room.trashed(), 1);
    desk.work(Task::Undo(None));
    assert_eq!(room.all(), before, "with the capitals that it had");
}

#[test]
fn an_application_that_is_kept_beside_another_one_is_still_one() {
    let room = Room::new(&["Notes.app/x", "Work/Notes.app/x", "v1.2/x", "Work/v1.2/x"]);
    let (desk, _) = desk(Some(vec![Choice::KeepBoth; 2]));
    let outcome = desk.work(room.put(&["Notes.app", "v1.2"], "Work", false));
    assert_eq!(made(&outcome), ["Notes 2.app", "v1.2 2"]);
}

#[test]
fn names_go_back_all_or_none() {
    let room = Room::new(&["a", "b", "In/c"]);
    let (desk, _) = desk(None);
    let names = [("a", "b"), ("b", "a")].map(|(old, new)| (old.to_string(), new.to_string()));
    desk.work(Task::Rename {
        folder: room.0.clone(),
        names: names.to_vec(),
    });
    let swapped = room.all();
    assert_eq!(swapped, ["In/", "In/c", "a=b", "b=a"]);
    let aside = format!(".rename-{}.part", std::process::id());
    room.write(&aside, "x");
    let outcome = desk.work(Task::Undo(None));
    assert!(
        outcome.words.starts_with("Nothing undone. "),
        "{}",
        outcome.words
    );
    fs::remove_file(room.at(&aside)).expect("it is there");
    assert_eq!(room.all(), swapped);
    desk.stop.store(true, Ordering::Release);
    assert_eq!(desk.walk(Way::Undo, None).words, "Undone");
    assert_eq!(room.all(), ["In/", "In/c", "a", "b"]);
}

#[test]
fn the_right_thing_is_said_to_be_gone() {
    let room = Room::new(&["a.txt", "Work/", "In/b.txt"]);
    let (desk, _) = desk(None);
    let outcome = desk.work(room.put(&["a.txt"], "Gone", false));
    assert_eq!(
        outcome.words,
        "Nothing copied. Gone: it is not there any more"
    );
    desk.work(room.put(&["In/b.txt"], "Work", true));
    fs::remove_dir(room.at("In")).expect("it is empty");
    let outcome = desk.work(Task::Undo(None));
    assert_eq!(
        outcome.words,
        "Nothing undone. In: it is not there any more"
    );
    room.write("In/", "");
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_stops_the_copy() {
    use std::os::unix::fs::PermissionsExt;
    let room = Room::new(&["Set/In/secret", "Work/"]);
    let (desk, _told) = desk(None);
    let closed = room.at("Set/In/secret");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).expect("it is mine");
    let outcome = desk.work(room.put(&["Set"], "Work", false));
    let right = "Nothing copied. Set: secret: there is no permission for it";
    assert_eq!(outcome.words, right);
}

/// Makes a link at `at` to the folder `to`. On Windows it is a junction, which needs no rights.
fn link_folder(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("a link");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut shell = std::process::Command::new("cmd");
        // The shell takes a "/" for an option.
        let own = |path: &Path| path.to_string_lossy().replace('/', "\\");
        shell.raw_arg(format!("/c mklink /J \"{}\" \"{}\"", own(at), own(to)));
        assert!(shell.output().expect("a shell").status.success());
    }
}

#[test]
fn files_are_deleted_for_good_with_all_that_is_in_them() {
    let room = Room::new(&["Set/In/a", "Set/b", "Set/None/", "c.txt", "d.txt"]);
    let (desk, _told) = desk(None);
    desk.work(room.put(&["d.txt"], "Set/None", false));
    let outcome = desk.work(Task::Delete(room.paths(&["Set", "c.txt"])));
    let right = Outcome {
        words: "Deleted 2 items".into(),
        ..Outcome::default()
    };
    assert_eq!(outcome, right);
    assert_eq!((room.all(), room.trashed()), (vec!["d.txt".into()], 0));
    let outcome = desk.work(Task::Delete(room.paths(&["gone", "d.txt"])));
    let words = "Deleted 1 of 2 items. gone: it is not there any more";
    assert_eq!(outcome.words, words);
}

#[test]
fn a_link_is_deleted_and_what_it_leads_to_stays() {
    let room = Room::new(&["Far/a", "Set/b"]);
    let (desk, _told) = desk(None);
    link_folder(&room.at("Far"), &room.at("Set/Link"));
    link_folder(&room.at("Far"), &room.at("Link"));
    assert!(room.at("Set/Link/a").exists() && room.at("Link/a").exists());
    let outcome = desk.work(Task::Delete(room.paths(&["Set", "Link"])));
    assert_eq!(outcome.words, "Deleted 2 items");
    assert_eq!(room.all(), ["Far/", "Far/a"]);
}

#[cfg(windows)]
#[test]
fn files_that_are_marked_as_read_only_are_deleted_and_one_in_use_stays() {
    use std::os::windows::fs::OpenOptionsExt;
    let room = Room::new(&["Set/In/a", "Set/b", "Set/c"]);
    let (desk, _told) = desk(None);
    let marked = |path: &str| {
        let facts = fs::metadata(room.at(path)).expect("it is there");
        facts.permissions().readonly()
    };
    for path in ["Set/In/a", "Set/In", "Set/b", "Set"] {
        let mut allowed = fs::metadata(room.at(path)).expect("it").permissions();
        allowed.set_readonly(true);
        fs::set_permissions(room.at(path), allowed).expect("it is mine");
    }
    let mut alone = fs::OpenOptions::new();
    let used = alone.read(true).share_mode(0).open(room.at("Set/b"));
    let used = used.expect("it opens");
    let words = desk.work(Task::Delete(room.paths(&["Set"]))).words;
    let begin = "Deleted only a part of 1 item. b: ";
    assert!(words.starts_with(begin), "{words}");
    assert!(!words.contains("more"), "its folder is not told: {words}");
    drop(used);
    assert_eq!(room.all(), ["Set/", "Set/b"]);
    assert!(marked("Set/b") && marked("Set"), "what stays is as it was");
    let outcome = desk.work(Task::Delete(room.paths(&["Set"])));
    assert_eq!(outcome.words, "Deleted 1 item");
    assert!(room.all().is_empty());
}

#[cfg(unix)]
#[test]
fn what_cannot_be_deleted_is_told_and_the_rest_goes() {
    use std::os::unix::fs::PermissionsExt;
    let room = Room::new(&["Set/Closed/a", "Set/b", "c"]);
    let (desk, _told) = desk(None);
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(room.at("Set/Closed"), mode).expect("it is mine");
    };
    allow(0o500);
    let outcome = desk.work(Task::Delete(room.paths(&["Set", "c"])));
    allow(0o700);
    let right = "Deleted 1 of 2 items and a part of the rest. a: there is no permission for it";
    assert_eq!(outcome.words, right);
    assert_eq!(room.all(), ["Set/", "Set/Closed/", "Set/Closed/a"]);
}

#[cfg(unix)]
#[test]
fn a_disk_that_is_mounted_in_a_folder_is_not_counted_to_be_deleted() {
    let (desk, _told) = desk(None);
    let mut progress = desk.progress("Deleting 1 item".into(), 0);
    // The system mounts it on its own, but not in every sandbox.
    let mounted = Path::new("/dev");
    if !is_same_disk(mounted, Path::new("/")) {
        assert_eq!(progress.count(mounted, true), 1);
        assert!(progress.count(mounted, false) > 1);
    }
}

#[test]
fn a_folder_that_is_swapped_for_a_link_meanwhile_leads_nowhere() {
    let room = Room::new(&[
        "Far/a", "Far/b", "Far/c", "Set/In/a", "Set/In/b", "Set/In/c",
    ]);
    let (mut desk, _told) = desk(None);
    let [inside, moved, far] = ["Set/In", "Moved", "Far"].map(|path| room.at(path));
    desk.tell = Box::new(move |_| {
        if !moved.exists() {
            fs::rename(&inside, &moved).expect("it is mine");
            link_folder(&far, &inside);
        }
    });
    let mut progress = desk.progress("Deleting 1 item".into(), 5);
    // It tells after the first file.
    progress.percent = Some(0);
    progress.next = Instant::now();
    delete::remove(&room.at("Set"), &mut Count::default(), &mut progress);
    assert!(room.at("Moved").exists(), "it was swapped");
    let far = fs::read_dir(room.at("Far")).expect("it is there");
    assert_eq!(far.count(), 3, "nobody asked to delete these");
}

#[test]
fn a_stop_halfway_keeps_what_is_left() {
    let room = Room::new(&["Set/a", "Set/b", "Set/c"]);
    let (mut desk, _told) = desk(None);
    let stop = desk.stop.clone();
    desk.tell = Box::new(move |_| stop.store(true, Ordering::Release));
    let mut progress = desk.progress("Deleting 1 item".into(), 4);
    // It tells after the first file, and hears the stop then.
    progress.percent = Some(0);
    progress.next = Instant::now();
    let mut count = Count::default();
    assert!(!delete::remove(&room.at("Set"), &mut count, &mut progress));
    assert_eq!((progress.done, count.troubles.count), (1, 0));
    assert_eq!(room.all().len(), 3, "the folder and two files");
    let outcome = desk.delete(&room.paths(&["Set"]), |_| Ok(()));
    assert_eq!(outcome.words, "Nothing deleted", "it is stopped by now");
}

#[test]
fn copies_that_were_not_finished_are_cleared_by_the_next_program() {
    let room = Room::new(&["Work/.copy-7-0.part/a", "Work/.copy-8-0.part/a", "Work/b"]);
    let notes = room.at("notes");
    let to = [room.at("Work"), room.at("Gone")];
    let to: Vec<&Path> = to.iter().map(PathBuf::as_path).collect();
    let written = Notes::new(notes.clone());
    let mark = written.mark(&to[..1]).expect("a note");
    let own = format!("Work/.copy-{}-0.part", std::process::id());
    room.write(&own, "half");
    unfinished::clear(&notes);
    assert!(room.at(&own).exists());
    drop(mark);
    assert_eq!(fs::read_dir(&notes).expect("it").count(), 0);
    let own = notes.join(format!("copying-{}", std::process::id()));
    fs::write(&own, b"/of the other\0").expect("a note");
    drop(written.mark(&to[..1]).expect("a note"));
    assert_eq!(fs::read(&own).expect("it"), b"/of the other\0");
    let first = written.mark(&to[..1]).expect("a note");
    let second = written.mark(&to[1..]).expect("a second one");
    drop(first);
    let left = format!("/of the other\0{}\0", to[1].display());
    assert_eq!(written.text(), Some(left));
    drop(second);
    assert_eq!(written.text(), None);
    assert_eq!(fs::read(&own).expect("it"), b"/of the other\0");
    fs::remove_file(own).expect("it");
    fs::write(
        notes.join("copying-7"),
        to[0].as_os_str().as_encoded_bytes(),
    )
    .expect("a note");
    fs::write(
        notes.join("copying-9"),
        to[1].as_os_str().as_encoded_bytes(),
    )
    .expect("a note");
    fs::write(notes.join("state"), "x").expect("another file");
    unfinished::clear(&notes);
    assert!(!room.at("Work/.copy-7-0.part").exists());
    assert!(room.at("Work/.copy-8-0.part").exists() && room.at("Work/b").exists());
    let mut left: Vec<_> = fs::read_dir(&notes)
        .expect("it")
        .flatten()
        .map(|f| f.file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["copying-9", "state"], "its folder may come back");
}

/// Hears which files the tags go along with.
#[derive(Default)]
struct Along {
    room: PathBuf,
    told: std::sync::Mutex<Vec<String>>,
    fails: AtomicBool,
}

impl Along {
    fn hear(&self, moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
        if self.fails.load(Ordering::Relaxed) {
            return Err("The disk is full".into());
        }
        let name = |path: &Path| {
            let name = path.strip_prefix(&self.room).expect("in the room");
            let name = name.to_string_lossy().replace('\\', "/");
            let aside = name.starts_with(".rename-");
            if aside { "aside".into() } else { name }
        };
        let moves = moves.iter();
        let moves = moves.map(|(from, to)| format!("{} > {}", name(from), name(to)));
        self.told.lock().expect("the moves").extend(moves);
        Ok(())
    }

    fn told(&self) -> Vec<String> {
        std::mem::take(&mut self.told.lock().expect("the moves"))
    }
}

impl KeepTags for Along {
    fn read(&self) -> crate::Tags {
        crate::Tags::default()
    }

    fn set(&self, _: &[PathBuf], _: &str, _: bool) -> Result<crate::Tags, String> {
        Err("The worker gives no tags".into())
    }

    fn put(&self, _: Option<&str>, _: &crate::Tag) -> Result<crate::Tags, String> {
        Err("The disk is full".into())
    }

    fn remove(&self, _: &str) -> Result<crate::Tags, String> {
        Err("The disk is full".into())
    }

    fn go_along(&self, moves: &[(PathBuf, PathBuf)]) -> Result<Vec<Tagged>, String> {
        self.hear(moves)?;
        let lost = moves.iter().map(|(_, to)| to.join("lost"));
        Ok(lost.map(|path| (path, vec!["Red".into()])).collect())
    }

    fn go_back(&self, moves: &[(PathBuf, PathBuf)], lost: &[Tagged]) -> Result<(), String> {
        self.hear(moves)?;
        let lost = lost.iter().map(|(path, _)| (path.clone(), path.clone()));
        self.hear(&lost.collect::<Vec<_>>())
    }
}

/// A desk whose files have tags.
fn tagged(room: &Room, choices: Option<Vec<Choice>>) -> (Desk, Arc<Along>) {
    let along = Arc::new(Along {
        room: room.0.clone(),
        ..Along::default()
    });
    let desk = Desk {
        tags: Some(along.clone()),
        ..desk(choices).0
    };
    (desk, along)
}

fn rename(room: &Room, names: &[(&str, &str)]) -> Task {
    let names = names.iter().map(|&(old, new)| (old.into(), new.into()));
    Task::Rename {
        folder: room.0.clone(),
        names: names.collect(),
    }
}

#[test]
fn the_tags_go_along_with_each_file_that_moves_or_gets_a_name() {
    let room = Room::new(&["a", "b", "c", "Set/x", "Work/a", "gone"]);
    let (desk, along) = tagged(&room, Some(vec![Choice::Replace]));
    desk.work(room.put(&["a", "nothing", "Set"], "Work", true));
    assert_eq!(along.told(), ["a > Work/a", "Set > Work/Set"]);
    desk.work(rename(&room, &[("b", "c"), ("c", "b")]));
    assert_eq!(along.told(), ["b > aside", "c > b", "aside > c"]);

    // A copy gets none, also in the place of a file, and in the trash a file is
    // where it was.
    desk.work(room.put(&["b"], "Work", false));
    room.write("b", "newer");
    desk.work(room.put(&["b"], "Work", false));
    assert_eq!(
        fs::read_to_string(room.at("Work/b")).expect("the copy"),
        "newer"
    );
    desk.work(Task::Trash(room.paths(&["gone"])));
    desk.work(Task::NewFolder {
        folder: room.0.clone(),
        name: "New".into(),
    });
    // All names stayed.
    room.write("d", "");
    desk.work(rename(&room, &[("c", "e"), ("b", "d")]));
    assert_eq!(along.told(), [""; 0]);
}

#[test]
fn undo_brings_the_tags_back_and_those_of_a_replaced_file() {
    let room = Room::new(&["a", "Set/x", "Work/a", "gone"]);
    let (desk, along) = tagged(&room, Some(vec![Choice::Replace]));
    desk.work(room.put(&["a", "Set"], "Work", true));
    along.told();
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    let lost = |path: &str| format!("{path}/lost > {path}/lost");
    let right = ["Work/Set > Set", "Work/a > a"].map(String::from);
    assert_eq!(along.told()[..2], right);

    assert_eq!(desk.work(Task::Redo(None)).words, "Redone");
    assert_eq!(along.told(), ["a > Work/a", "Set > Work/Set"]);
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(along.told()[..2], right);

    desk.work(rename(&room, &[("a", "gone"), ("gone", "a")]));
    along.told();
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    let told = along.told();
    let right = ["gone > aside", "a > gone", "aside > a"].map(String::from);
    assert_eq!(told[..3], right);
    assert!(told.contains(&lost("gone")) && told.contains(&lost("a")));

    desk.work(Task::Trash(room.paths(&["gone"])));
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(along.told(), [""; 0], "they had stayed");
}

#[test]
fn undo_brings_back_the_tags_of_those_files_that_come_back() {
    let room = Room::new(&["In/a", "In/b", "Out/c", "Work/"]);
    let (desk, along) = tagged(&room, None);
    desk.work(room.put(&["In/a", "Out/c"], "Work", true));
    along.told();
    fs::rename(room.at("In"), room.at("Away")).expect("it goes");
    let outcome = desk.work(Task::Undo(None));
    assert!(
        outcome.words.starts_with("Undone 1 of 2 items"),
        "{}",
        outcome.words
    );
    let lost = |path: &str| format!("{path}/lost > {path}/lost");
    assert_eq!(along.told(), ["Work/c > Out/c", &lost("Work/c")]);
    fs::rename(room.at("Away"), room.at("In")).expect("it comes back");
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(along.told(), ["Work/a > In/a", &lost("Work/a")]);
}

#[test]
fn a_file_moves_without_its_tags_when_they_cannot_be_written() {
    let room = Room::new(&["a", "Work/"]);
    let (desk, along) = tagged(&room, None);
    along.fails.store(true, Ordering::Relaxed);
    let outcome = desk.work(room.put(&["a"], "Work", true));
    let words = "Moved 1 item to Work. The tags did not go along. The disk is full";
    assert_eq!(outcome.words, words);
    assert!(room.at("Work/a").exists());
    // They are where the file comes back to.
    along.fails.store(false, Ordering::Relaxed);
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(along.told(), [""; 0]);

    desk.work(room.put(&["a"], "Work", true));
    along.fails.store(true, Ordering::Relaxed);
    let words = "Undone. The tags did not go along. The disk is full";
    assert_eq!(desk.work(Task::Undo(None)).words, words);
}

#[test]
fn only_so_much_of_the_past_is_kept() {
    let (desk, _) = desk(None);
    let step = |n: usize| Step::Folder(PathBuf::from(n.to_string()));
    let keep = |steps| desk.keep(steps, false, Outcome::default()).undo;
    assert_eq!(keep(Vec::new()), None);
    for n in 0..PAST + 3 {
        assert!(keep(vec![step(n)]).is_some());
    }
    let kept = locked(&desk.past);
    assert_eq!((kept.past.len(), &kept.past[0].steps[0]), (PAST, &step(3)));
    drop(kept);
    let many = (0..PAST_FILES).map(step).collect();
    desk.keep(many, false, Outcome::default());
    assert_eq!(
        locked(&desk.past).past.len(),
        1,
        "the last thing always stays"
    );
}

#[test]
fn the_window_hears_of_work_that_takes_long() {
    let (desk, told) = desk(None);
    let mut progress = desk.progress("Copying 2 items to Work".into(), 200);
    let later = Instant::now() + Duration::from_secs(3600);
    assert!(progress.next > Instant::now(), "it has only begun");
    progress.next = later;
    assert!(progress.at(10));
    assert!(told.try_recv().is_err());
    progress.next = Instant::now();
    progress.at(90);
    progress.next = later;
    progress.at(92);
    progress.next = Instant::now();
    progress.at(91);
    progress.done = 200;
    progress.at(50);
    let said: Vec<_> = told.try_iter().collect();
    let working = |words: String| News::Working {
        job: 1,
        words,
        paused: false,
    };
    let right = ["45%", "99%"].map(|n| working(format!("Copying 2 items to Work, {n}")));
    assert_eq!(said, right);
    desk.stop.store(true, Ordering::Release);
    assert!(!progress.at(60));
    let mut progress = desk.progress("Undoing".into(), 0);
    progress.next = Instant::now();
    progress.at(0);
    progress.at(0);
    let said: Vec<_> = told.try_iter().collect();
    assert_eq!(said, [working("Undoing".into())]);
}

fn rename_whole(room: &Room, names: &[(&str, &str)]) -> Task {
    let whole = |name: &str| room.at(name).to_string_lossy().into_owned();
    let names = names.iter().map(|&(old, new)| (whole(old), whole(new)));
    Task::Rename {
        folder: PathBuf::new(),
        names: names.collect(),
    }
}

#[test]
fn files_of_many_folders_get_names_together_and_undo_takes_them_back() {
    let room = Room::new(&["x/a", "x/b", "y/a", "y/z/c"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let names = [
        ("y", "w"),
        ("x/a", "x/b"),
        ("x/b", "x/a"),
        ("y/a", "y/b"),
        ("y/z", "y/v"),
        ("y/z/c", "y/z/d"),
    ];
    let outcome = desk.work(rename_whole(&room, &names));
    assert_eq!(outcome.words, "Renamed 6 items");
    let after = [
        "w/",
        "w/b=y/a",
        "w/v/",
        "w/v/d=y/z/c",
        "x/",
        "x/a=x/b",
        "x/b=x/a",
    ];
    assert_eq!(room.all(), after);
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(room.all(), before);
}

#[test]
fn a_name_that_is_taken_in_one_of_many_folders_leaves_all_as_they_were() {
    let room = Room::new(&["x/a", "x/b", "y/a", "y/c"]);
    let before = room.all();
    let (desk, _) = desk(None);
    let names = [("x/a", "x/b"), ("x/b", "x/a"), ("y/a", "y/c")];
    let outcome = desk.work(rename_whole(&room, &names));
    assert!(outcome.words.starts_with("Nothing renamed. a: "));
    assert_eq!((outcome.undo, outcome.went), (None, Vec::new()));
    assert_eq!(room.all(), before);
}

#[test]
fn a_file_that_goes_with_its_folder_is_not_taken_by_itself() {
    let files = ["In/x", "In/x/a", "In/b"];
    let room = Room::new(&["In/x/a", "In/b", "Out/"]);
    let before = room.all();
    let (desk, told) = desk(None);
    let outcome = desk.work(room.put(&files, "Out", true));
    assert_eq!(outcome.words, "Moved 2 items to Out");
    assert!(room.at("Out/x/a").exists() && !room.at("Out/a").exists());
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(room.all(), before);
    let outcome = desk.work(Task::Trash(room.paths(&files)));
    assert_eq!(outcome.troubles.count, 0);
    assert_eq!(room.trashed(), 2);
    assert_eq!(desk.work(Task::Undo(None)).words, "Undone");
    assert_eq!(room.all(), before);
    let outcome = desk.work(Task::Delete(room.paths(&files)));
    assert_eq!(outcome.words, "Deleted 2 items");
    assert!(!asked(&told));
}

#[test]
fn a_question_about_files_of_many_folders_names_no_single_one() {
    let room = Room::new(&["x/a", "y/b", "Work/a"]);
    let (desk, told) = desk(Some(vec![Choice::Skip]));
    desk.work(room.put(&["x/a", "y/b"], "Work", false));
    let clashes = told.try_iter().find_map(|said| match said {
        News::Ask(clashes) => Some(clashes),
        _ => None,
    });
    let clashes = clashes.expect("it asks");
    assert_eq!((&clashes.from[..], clashes.count), ("different folders", 2));
    assert!(room.at("Work/b").exists());
}

struct Reads(Vec<&'static str>);

impl CheckCopies for Reads {
    fn is_same(&self, file: &Path, copy: &Path, step: &mut crate::host::Step) -> io::Result<bool> {
        let there = fs::read(copy)?;
        if !step(there.len() as u64) {
            return Err(ErrorKind::Interrupted.into());
        }
        let broken = self.0.iter().any(|name| file.ends_with(name));
        Ok(!broken && fs::read(file)? == there)
    }
}

fn checks(broken: &[&'static str]) -> (Desk, Receiver<News>) {
    let (mut desk, told) = desk(Some(vec![Choice::Replace]));
    desk.checks = Some(Arc::new(Reads(broken.to_vec())));
    desk.ways.checks.store(true, Ordering::Release);
    (desk, told)
}

#[test]
fn a_copy_that_is_not_the_same_goes_and_can_be_tried_again() {
    let room = Room::new(&["a", "b/c", "b/d/e", "f", "to/f"]);
    let (desk, _told) = checks(&["e", "f"]);
    let outcome = desk.work(room.put(&["a", "b", "f"], "to", false));
    let differs = "is not the same as the original, so it was removed";
    let words = format!("Copied 1 of 3 items to to. b: the copy of e {differs}, and 1 more");
    assert_eq!(outcome.words, words);
    let there = [
        "a", "b/", "b/c", "b/d/", "b/d/e", "f", "to/", "to/a=a", "to/f",
    ];
    assert_eq!(room.all(), there, "the old file is back");
    let again = Again {
        files: room.paths(&["b", "f"]),
        to: room.at("to"),
        moves: false,
        checks: None,
    };
    assert_eq!(outcome.again, Some(again.clone()));

    let (desk, _told) = checks(&[]);
    let Again {
        files, to, moves, ..
    } = again;
    let outcome = desk.work(Task::Put {
        files,
        to,
        moves,
        checks: None,
    });
    assert_eq!((outcome.troubles.count, outcome.again), (0, None));
    assert!(room.at("to/b/d/e").exists());
}

#[test]
fn what_was_chosen_for_one_copy_counts_more_than_the_settings() {
    for chosen in [true, false] {
        let room = Room::new(&["a", "to/"]);
        let (desk, _told) = checks(&["a"]);
        desk.ways.checks.store(!chosen, Ordering::Release);
        let desk = Desk {
            asked_checks: Some(chosen),
            ..desk
        };
        let outcome = desk.work(room.put(&["a"], "to", false));
        assert_eq!(room.at("to/a").exists(), !chosen);
        let again = outcome.again.map(|again| again.checks);
        assert_eq!(again, chosen.then_some(Some(true)));
    }
}

#[test]
fn a_file_that_has_gone_is_not_tried_again() {
    let room = Room::new(&["to/"]);
    let outcome = desk(None).0.work(room.put(&["no"], "to", false));
    assert_eq!((outcome.troubles.count, outcome.again), (1, None));
}

#[test]
fn a_check_can_be_stopped_and_leaves_nothing() {
    let room = Room::new(&["a", "to/"]);
    let (desk, _told) = checks(&[]);
    let check = check::check(&Reads(vec![]), &room.at("a"), &room.at("a"), &mut |_| false);
    assert_eq!(check.err().map(|e| e.kind()), Some(ErrorKind::Interrupted));
    desk.stop.store(true, Ordering::Release);
    desk.work(room.put(&["a"], "to", false));
    assert_eq!(room.all(), ["a", "to/"]);
}

#[test]
fn only_what_was_checked_is_removed() {
    let room = Room::new(&["from/a", "from/b/c"]);
    organza_files::copy(&room.at("from"), &room.at("copy"), &mut |_| true).expect("a copy");
    let look = || {
        let (from, copy) = (room.at("from"), room.at("copy"));
        check::check(&Reads(vec![]), &from, &copy, &mut |_| true).expect("it is the same")
    };
    let checked = look();
    room.write("from/new", "from/new");
    assert!(matches!(checked.remove(), Moved::Left(_)));
    assert_eq!(fs::read_dir(room.at("from")).expect("it").count(), 1);

    let room = Room::new(&["from/a"]);
    organza_files::copy(&room.at("from"), &room.at("copy"), &mut |_| true).expect("a copy");
    let (from, copy) = (room.at("from"), room.at("copy"));
    let checked = check::check(&Reads(vec![]), &from, &copy, &mut |_| true).expect("the same");
    room.write("from/a", "longer than before");
    assert!(matches!(checked.remove(), Moved::Left(_)));
    assert!(room.at("from/a").exists());
    fs::remove_file(copy.join("a")).expect("it goes");
    fs::create_dir(copy.join("a")).expect("a folder");
    let differs = check::check(&Reads(vec![]), &from, &copy, &mut |_| true);
    assert!(differs.err().expect("no file").to_string().contains("a"));
}

#[test]
fn a_move_to_another_disk_is_checked_before_the_original_goes() {
    let Ok(other) = tempfile_on("/dev/shm") else {
        return;
    };
    let room = Room::new(&["a", "b/c", "bad"]);
    if is_same_disk(&room.at("a"), &other) {
        return fs::remove_dir_all(other).expect("it goes");
    }
    let (desk, _told) = checks(&["bad"]);
    let task = Task::Put {
        files: room.paths(&["a", "b", "bad"]),
        to: other.clone(),
        moves: true,
        checks: None,
    };
    let outcome = desk.work(task);
    assert_eq!(outcome.troubles.count, 1, "{}", outcome.words);
    assert_eq!(room.all(), ["bad"]);
    assert!(other.join("b/c").exists() && !other.join("bad").exists());
    fs::remove_dir_all(other).expect("it goes");
}

fn tempfile_on(disk: &str) -> io::Result<PathBuf> {
    let folder = Path::new(disk).join(format!("oryn-checks-{}", std::process::id()));
    fs::create_dir(&folder).map(|()| folder)
}
