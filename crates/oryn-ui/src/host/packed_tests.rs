use super::*;
use crate::host::shed::{Fake, fake, pack};
use crate::{Trouble, Troubles};

struct Room(PathBuf);

impl Room {
    fn new(name: &str) -> Room {
        let room = std::env::temp_dir().join(format!("oryn-packed-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(room.join("in/docs")).expect("a folder");
        fs::write(room.join("in/docs/a.txt"), "alpha").expect("a file");
        fs::write(room.join("in/.top"), "top").expect("a file");
        pack(&room.join("a.zip"), &room.join("in"));
        Room(room)
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn files(&self, paths: &[&str]) -> Option<Inside> {
        let paths: Vec<_> = paths.iter().map(|path| self.at(path)).collect();
        inside(&archives(), &paths)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn archives() -> Fake {
    fake(|_, _| Ok(Troubles::default()))
}

#[test]
fn files_of_one_folder_in_an_archive_go_together() {
    let room = Room::new("inside");
    let both = room.files(&["a.zip/docs/a", "a.zip/docs/b"]).expect("both");
    assert_eq!(both.archive, room.at("a.zip"));
    assert_eq!(
        (&both.folder[..], both.names.join(" ")),
        ("docs", "a b".into())
    );
    assert_eq!(room.files(&["a.zip/docs"]).expect("one").folder, "");
    pack(&room.at("b.zip"), &room.at("in"));
    for not in [
        &["a.zip"][..],
        &["in/docs"],
        &["a.zip/docs", "in/docs"],
        &["a.zip/docs", "a.zip/docs/a"],
        &["a.zip/docs", "b.zip/docs"],
        &[],
    ] {
        assert_eq!(room.files(not), None, "{not:?}");
    }
}

#[test]
fn a_folder_in_an_archive_lists_with_the_way_to_it() {
    let room = Room::new("list");
    let folder = list(&archives(), &room.at("a.zip")).expect("an archive");
    let folder = folder.expect("a folder");
    assert_eq!(folder.archive, room.at("a.zip").to_str().map(String::from));
    let entries: Vec<_> = folder.entries.iter().collect();
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .any(|e| e.name == "docs" && e.folder && !e.hidden)
    );
    assert!(
        entries
            .iter()
            .any(|e| e.name == ".top" && e.hidden && e.size == 3)
    );
    let folder = list(&archives(), &room.at("a.zip/docs")).expect("an archive");
    let labels = folder.expect("a folder").trail.into_iter().rev();
    let labels: Vec<_> = labels.take(2).map(|crumb| crumb.label).collect();
    assert_eq!(labels, ["docs", "a.zip"]);
    assert!(list(&archives(), &room.at("in")).is_none());
    let gone = list(&archives(), &room.at("a.zip/gone")).expect("an archive");
    assert!(gone.err().expect("none").contains("it is damaged"));
}

#[test]
fn a_path_leads_into_an_archive() {
    let room = Room::new("find");
    let find = |path: &str| find(&archives(), &room.at(path));
    assert_eq!(find("a.zip"), Some(Ok(room.at("a.zip").into())));
    assert_eq!(find("a.zip/docs/"), Some(Ok(room.at("a.zip/docs").into())));
    let file = FoundPath {
        folder: room.at("a.zip/docs"),
        file: Some("a.txt".into()),
    };
    assert_eq!(find("a.zip/docs/a.txt"), Some(Ok(file)));
    assert_eq!(find("a.zip/no"), Some(Err("it is damaged".into())));
    assert_eq!(find("in"), None);
    fs::write(room.at("a.zip"), "").expect("a file");
    assert_eq!(find("a.zip"), Some(Err("it is damaged".into())));
}

#[test]
fn a_file_is_taken_aside_and_goes_unless_it_is_kept() {
    let room = Room::new("take");
    let shelf = Shelf::new(Some(&room.at("notes")));
    let files = room.files(&["a.zip/docs/a.txt"]).expect("a file");
    let taken = shelf.take_to_look_at(&archives(), &files).expect("a file");
    let path = taken.files[0].clone();
    assert_eq!(fs::read(&path).expect("a file"), b"alpha");
    drop(taken);
    assert!(!path.exists() && !path.parent().expect("a folder").exists());

    let kept = shelf.take(&archives(), &files).expect("a file").keep();
    assert!(kept[0].metadata().expect("a file").permissions().readonly());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let place = kept[0].parent().expect("a folder");
        let mode = place.metadata().expect("a folder").permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    shelf.clear();
    assert!(kept[0].exists(), "it may still be open");
    let other = Shelf::new(None).0;
    assert!(other.starts_with(std::env::temp_dir()));
}

#[cfg(unix)]
#[test]
fn what_was_taken_aside_a_day_ago_goes() {
    let room = Room::new("clear");
    let shelf = Shelf::new(Some(&room.at("notes")));
    let place = shelf.place().expect("a folder");
    let old = SystemTime::now() - KEPT * 2;
    let folder = fs::File::open(&place).expect("a folder");
    folder.set_modified(old).expect("an old folder");
    let fresh = shelf.place().expect("a folder");
    shelf.clear();
    assert!(!place.exists() && fresh.exists());
}

#[test]
fn what_cannot_be_taken_is_told() {
    let room = Room::new("fails");
    let shelf = Shelf::new(Some(&room.at("notes")));
    let why = |archives: &Fake, path: &str| {
        let files = room.files(&[path]).expect("a path in an archive");
        shelf.take(archives, &files).err()
    };
    let gone = why(&archives(), "a.zip/docs/gone.txt");
    assert_eq!(gone.as_deref(), Some("it is not in the archive any more"));
    let mut locked = archives();
    locked.fails = Some("it is locked");
    assert_eq!(why(&locked, "a.zip/docs").as_deref(), Some("it is locked"));
    let mut partly = archives();
    partly.troubles.count = 1;
    partly.troubles.list.push(Trouble {
        path: "docs/link".into(),
        why: "it leads out".into(),
    });
    assert_eq!(why(&partly, "a.zip/docs").as_deref(), Some("it leads out"));
    assert_eq!(
        fs::read_dir(room.at("notes/opened")).expect("it").count(),
        0
    );

    let large = fs::File::create(room.at("in/large")).expect("a file");
    large.set_len(MOST_TO_LOOK_AT + 1).expect("a large file");
    let files = room.files(&["a.zip/large"]).expect("a file");
    let refused = shelf.take_to_look_at(&archives(), &files).err();
    assert!(refused.expect("too much").contains("Copy it out first"));
    fs::write(room.at("file"), "").expect("a file");
    let nowhere = Shelf::new(Some(&room.at("file")));
    assert!(nowhere.take(&archives(), &files).is_err());
}
