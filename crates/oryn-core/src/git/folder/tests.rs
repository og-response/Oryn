use std::fs;

use super::super::program::freed;
use super::*;

struct Room {
    folder: tempfile::TempDir,
}

impl Room {
    fn empty() -> Room {
        Room {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn new() -> Room {
        let room = Room::empty();
        room.git(&["init", "-q", "-b", "main", "."]);
        for (name, value) in [
            ("user.name", "A"),
            ("user.email", "a@example.com"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            room.git(&["config", name, value]);
        }
        room
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn git(&self, args: &[&str]) {
        self.git_in("", args);
    }

    fn git_in(&self, folder: &str, args: &[&str]) {
        let mut command = Command::new(program().expect("the tests need Git"));
        freed(&mut command)
            .current_dir(self.path(folder))
            .args(args);
        let done = command.output().unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "all"]);
    }

    fn look(&self, folder: &str) -> Option<FolderState> {
        let folder = self.path(folder);
        Repository::of(&folder)?.state(&folder, &AtomicBool::new(false))
    }

    fn marks(&self, folder: &str) -> Vec<(String, Mark)> {
        let marks = self.look(folder).expect("a repository").marks;
        let mut marks: Vec<_> = marks.into_iter().collect();
        marks.sort_by(|a, b| a.0.cmp(&b.0));
        marks
    }
}

fn right(marks: &[(&str, Mark)]) -> Vec<(String, Mark)> {
    let marks = marks.iter();
    marks
        .map(|(name, mark)| (name.to_string(), *mark))
        .collect()
}

#[test]
fn a_folder_without_a_repository_has_no_state() {
    let room = Room::empty();
    room.put("a", "");
    assert_eq!(room.look(""), None);
    room.put(".git/not", "a repository");
    assert_eq!(room.look(""), None);
    assert_eq!(room.look("gone"), None);
}

#[test]
fn each_file_and_folder_has_its_mark() {
    let room = Room::new();
    for name in ["same", "changed", "staged", "both", "deep/one/a", "calm/a"] {
        room.put(name, "one");
    }
    room.commit();
    for name in ["changed", "staged", "deep/one/a"] {
        room.put(name, "another");
    }
    room.put("added", "");
    room.git(&["add", "staged", "added"]);
    room.git(&["rm", "-q", "--cached", "both"]);
    room.put("new", "");
    room.put("fresh/in/a", "");
    let top = [
        ("added", Mark::Added),
        ("both", Mark::Changed),
        ("changed", Mark::Changed),
        ("deep", Mark::Changed),
        ("fresh", Mark::New),
        ("new", Mark::New),
        ("staged", Mark::Changed),
    ];
    assert_eq!(room.marks(""), right(&top));
    assert_eq!(room.marks("deep"), right(&[("one", Mark::Changed)]));
    assert_eq!(room.marks("deep/one"), right(&[("a", Mark::Changed)]));
    assert_eq!(room.marks("calm"), []);
    assert!(room.look("fresh").unwrap().all_new);
    assert!(room.look("fresh/in").unwrap().all_new);
    assert!(!room.look("").unwrap().all_new);
}

#[test]
fn names_with_special_characters_are_whole() {
    let room = Room::new();
    let names: &[&str] = if cfg!(windows) {
        &["two words", "Ёлка", "[a]", "-n", "e\u{301}"]
    } else {
        &[
            "two words",
            "Ёлка",
            "[a]",
            "-n",
            "e\u{301}",
            "line\nend",
            "q\"\\",
        ]
    };
    for name in names {
        room.put(&format!("in {name}/{name}"), "");
    }
    room.commit();
    for name in names {
        room.put(&format!("in {name}/{name}"), "more");
        let own = in_one_spelling(name);
        let own = [(&own[..], Mark::Changed)];
        assert_eq!(room.marks(&format!("in {name}")), right(&own));
    }
    assert_eq!(room.marks("").len(), names.len());
}

#[test]
fn the_branch_is_told_with_how_far_it_is_from_its_origin() {
    let room = Room::new();
    let state = room.look("").unwrap();
    assert_eq!((&state.branch[..], state.detached), ("main", false));
    room.commit();
    room.git(&["branch", "origin"]);
    room.git(&["branch", "-u", "origin"]);
    room.commit();
    room.commit();
    let state = room.look("").unwrap();
    assert_eq!((state.ahead, state.behind), (2, 0));
    room.git(&["checkout", "-q", "origin"]);
    room.git(&["branch", "-u", "main"]);
    let state = room.look("").unwrap();
    assert_eq!((&state.branch[..], state.behind), ("origin", 2));
    room.git(&["checkout", "-q", "--detach"]);
    let state = room.look("").unwrap();
    assert!(state.detached && state.branch.len() == 7);
}

#[test]
fn a_conflict_is_told_up_to_the_top() {
    let room = Room::new();
    room.put("in/a", "one");
    room.commit();
    room.git(&["checkout", "-q", "-b", "other"]);
    room.put("in/a", "two");
    room.commit();
    room.git(&["checkout", "-q", "main"]);
    room.put("in/a", "three");
    room.commit();
    let mut merge = Command::new(program().unwrap());
    freed(&mut merge)
        .current_dir(room.path(""))
        .args(["merge", "other"]);
    assert!(!merge.output().unwrap().status.success());
    room.put("in/b", "");
    assert_eq!(room.marks(""), right(&[("in", Mark::Conflict)]));
    let inside = [("a", Mark::Conflict), ("b", Mark::New)];
    assert_eq!(room.marks("in"), right(&inside));
}

#[test]
fn another_worktree_has_its_own_state_and_the_folder_of_git_none() {
    let room = Room::new();
    room.put("a", "");
    room.commit();
    room.git(&["worktree", "add", "-q", "side"]);
    room.put("side/a", "more");
    assert_eq!(room.marks("side"), right(&[("a", Mark::Changed)]));
    assert_eq!(room.look("side").unwrap().branch, "side");
    assert_eq!(room.look(".git"), None);
    assert_eq!(room.look(".git/hooks"), None);
}

#[test]
fn no_program_that_a_repository_names_is_run() {
    let room = Room::new();
    room.put("a", "one");
    room.put(".gitattributes", "a filter=bad\n");
    room.commit();
    let ran = room.path("ran").to_string_lossy().replace('\\', "/");
    let bad = format!("touch '{ran}'; cat");
    let settings = [
        ("core.fsmonitor", &bad),
        ("filter.bad.clean", &bad),
        ("filter.bad.process", &bad),
        ("filter.bad.required", &"true".to_string()),
    ];
    for (name, value) in settings {
        room.git(&["config", name, value]);
    }
    for hook in ["post-index-change", "fsmonitor-watchman"] {
        room.put(
            &format!(".git/hooks/{hook}"),
            &format!("#!/bin/sh\n{bad}\n"),
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = room.path(&format!(".git/hooks/{hook}"));
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    room.put("a", "two");
    assert_eq!(room.marks(""), right(&[("a", Mark::Changed)]));
    assert!(!room.path("ran").exists());
    room.git(&["config", "filter.b=d.clean", &bad]);
    assert_eq!(room.look(""), None);
    assert!(!room.path("ran").exists());
    let mut careless = Command::new(program().unwrap());
    let ended = freed(&mut careless)
        .current_dir(room.path(""))
        .arg("status")
        .output();
    assert!(ended.is_ok());
    assert!(room.path("ran").exists(), "without care they are run");
}

#[test]
fn a_look_leaves_the_repository_as_it_was() {
    let room = Room::new();
    room.put("a", "one");
    room.commit();
    room.put("a", "one");
    let index = || fs::read(room.path(".git/index")).unwrap();
    let before = index();
    room.look("").unwrap();
    assert_eq!(index(), before);
}

#[test]
fn a_look_ends_when_it_is_stopped() {
    let room = Room::new();
    let folder = room.path("");
    let repository = Repository::of(&folder).unwrap();
    let begun = Instant::now();
    let mut command = quiet(program().unwrap(), &folder);
    command
        .args(["cat-file", "--batch"])
        .stdin(std::process::Stdio::piped());
    let until = Instant::now() + LONGEST;
    let stop = AtomicBool::new(true);
    assert_eq!(read(command, until, &stop, |_| {}), None);
    assert!(begun.elapsed() < LONGEST);
    assert!(repository.state(&folder, &AtomicBool::new(false)).is_some());
}

#[test]
fn a_record_without_an_end_is_not_taken() {
    let mut taken = Vec::new();
    let mut take = |record: &str| taken.push(record.to_string());
    assert_eq!(records(&b"a\0b\0"[..], &mut take), Some(()));
    assert_eq!(records(&b"c\0d"[..], &mut take), None);
    let long = vec![b'x'; LONGEST_RECORD as usize + 1];
    assert_eq!(records(&long[..], &mut take), None);
    assert_eq!(taken, ["a", "b", "c"]);
}

#[test]
fn a_name_is_found_in_either_spelling() {
    let mark = Mark::New;
    let marks = [("a", mark), ("\u{e9}", mark)];
    let state = FolderState {
        marks: marks.map(|(name, mark)| (name.to_string(), mark)).into(),
        ..FolderState::default()
    };
    let marks = state.with_both_spellings().marks;
    assert_eq!(marks.contains_key("e\u{301}"), HAS_ONE_SPELLING);
    assert!(marks.contains_key("\u{e9}"));
}

#[test]
#[cfg(target_os = "linux")]
fn two_spellings_are_two_files() {
    let room = Room::new();
    let (one, two) = ("in/\u{e9}", "in/e\u{301}");
    room.git(&["config", "core.precomposeunicode", "false"]);
    room.put(one, "");
    room.put(two, "");
    room.commit();
    room.put(two, "more");
    let state = room.look("in").unwrap().with_both_spellings();
    assert_eq!(state.marks.into_keys().collect::<Vec<_>>(), [&two[3..]]);
}

#[test]
fn what_is_ignored_in_a_new_folder_has_no_mark() {
    let room = Room::new();
    room.put(".gitignore", "*.log\nbuilt/\n");
    room.commit();
    for name in ["a", "x.log", "built/a", "logs/y.log", "sub/z.log", "sub/a"] {
        room.put(&format!("fresh/{name}"), "");
    }
    let state = room.look("fresh").unwrap();
    assert!(state.all_new && state.marks.is_empty());
    let mut ignored: Vec<_> = state.ignored.into_iter().collect();
    ignored.sort();
    assert_eq!(ignored, ["built", "logs", "x.log"]);
    assert!(room.look("").unwrap().ignored.is_empty());
}

#[test]
fn the_places_that_git_changes_are_known() {
    let room = Room::new();
    let places = |folder: &str| {
        let repository = Repository::of(&room.path(folder)).unwrap();
        let mut found = Vec::new();
        for place in repository.places() {
            found.push(place.canonicalize().unwrap());
        }
        found
    };
    let right = |names: &[&str]| -> Vec<PathBuf> {
        let names = names.iter().map(|name| room.path(name));
        names.map(|path| path.canonicalize().unwrap()).collect()
    };
    assert_eq!(places(""), right(&[".git", ".git/refs"]));
    room.commit();
    room.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let origin = ".git/refs/remotes/origin";
    assert_eq!(places(""), right(&[".git", origin]));
    room.git(&["worktree", "add", "-q", "-b", "work/one", "side"]);
    let side = ".git/worktrees/side";
    assert_eq!(places("side"), right(&[side, origin]));
    room.git(&["update-ref", "refs/remotes/origin/work/one", "HEAD"]);
    let work = ".git/refs/remotes/origin/work";
    assert_eq!(places("side"), right(&[side, work]));
}

#[test]
fn what_only_looks_like_a_repository_is_none() {
    let room = Room::empty();
    let is_one = || Repository::of(&room.path("")).is_some();
    fs::create_dir(room.path(".git")).unwrap();
    assert!(!is_one());
    fs::remove_dir(room.path(".git")).unwrap();
    let long = "gitdir: ".to_string() + &"a".repeat(20_000);
    for link in ["", "gitdir: nowhere", &long] {
        room.put(".git", link);
        assert!(!is_one());
    }
    fs::create_dir(room.path("there")).unwrap();
    room.put("there/HEAD", "");
    room.put(".git", "gitdir: there\n");
    assert!(is_one());
    assert_eq!(room.look(""), None);
}

#[test]
fn odd_records_are_passed_over() {
    let mut reader = Reader::new(Path::new("in")).unwrap();
    let odd = [
        "",
        "odd",
        "# odd",
        "# odd odd",
        "# branch.ab x",
        "x y",
        "1 M.",
        "u UU",
        "? elsewhere",
        "1 M. N... 0 0 0 a a other/file",
    ];
    for record in odd {
        reader.take(record);
    }
    assert_eq!(reader.state, FolderState::default());
    reader.take("? in/");
    assert!(reader.state.all_new && reader.state.marks.is_empty());
}

#[test]
fn a_look_ends_at_a_record_that_is_too_long() {
    let room = Room::new();
    room.put("long", &"x".repeat(200_000));
    room.commit();
    let mut command = quiet(program().unwrap(), &room.path(""));
    command.args(["cat-file", "blob", "HEAD:long"]);
    let until = Instant::now() + LONGEST;
    let read = read(command, until, &AtomicBool::new(false), |_| {});
    assert_eq!(read, None);
}
