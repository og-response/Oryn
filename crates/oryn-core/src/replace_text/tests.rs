use std::fs;

use super::*;

struct Room(tempfile::TempDir);

impl Room {
    fn new(files: &[(&str, &[u8])]) -> Room {
        let room = Room(tempfile::tempdir().unwrap());
        for (name, bytes) in files {
            let path = room.at(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        room
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.at(name)).unwrap()
    }

    fn find(&self, rule: &Rule) -> Found {
        self.find_with(rule, |_| {})
    }

    fn find_with(&self, rule: &Rule, change: impl FnOnce(&mut Finder)) -> Found {
        let (progress, stop) = (Progress::default(), AtomicBool::new(false));
        let mut finder = Finder::new(rule, false, &progress, &stop).unwrap();
        change(&mut finder);
        finder.find(self.0.path()).unwrap().unwrap()
    }

    fn names(&self, found: &Found) -> Vec<String> {
        let name = |file: &Match| {
            let path = file.path.strip_prefix(self.0.path()).unwrap();
            path.to_string_lossy().replace('\\', "/")
        };
        found.files.iter().map(name).collect()
    }
}

fn rule(find: &str, replace: &str) -> Rule {
    Rule {
        find: find.into(),
        replace: replace.into(),
        ..Rule::default()
    }
}

fn regex(find: &str, replace: &str) -> Rule {
    Rule {
        regex: true,
        ..rule(find, replace)
    }
}

fn places(file: &Match) -> &[Place] {
    &file.places.as_ref().unwrap().1
}

fn edits(found: &Found) -> Vec<Edit> {
    let edit = |file: &Match| {
        let (print, places) = file.places.clone().unwrap();
        Edit {
            path: file.path.clone(),
            print,
            swaps: places.into_iter().map(|place| place.swap).collect(),
        }
    };
    found.files.iter().map(edit).collect()
}

fn apply(found: &Found) -> Vec<Edit> {
    let edits = edits(found);
    edits.iter().map(|edit| edit.apply().unwrap()).collect()
}

#[test]
fn each_place_is_shown_with_its_line_and_replaced() {
    let room = Room::new(&[("a.txt", b"one\nthe Cat and the cat\n"), ("b.txt", b"dog")]);

    let found = room.find(&rule("cat", "cow"));

    assert_eq!(room.names(&found), ["a.txt"]);
    let [first, second] = places(&found.files[0]) else {
        panic!("{found:?}");
    };
    assert_eq!((first.line, second.line), (2, 2));
    assert_eq!((&*first.before, &*first.old), ("the ", "Cat"));
    assert_eq!((&*first.after, &*first.swap.text), (" and the cat", "cow"));
    apply(&found);
    assert_eq!(room.read("a.txt"), b"one\nthe cow and the cow\n");
}

#[test]
fn a_place_can_be_left_out() {
    let room = Room::new(&[("a.txt", b"cat cat cat")]);
    let mut edit = edits(&room.find(&rule("cat", "tiger"))).remove(0);
    edit.swaps.remove(1);

    let back = edit.apply().unwrap();

    assert_eq!(room.read("a.txt"), b"tiger cat tiger");
    back.apply().unwrap();
    assert_eq!(room.read("a.txt"), b"cat cat cat");
}

#[test]
fn case_and_regular_expressions_are_choices() {
    let room = Room::new(&[("a.txt", b"Cat cat $1 key=value")]);
    let exact = Rule {
        case_sensitive: true,
        ..rule("cat", "x")
    };
    assert_eq!(places(&room.find(&exact).files[0]).len(), 1);

    let plain = room.find(&rule("$1", "$2"));
    assert_eq!(places(&plain.files[0])[0].swap.text, "$2");

    apply(&room.find(&regex(r"(\w+)=(\w+)", "$2=$1")));
    assert_eq!(room.read("a.txt"), b"Cat cat $1 value=key");
}

#[test]
fn what_cannot_be_looked_for_says_why() {
    let (progress, stop) = (Progress::default(), AtomicBool::new(false));
    let why = |rule| Finder::new(&rule, false, &progress, &stop).err().unwrap();
    assert_eq!(why(rule("", "x")), "Type the text to look for");
    assert_eq!(why(regex("(", "x")), "unclosed group");
}

#[test]
fn encodings_marks_and_line_ends_stay_and_come_back() {
    let old = |text: &str| encoding_rs::WINDOWS_1251.encode(text).0.into_owned();
    let wide = |text: &str| -> Vec<u8> {
        let text = format!("\u{feff}{text}");
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    };
    let marked = |text: &str| format!("\u{feff}{text}").into_bytes();
    let was = "Привет, кот\r\nи ещё кот\nкот там\r\nконец без кота";
    let now = "Привет, пёс\r\nи ещё пёс\nпёс там\r\nконец без пёса";
    let files = [old(was), wide(was), marked(was), was.into()];
    let names = ["1251", "wide", "marked", "utf8"];
    let files: Vec<_> = names
        .into_iter()
        .zip(files.iter().map(|f| &f[..]))
        .collect();
    let room = Room::new(&files);

    let back = apply(&room.find(&rule("кот", "пёс")));

    let after = [old(now), wide(now), marked(now), now.into()];
    for (name, after) in names.into_iter().zip(after) {
        assert_eq!(room.read(name), after, "{name}");
    }
    for edit in &back {
        edit.apply().unwrap();
    }
    for (name, before) in files {
        assert_eq!(room.read(name), before, "{name}");
    }
}

#[test]
fn a_letter_the_encoding_lacks_leaves_the_file_as_it_was() {
    let old = encoding_rs::WINDOWS_1251.encode("Привет, кот и ещё кот").0;
    let room = Room::new(&[("a.txt", &old)]);

    let refused = edits(&room.find(&rule("кот", "猫")))[0].apply();

    let Err(Refusal::Failed(why)) = refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains('猫'), "{why}");
    assert_eq!(room.read("a.txt"), &*old);
}

