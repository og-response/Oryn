use std::fs;
use std::path::Path;

use super::super::diff::Kind;
use super::super::room::Room;
use super::*;

static GO: AtomicBool = AtomicBool::new(false);

fn of(room: &Room) -> Repository {
    Repository::of(room.folder.path()).expect("a repository")
}

fn changes(room: &Room) -> Changes {
    of(room).changes(&GO).expect("its changes")
}

fn files(room: &Room) -> Vec<(String, Option<Mark>, Option<Mark>)> {
    let files = changes(room).files.into_iter();
    files
        .map(|file| (file.path, file.staged, file.unstaged))
        .collect()
}

fn right(
    files: &[(&str, Option<Mark>, Option<Mark>)],
) -> Vec<(String, Option<Mark>, Option<Mark>)> {
    let files = files.iter();
    files
        .map(|(path, a, b)| (path.to_string(), *a, *b))
        .collect()
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

fn text(room: &Room, name: &str) -> String {
    fs::read_to_string(room.path(name)).unwrap()
}

fn hook(room: &Room, name: &str, script: &str) {
    let path = room.path(".git/hooks").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn clone_of(there: &Path) -> Room {
    let room = Room::new();
    room.git(&["remote", "add", "origin", there.to_str().unwrap()]);
    room
}

#[test]
fn files_are_staged_and_taken_back_one_by_one() {
    use Mark::{Added, Changed, Deleted, New};
    let room = Room::new();
    for name in ["[id].tsx", "i.tsx", "gone", "и мя"] {
        room.put(name, "1\n");
    }
    room.commit();
    for name in ["[id].tsx", "i.tsx", "и мя"] {
        room.put(name, "2\n");
    }
    fs::remove_file(room.path("gone")).unwrap();
    room.put("new/a", "");
    let start = [
        ("[id].tsx", None, Some(Changed)),
        ("gone", None, Some(Deleted)),
        ("i.tsx", None, Some(Changed)),
        ("и мя", None, Some(Changed)),
        ("new/", None, Some(New)),
    ];
    assert_eq!(files(&room), right(&start));

    let all = paths(&["[id].tsx", "gone", "и мя", "new/"]);
    of(&room).stage(&all).unwrap();
    room.put("и мя", "3\n");
    let staged = [
        ("[id].tsx", Some(Changed), None),
        ("gone", Some(Deleted), None),
        ("i.tsx", None, Some(Changed)),
        ("new/a", Some(Added), None),
        ("и мя", Some(Changed), Some(Changed)),
    ];
    assert_eq!(files(&room), right(&staged));

    of(&room).unstage(&paths(&["[id].tsx"])).unwrap();
    assert_eq!(files(&room)[0], right(&start)[0]);
    of(&room).unstage(&[]).unwrap();
    assert_eq!(files(&room).len(), 5);
}

#[test]
fn discard_puts_back_the_named_file_only() {
    let room = Room::new();
    for name in ["[id].tsx", "i.tsx", "gone"] {
        room.put(name, "1\n");
    }
    room.commit();
    for name in ["[id].tsx", "i.tsx"] {
        room.put(name, "2\n");
    }
    fs::remove_file(room.path("gone")).unwrap();
    of(&room).discard("[id].tsx").unwrap();
    of(&room).discard("gone").unwrap();
    assert_eq!(text(&room, "[id].tsx"), "1\n");
    assert_eq!(text(&room, "gone"), "1\n");
    assert_eq!(text(&room, "i.tsx"), "2\n");
}

#[test]
fn the_first_commit_and_the_next() {
    let room = Room::new();
    room.put("a", "1\n");
    room.put("b", "1\n");
    of(&room).stage(&paths(&["a", "b"])).unwrap();
    of(&room).unstage(&paths(&["b"])).unwrap();
    let before = changes(&room);
    assert!(before.head.first && !before.head.upstream && before.branches.is_empty());
    let diff = of(&room).diff("a", true, &GO).unwrap();
    assert_eq!(diff.lines[1].kind, Kind::Added);
    of(&room).commit("# One\n\nand more\n\n").unwrap();
    let after = changes(&room);
    assert!(!after.head.first);
    assert_eq!(
        (&after.head.branch[..], after.branches),
        ("main", paths(&["main"]))
    );
    assert_eq!(files(&room), right(&[("b", None, Some(Mark::New))]));

    room.put("a", "1\n2\n");
    let diff = of(&room).diff("a", false, &GO).unwrap();
    let last = diff.lines.last().unwrap();
    assert_eq!(
        (last.kind, last.new, &last.text[..]),
        (Kind::Added, Some(2), "2")
    );
    let new = of(&room).new_file("b").unwrap();
    assert_eq!(new.lines.len(), 1);
    assert!(of(&room).new_file(".git").unwrap().lines.is_empty());
    assert!(matches!(of(&room).new_file("none"), Err(Trouble::Said(_))));
}

#[test]
fn a_commit_that_a_hook_refuses_says_what_the_hook_said() {
    let room = Room::new();
    hook(&room, "pre-commit", "echo 'Tests are red' >&2; exit 1");
    room.put("a", "1\n");
    of(&room).stage(&paths(&["a"])).unwrap();
    let refused = of(&room).commit("One");
    let Err(Trouble::Said(said)) = refused else {
        panic!("{refused:?}");
    };
    assert!(said.contains("Tests are red"), "{said}");
    assert!(changes(&room).head.first);
}

#[test]
fn what_a_hook_leaves_running_holds_nothing_up() {
    let room = Room::new();
    hook(&room, "pre-commit", "sleep 20 &");
    room.put("a", "1\n");
    of(&room).stage(&paths(&["a"])).unwrap();
    let start = std::time::Instant::now();
    of(&room).commit("One").unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn branches_are_made_and_changed() {
    let room = Room::new();
    room.put("a", "1\n");
    room.commit();
    of(&room).switch("work/наш", true).unwrap();
    assert_eq!(changes(&room).head.branch, "work/наш");
    of(&room).switch("main", false).unwrap();
    let all = changes(&room);
    assert_eq!(all.head.branch, "main");
    assert_eq!(all.branches.len(), 2);
    for (name, create) in [("main", true), ("none", false), ("-f", true), ("a b", true)] {
        let refused = of(&room).switch(name, create);
        assert!(matches!(refused, Err(Trouble::Said(_))), "{name}");
    }
    assert_eq!(changes(&room).branches.len(), 2);
}

#[test]
fn commits_go_to_the_other_repository_and_come_from_it() {
    let there = tempfile::tempdir().unwrap();
    let bare = Room::new();
    bare.git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        there.path().to_str().unwrap(),
    ]);
    let alone = Room::new();
    alone.put("a", "1\n");
    alone.commit();
    assert_eq!(of(&alone).push(false, &GO), Err(Trouble::NoRemote));

    let one = clone_of(there.path());
    one.put("a", "1\n");
    one.commit();
    of(&one).push(false, &GO).unwrap();
    assert!(changes(&one).head.upstream);
    let two = clone_of(there.path());
    two.git(&["fetch", "-q", "origin"]);
    two.git(&["checkout", "-q", "-B", "main", "--track", "origin/main"]);

    one.put("a", "2\n");
    one.commit();
    assert_eq!(changes(&one).head.ahead, 1);
    of(&one).push(true, &GO).unwrap();
    assert_eq!(changes(&one).head.ahead, 0);
    of(&two).pull(&GO).unwrap();
    assert_eq!(text(&two, "a"), "2\n");

    one.put("a", "3\n");
    one.commit();
    of(&one).push(true, &GO).unwrap();
    two.put("a", "other\n");
    two.commit();
    assert!(matches!(of(&two).pull(&GO), Err(Trouble::Said(_))));
    assert_eq!(text(&two, "a"), "other\n");
    let state = changes(&two);
    assert_eq!((state.head.ahead, state.head.behind), (1, 1));
    assert!(matches!(of(&two).push(true, &GO), Err(Trouble::Said(_))));
    let stopped = AtomicBool::new(true);
    assert_eq!(of(&two).push(true, &stopped), Err(Trouble::Stopped));
}

#[test]
fn a_conflict_is_told() {
    let room = Room::new();
    room.put("a", "1\n");
    room.commit();
    of(&room).switch("other", true).unwrap();
    room.put("a", "2\n");
    room.commit();
    of(&room).switch("main", false).unwrap();
    room.put("a", "3\n");
    room.commit();
    let merge = of(&room).command().map(|mut git| {
        git.args(["merge", "-q", "other"]);
        say(git, b"", None)
    });
    assert!(merge.unwrap().is_err());
    let conflict = Some(Mark::Conflict);
    assert_eq!(files(&room), right(&[("a", conflict, conflict)]));
    assert!(!of(&room).diff("a", false, &GO).unwrap().lines.is_empty());
}

#[test]
fn a_repository_that_git_refuses_says_why() {
    let room = Room::new();
    room.put(".git/config", "[core\n");
    assert!(matches!(of(&room).changes(&GO), Err(Trouble::Said(_))));
    let stopped = AtomicBool::new(true);
    assert_eq!(of(&room).changes(&stopped), Err(Trouble::Stopped));
}

#[test]
fn many_files_are_cut_and_odd_names_are_counted() {
    let mut all = Changes::default();
    for index in 0..=MOST_FILES {
        all.take(&format!("? {index}"));
    }
    all.take("? od\u{fffd}d");
    all.take("nothing");
    assert!(all.more);
    assert_eq!((all.files.len(), all.left_out), (MOST_FILES, 1));
}
