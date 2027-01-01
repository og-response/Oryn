use super::*;
use crate::{Change, Packing, Seal, Secret, Unseal};

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn put(files: &[&str], to: &str, moves: bool) -> Task {
    Task::Put {
        files: paths(files),
        to: to.into(),
        moves,
        checks: None,
    }
}

fn new_folder(folder: &str, name: &str) -> Task {
    Task::NewFolder {
        folder: folder.into(),
        name: name.into(),
    }
}

fn rename(folder: &str, old: &str, new: &str) -> Task {
    Task::Rename {
        folder: folder.into(),
        names: vec![(old.into(), new.into())],
    }
}

fn meet(a: &Task, b: &Task) -> bool {
    let (a, b) = (Reach::of(a), Reach::of(b));
    assert_eq!(a.meets(&b), b.meets(&a), "{a:?} {b:?}");
    a.meets(&b)
}

#[test]
fn work_that_has_nothing_to_do_with_a_copy_goes_on_beside_it() {
    for moves in [false, true] {
        let copy = put(&["/home/Set", "/home/a"], "/disk/Work", moves);
        for other in [
            new_folder("/home", "New"),
            new_folder("/disk/Work", "New"),
            rename("/disk/Work", "b", "c"),
            Task::Trash(paths(&["/home/b", "/home/Set 2", "/disk/Work/b"])),
            Task::Delete(paths(&["/disk/Other"])),
            Task::Permit(paths(&["/disk/Work/b"]), Change::default()),
            put(&["/home/b"], "/disk/Work", false),
        ] {
            assert!(!meet(&copy, &other), "{other:?}");
        }
    }
}

#[test]
fn work_on_the_files_of_a_copy_waits_for_it() {
    for moves in [false, true] {
        let copy = put(&["/home/Set", "/home/a"], "/disk/Work", moves);
        for other in [
            new_folder("/disk/Work/Set", "New"),
            rename("/disk", "Work", "Play"),
            rename("/home", "a", "b"),
            Task::Trash(paths(&["/home/Set/x"])),
            Task::Trash(paths(&["/home"])),
            Task::Delete(paths(&["/disk/Work/a"])),
            Task::Permit(paths(&["/disk"]), Change::default()),
            put(&["/other/a"], "/disk/Work", false),
            put(&["/disk/Work/Set/x"], "/other", false),
        ] {
            assert!(meet(&copy, &other), "{other:?}");
        }
    }
}

#[test]
fn a_folder_can_be_made_where_a_copy_reads_but_not_where_a_move_takes_away() {
    let inside = new_folder("/home/Set", "New");
    assert!(!meet(&put(&["/home/Set"], "/disk", false), &inside));
    assert!(meet(&put(&["/home/Set"], "/disk", true), &inside));
    let twice = put(&["/home/Set"], "/other", false);
    assert!(!meet(&put(&["/home/Set"], "/disk", false), &twice));
}

#[test]
fn what_goes_into_a_new_folder_waits_until_it_is_made() {
    let new = new_folder("/home", "New");
    assert!(meet(&new, &new_folder("/home/New", "In")));
    assert!(meet(&new, &put(&["/disk/a"], "/home/New", false)));
    assert!(meet(&new, &put(&["/home/New/a"], "/disk", false)));
    assert!(!meet(&new, &put(&["/home"], "/disk", false)));
}

#[test]
fn capitals_count_only_where_the_system_tells_them_apart() {
    let (a, b) = (rename("/home", "a", "b"), rename("/home", "A", "c"));
    assert_eq!(meet(&a, &b), !cfg!(target_os = "linux"));
}

#[test]
fn names_that_change_places_need_the_folder_for_themselves() {
    let swap = |a: &str, b: &str| Task::Rename {
        folder: "/home".into(),
        names: vec![(a.into(), b.into()), (b.into(), a.into())],
    };
    assert!(meet(&swap("a", "b"), &swap("c", "d")));
    assert!(!meet(&swap("a", "b"), &rename("/home", "c", "d")));
}

#[test]
fn undoing_reaches_both_places_of_each_file() {
    let [before, now] = ["/home/a", "/disk/a"].map(PathBuf::from);
    let steps = [
        Step::Moved {
            before,
            now,
            id: None,
        },
        Step::Folder("/home/New".into()),
    ];
    let back = Reach::back(&steps);
    for name in ["/home/a", "/disk/a", "/home/New/x"] {
        assert!(back.meets(&Reach::of(&Task::Trash(paths(&[name])))));
    }
    assert!(!back.meets(&Reach::of(&Task::Trash(paths(&["/home/b"])))));
    assert!(!Reach::of(&Task::Undo(None)).meets(&back));
}