#[test]
fn a_line_ends_before_its_carriage_return() {
    let room = Room::new(&[("a.txt", b"a;\r\nb;\r\n")]);
    let found = room.find(&regex(";$", ""));
    assert_eq!(places(&found.files[0])[1].line, 2);
    apply(&found);
    assert_eq!(room.read("a.txt"), b"a\r\nb\r\n");
}

#[test]
fn a_place_without_a_letter_can_be_filled() {
    let room = Room::new(&[("a.txt", b"a\nb")]);
    apply(&room.find(&regex("^", "> ")));
    assert_eq!(room.read("a.txt"), b"> a\n> b");
}

#[test]
fn a_file_that_changed_after_the_look_is_left_alone() {
    let room = Room::new(&[("a.txt", b"cat"), ("gone.txt", b"cat")]);
    let edits = edits(&room.find(&rule("cat", "cow")));
    fs::write(room.at("a.txt"), "bat").unwrap();
    fs::remove_file(room.at("gone.txt")).unwrap();

    assert_eq!(edits[0].apply(), Err(Refusal::Changed));
    assert!(matches!(edits[1].apply(), Err(Refusal::Failed(_))));
    assert_eq!(room.read("a.txt"), b"bat");
}

#[test]
fn places_outside_of_the_text_are_refused() {
    let room = Room::new(&[("a.txt", b"cat")]);
    let mut edit = edits(&room.find(&rule("cat", "cow"))).remove(0);
    edit.swaps[0].len = usize::MAX;
    assert_eq!(edit.apply(), Err(Refusal::Changed));
    assert_eq!(room.read("a.txt"), b"cat");
}

#[test]
fn a_file_that_is_read_only_is_named_with_the_reason() {
    let room = Room::new(&[("a.txt", b"cat")]);
    let lock = |on| {
        let mut rights = fs::metadata(room.at("a.txt")).unwrap().permissions();
        rights.set_readonly(on);
        fs::set_permissions(room.at("a.txt"), rights).unwrap();
    };
    lock(true);
    let found = room.find(&rule("cat", "cow"));
    lock(false);
    let why = found.files[0].places.clone();
    assert_eq!(why, Err("This file is read-only".into()));
}