#[test]
fn only_what_is_copied_keeps_disks_busy() {
    let here = std::env::temp_dir();
    let file = here.join("a").to_string_lossy().into_owned();
    let to = here.to_string_lossy().into_owned();
    let copy = Disks::of(&put(&[&file], &to, false));
    assert!(!copy.is_empty() && copy.meets(&copy));
    let moved = Disks::of(&put(&[&file], &to, true));
    assert!(moved.is_empty() && !moved.meets(&copy));
    let gone = here.join("no such folder");
    assert!(Disks::of(&put(&[&file], &gone.to_string_lossy(), false)).is_empty());
    assert!(Disks::of(&new_folder(&to, "New")).is_empty());
    let step = Step::Moved {
        before: here.join("a"),
        now: here.join("b"),
        id: None,
    };
    assert!(Disks::back(&[step]).is_empty(), "one disk needs no copy");
}

fn compress(files: &[&str], name: &str) -> Task {
    Task::Compress {
        files: paths(files),
        name: name.into(),
        packing: Packing::default(),
        password: None,
    }
}

#[test]
fn an_archive_and_what_comes_of_it_wait_for_each_other() {
    let extract = |file| Task::Extract(paths(&[file]));
    let pack = compress(&["/home/Set", "/home/a"], "Set.zip");
    for other in [
        Task::Trash(paths(&["/home/Set/x"])),
        rename("/home", "a", "b"),
        extract("/home/Set.zip"),
        compress(&["/home/b"], "Set.zip"),
    ] {
        assert!(meet(&pack, &other), "{other:?}");
    }
    assert!(!meet(&pack, &extract("/home/b.zip")));
    let open = extract("/home/b.tar.gz");
    for other in [
        put(&["/home/b/x"], "/disk", false),
        Task::Delete(paths(&["/home/b.tar.gz"])),
        new_folder("/home", "b"),
        extract("/home/b.zip"),
    ] {
        assert!(meet(&open, &other), "{other:?}");
    }
    assert!(!meet(&open, &Task::Trash(paths(&["/home/c"]))));
}

#[test]
fn archives_keep_the_disk_busy() {
    let file = std::env::temp_dir().join("a.zip");
    let file = file.to_string_lossy();
    let extract = Disks::of(&Task::Extract(paths(&[&file])));
    let pack = Disks::of(&compress(&[&file], "b.zip"));
    assert!(!extract.is_empty() && extract.meets(&pack));
}

#[test]
fn an_encrypted_file_and_what_comes_of_it_wait_for_each_other() {
    let secret = || Secret::new("abc");
    let seal = |file: &str| Task::Encrypt {
        files: paths(&[file]),
        with: Seal::Passphrase(secret()),
    };
    let unseal = |file: &str| Task::Decrypt {
        files: paths(&[file]),
        with: Unseal::Passphrase(secret()),
    };
    for other in [
        rename("/home", "a.txt", "b"),
        unseal("/home/a.txt.age"),
        seal("/home/a.txt"),
        Task::Trash(paths(&["/home"])),
    ] {
        assert!(meet(&seal("/home/a.txt"), &other), "{other:?}");
    }
    for other in [seal("/home/b.txt"), unseal("/home/a.txt 2.age")] {
        assert!(!meet(&seal("/home/a.txt"), &other), "{other:?}");
    }
    let file = std::env::temp_dir()
        .join("a")
        .to_string_lossy()
        .into_owned();
    let (one, two) = (Disks::of(&seal(&file)), Disks::of(&unseal(&file)));
    assert!(!one.is_empty() && one.meets(&two));
    assert!(!format!("{:?}", seal(&file)).contains("abc"));
}

#[test]
fn a_join_keeps_every_part_and_the_checksum_where_they_are() {
    let join = Task::Join("/home/a.001".into());
    for name in ["a.001", "a.002", "a.sha256"] {
        assert!(meet(&join, &rename("/home", name, "b")), "{name}");
        assert!(meet(
            &join,
            &Task::Trash(vec![format!("/home/{name}").into()])
        ));
    }
    assert!(!meet(&join, &rename("/home", "c", "d")));
}

#[test]
fn files_that_go_into_a_new_folder_are_waited_for() {
    let gather = Task::Gather {
        files: vec!["/home/a".into(), "/home/b".into()],
        name: "New".into(),
    };
    let file = |name: &str| Task::NewFile {
        folder: "/home".into(),
        name: name.into(),
    };
    assert!(meet(&gather, &new_folder("/home/New", "In")));
    assert!(meet(&gather, &file("New")) && meet(&gather, &Task::Trash(vec!["/home/a".into()])));
    assert!(!meet(&gather, &file("c")));
    let text = || Task::PasteAsFile {
        folder: "/home".into(),
        pasted: crate::host::work::Pasted::Text("a".into()),
    };
    assert!(meet(&text(), &text()) && meet(&text(), &file("Pasted text.txt")));
    assert!(!meet(&text(), &file("c")));
}