#[test]
fn only_texts_that_may_be_seen_and_fit_the_names_are_read() {
    let room = Room::new(&[
        ("a.txt", b"cat"),
        ("b.md", b"cat"),
        ("c.rs", b"cat"),
        (".git/config", b"cat"),
        (".hidden.txt", b"cat"),
        ("data.txt", b"cat\0\x01\x02"),
        ("empty.txt", b""),
        ("in/d.TXT", b"cat"),
    ]);
    let all = room.find(&rule("cat", "cow"));
    assert_eq!(room.names(&all), ["a.txt", "b.md", "c.rs", "in/d.TXT"]);
    assert_eq!(all.left_out, 0);
    let some = Rule {
        names: "*.txt, *.md".into(),
        ..rule("cat", "cow")
    };
    let some = room.find(&some);
    assert_eq!(room.names(&some), ["a.txt", "b.md", "in/d.TXT"]);
}

#[test]
fn what_would_stay_the_same_is_not_shown() {
    let room = Room::new(&[("a.txt", b"cat"), ("b.txt", b"Cat cat")]);
    let found = room.find(&rule("cat", "cat"));
    assert_eq!(room.names(&found), ["b.txt"]);
    assert_eq!(places(&found.files[0]).len(), 1);
}

#[test]
fn a_long_list_ends_and_says_so() {
    let room = Room::new(&[("a.txt", b"cat cat cat")]);
    let some = room.find_with(&rule("cat", "cow"), |finder| finder.most = 2);
    assert_eq!((places(&some.files[0]).len(), some.more), (2, true));
    let all = room.find_with(&rule("cat", "cow"), |finder| finder.most = 3);
    assert_eq!((places(&all.files[0]).len(), all.more), (3, false));
}

#[test]
fn a_long_line_is_shown_only_around_the_place() {
    let long = format!("{}cat{}", "ы".repeat(5_000), "я".repeat(5_000));
    let room = Room::new(&[("a.txt", long.as_bytes())]);
    let found = room.find(&rule("cat", "cow"));
    let place = &places(&found.files[0])[0];
    assert_eq!(place.before, "ы".repeat(AROUND / 2));
    assert_eq!(place.after, "я".repeat(AROUND / 2));
}

#[test]
fn a_search_that_is_stopped_finds_nothing() {
    let room = Room::new(&[("a.txt", b"cat")]);
    let (progress, stop) = (Progress::default(), AtomicBool::new(true));
    let finder = Finder::new(&rule("cat", "cow"), false, &progress, &stop).unwrap();
    assert_eq!(finder.find(room.0.path()).unwrap(), None);
    assert!(finder.find(&room.at("none")).is_err());
}

#[cfg(unix)]
mod on_unix {
    use std::os::unix::fs::{symlink, MetadataExt};

    use super::*;

    #[test]
    fn links_are_not_followed_and_two_names_of_a_file_count_once() {
        let room = Room::new(&[("a.txt", b"cat"), ("other/b.txt", b"x")]);
        fs::hard_link(room.at("a.txt"), room.at("second.txt")).unwrap();
        symlink(room.at("a.txt"), room.at("link.txt")).unwrap();
        symlink(room.at("other"), room.at("way")).unwrap();

        let found = room.find(&rule("cat", "cow"));

        assert_eq!(room.names(&found), ["a.txt"]);
        apply(&found);
        assert_eq!(room.read("second.txt"), b"cow");
        assert_eq!(fs::metadata(room.at("a.txt")).unwrap().nlink(), 2);
    }

    #[test]
    fn tags_and_rights_stay() {
        use std::os::unix::fs::PermissionsExt;

        let room = Room::new(&[("a.sh", b"cat")]);
        let path = room.at("a.sh");
        let tagged = xattr::set(&path, "user.oryn.tags", b"red").is_ok();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();

        apply(&room.find(&rule("cat", "cow")));

        assert_eq!(room.read("a.sh"), b"cow");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o750);
        if tagged {
            let tags = xattr::get(&path, "user.oryn.tags").unwrap();
            assert_eq!(tags.as_deref(), Some(&b"red"[..]));
        }
    }
}
