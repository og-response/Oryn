use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use super::shed::{Full, Halfway, Raced, Unmovable};
use super::*;

const MAX: u64 = 1 << 20;

struct Room(tempfile::TempDir);

impl Room {
    fn new() -> Room {
        Room(tempfile::tempdir().unwrap())
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        fs::write(self.at(name), bytes).unwrap();
        self.at(name)
    }

    fn names(&self) -> Vec<String> {
        let files = fs::read_dir(self.0.path()).unwrap();
        let name = |file: io::Result<fs::DirEntry>| file.unwrap().file_name();
        let mut names: Vec<_> = files
            .map(|file| name(file).to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn open(path: &Path) -> (TextFile, String) {
    TextFile::open(path, MAX).unwrap()
}

fn trouble(path: &Path) -> String {
    TextFile::open(path, MAX).err().unwrap()
}

fn lock(path: &Path, locked: bool) {
    let mut rights = fs::metadata(path).unwrap().permissions();
    rights.set_readonly(locked);
    fs::set_permissions(path, rights).unwrap();
}

fn utf16(text: &str, big: bool) -> Vec<u8> {
    let bytes = |unit: u16| {
        if big {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        }
    };
    let marked = format!("\u{feff}{text}");
    marked.encode_utf16().flat_map(bytes).collect()
}

#[test]
fn a_text_stays_in_its_encoding() {
    let room = Room::new();
    let old = |text: &str, encoding: &'static encoding_rs::Encoding| encoding.encode(text).0.into();
    let (was, now) = ("Привет, как дела\n", "Привет, а как дела\n");
    let marked = |text: &str| format!("\u{feff}{text}").into_bytes();
    let cases: [(&str, Vec<u8>, Vec<u8>); 5] = [
        ("utf-8", was.into(), now.into()),
        ("marked", marked(was), marked(now)),
        ("little", utf16(was, false), utf16(now, false)),
        ("big", utf16(was, true), utf16(now, true)),
        (
            "1251",
            old(was, encoding_rs::WINDOWS_1251),
            old(now, encoding_rs::WINDOWS_1251),
        ),
    ];
    for (name, before, after) in cases {
        let path = room.file(name, before);
        let (mut file, text) = open(&path);
        assert_eq!(text, was, "{name}");
        assert_eq!(file.save(now, false), Ok(Saved::Kept), "{name}");
        assert_eq!(fs::read(&path).unwrap(), after, "{name}");
        assert_eq!(file.save(was, false), Ok(Saved::Kept), "{name} again");
    }
    let japanese = "これは日本語のテキストです。文字コードを調べます。\n";
    let bytes: Vec<u8> = old(japanese, encoding_rs::SHIFT_JIS);
    let path = room.file("japanese", &bytes);
    let (mut file, text) = open(&path);
    assert_eq!(text, japanese);
    file.save(&text, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn a_letter_that_the_encoding_lacks_is_named_and_nothing_is_written() {
    let room = Room::new();
    let (bytes, ..) = encoding_rs::WINDOWS_1251.encode("Привет, как дела");
    let path = room.file("a.txt", &bytes);
    let (mut file, text) = open(&path);
    let why = file.save(&format!("{text} 漢"), false).unwrap_err();
    assert_eq!(
        why,
        "“漢” cannot be written in windows-1251, the encoding of this file"
    );
    assert_eq!(fs::read(&path).unwrap(), &bytes[..]);
}

#[test]
fn the_line_ends_stay_as_they_were() {
    let room = Room::new();
    let native = if cfg!(windows) { "\r\n" } else { "\n" };
    let one_line = format!("one{native}two");
    for (before, shown, typed, after) in [
        ("a\r\nb\r\n", "a\nb\n", "a\nx\nb\n", "a\r\nx\r\nb\r\n"),
        ("a\nb\n", "a\nb\n", "a\r\nb", "a\nb"),
        ("a\rb\r", "a\nb\n", "a\nb\nc\n", "a\rb\rc\r"),
        ("one", "one", "one\ntwo", &one_line),
        (
            "a\nb\r\nc\nd",
            "a\nb\nc\nd",
            "a\nb\nx\nc\nd",
            "a\nb\r\nx\nc\nd",
        ),
        ("a\r\nb\nc\nd\n", "a\nb\nc\nd\n", "b\nc\nd\n", "b\nc\nd\n"),
        (
            "a\r\nb\nc\nd\n",
            "a\nb\nc\nd\n",
            "a\nb\nc\nd\n",
            "a\r\nb\nc\nd\n",
        ),
        ("a\r\n\nb\n", "a\n\nb\n", "a\n\nb\n!", "a\r\n\nb\n!"),
        ("a\r\nb", "a\nb", "", ""),
    ] {
        let path = room.file("a.txt", before);
        let (mut file, text) = open(&path);
        assert_eq!(text, shown, "{before:?}");
        file.save(typed, false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), after, "{before:?}");
    }
}

#[test]
fn what_another_program_changed_is_not_written_over_without_asking() {
    let room = Room::new();
    let path = room.file("a.txt", "one\n");
    let (mut file, _) = open(&path);
    for other in ["two\n", "longer\n"] {
        fs::write(&path, other).unwrap();
        assert_eq!(file.save("mine\n", false), Ok(Saved::Changed));
        assert_eq!(fs::read_to_string(&path).unwrap(), other);
    }
    assert_eq!(file.save("mine\n", true), Ok(Saved::Kept));
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine\n");
    assert_eq!(file.save("mine too\n", false), Ok(Saved::Kept));

    fs::remove_file(&path).unwrap();
    assert_eq!(file.save("back\n", false), Ok(Saved::Gone));
    assert!(!path.exists());
    assert_eq!(file.save("back\n", true), Ok(Saved::Kept));
    assert_eq!(fs::read_to_string(&path).unwrap(), "back\n");
    assert_eq!(room.names(), ["a.txt"]);
}

#[test]
fn a_change_that_comes_while_the_file_is_written_counts() {
    let room = Room::new();
    let path = room.file("a.txt", "one\n");
    let disk = Box::new(Raced(path.clone()));
    let (mut file, ..) = TextFile::open_on(disk, &path, MAX).unwrap();
    assert_eq!(file.save("mine\n", false), Ok(Saved::Changed));
    assert_eq!(fs::read_to_string(&path).unwrap(), "raced");
    assert_eq!(room.names(), ["a.txt"]);
}

#[test]
fn a_read_only_file_is_not_changed() {
    let room = Room::new();
    let path = room.file("a.txt", "one\n");
    let (mut file, _) = open(&path);
    lock(&path, true);
    assert_eq!(trouble(&path), "This file is read-only");
    let why = file.save("two\n", true).unwrap_err();
    assert_eq!(why, "This file is read-only");
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
    lock(&path, false);
    assert_eq!(file.save("two\n", false), Ok(Saved::Kept));
}

#[test]
fn a_full_disk_leaves_the_file_as_it_was() {
    let room = Room::new();
    let path = room.file("a.txt", "one\n");
    let full = |writes| {
        let writes = Cell::new(writes);
        TextFile::open_on(Box::new(Full { writes }), &path, MAX)
            .unwrap()
            .0
    };
    let no_room = "There is no room left on the disk";
    let mut file = full(1);
    assert_eq!(file.save("a long text\n", false).unwrap_err(), no_room);
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
    assert_eq!(room.names(), ["a.txt"]);
    assert_eq!(file.save("a long text\n", false), Ok(Saved::Kept));

    fs::write(&path, "one\n").unwrap();
    fs::hard_link(&path, room.at("b.txt")).unwrap();
    let mut file = full(1);
    assert_eq!(file.save("a long text\n", false).unwrap_err(), no_room);
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
    let why = full(2).save("a long text\n", false).unwrap_err();
    assert!(why.starts_with("Writing stopped halfway") && why.ends_with(no_room));

    fs::remove_file(&path).unwrap();
    let path = room.file("c.txt", "one\n");
    let writes = Cell::new(1);
    let (mut file, ..) = TextFile::open_on(Box::new(Full { writes }), &path, MAX).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(file.save("two", true).unwrap_err(), no_room);
    assert!(!path.exists());
}

#[test]
fn a_file_with_two_names_keeps_both() {
    let room = Room::new();
    let path = room.file("a.txt", "a long text\n");
    fs::hard_link(&path, room.at("b.txt")).unwrap();
    let (mut file, _) = open(&path);
    assert_eq!(file.save("two\n", false), Ok(Saved::Kept));
    for name in ["a.txt", "b.txt"] {
        assert_eq!(fs::read_to_string(room.at(name)).unwrap(), "two\n");
    }
    assert_eq!(room.names(), ["a.txt", "b.txt"]);
}

#[test]
fn a_file_that_cannot_be_replaced_is_written_in_its_place() {
    let room = Room::new();
    let path = room.file("a.txt", "one\n");
    let (mut file, ..) = TextFile::open_on(Box::new(Unmovable), &path, MAX).unwrap();
    assert_eq!(file.save("two\n", false), Ok(Saved::Kept));
    assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");
    assert_eq!(room.names(), ["a.txt"]);
}

#[test]
fn only_whole_texts_are_changed_here() {
    let room = Room::new();
    let bytes = "This file has bytes that are no text, so it cannot be changed here";
    let mut odd = utf16("text", false);
    odd.push(0);
    for (name, contents) in [
        ("binary", &[0, 1, 2, 3][..]),
        ("broken", "привет, как дела\u{0}".as_bytes().split_at(5).0),
        ("odd", &odd),
        ("surrogate", &[0xff, 0xfe, 0x00, 0xd8, 0x61, 0x00]),
    ] {
        assert_eq!(trouble(&room.file(name, contents)), bytes, "{name}");
    }
    let long = room.file("long", "12345");
    let long = TextFile::open(&long, 4).err().unwrap();
    assert_eq!(long, "This file is too long to be changed here");
    let folder = "This is not a file that can be changed here";
    assert_eq!(trouble(room.0.path()), folder);
    assert!(!trouble(&room.at("gone")).contains("os error"));
}

#[test]
fn an_empty_file_can_be_filled() {
    let room = Room::new();
    let path = room.file("a.txt", "");
    let (mut file, text) = open(&path);
    assert_eq!(text, "");
    assert_eq!(file.save("one", false), Ok(Saved::Kept));
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
}

#[test]
fn a_leftover_of_another_save_stays() {
    let room = Room::new();
    let path = room.file("a.txt", "one");
    let taken = |number| format!(".{}-{number}.oryn-save", std::process::id());
    room.file(&taken(0), "kept");
    let (mut file, _) = open(&path);
    assert_eq!(file.save("two", false), Ok(Saved::Kept));
    assert_eq!(fs::read_to_string(room.at(&taken(0))).unwrap(), "kept");
    for number in 1..16 {
        room.file(&taken(number), "kept");
    }
    assert!(file.save("three", false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "two");
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};

    use super::*;

    #[test]
    fn a_link_stays_a_link_and_its_file_changes() {
        let room = Room::new();
        let path = room.file("a.txt", "one\n");
        let link = room.at("link");
        symlink("a.txt", &link).unwrap();
        let (mut file, _) = open(&link);
        assert_eq!(file.save("two\n", false), Ok(Saved::Kept));
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("a.txt"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");

        fs::remove_file(&path).unwrap();
        assert_eq!(file.save("three\n", false), Ok(Saved::Gone));
        assert!(file.save("three\n", true).is_err());
        assert!(link.symlink_metadata().unwrap().is_symlink());
    }

    #[test]
    fn links_that_lead_nowhere_say_so() {
        let room = Room::new();
        let path = room.file("a.txt", "one\n");
        let (mut file, _) = open(&path);
        fs::remove_file(&path).unwrap();
        symlink("a.txt", &path).unwrap();
        assert!(file.save("two\n", true).is_err());
    }

    #[test]
    fn the_rights_and_the_tags_stay() {
        let room = Room::new();
        let path = room.file("run.sh", "one\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o751)).unwrap();
        let tagged = xattr::set(&path, "user.oryn.tags", b"red").is_ok();
        let (mut file, _) = open(&path);
        let was = path.metadata().unwrap();
        assert_eq!(file.save("two\n", false), Ok(Saved::Kept));
        let is = path.metadata().unwrap();
        assert_eq!(is.mode(), was.mode());
        assert_eq!((is.uid(), is.gid()), (was.uid(), was.gid()));
        if tagged {
            let tags = xattr::get(&path, "user.oryn.tags").unwrap();
            assert_eq!(tags.as_deref(), Some(&b"red"[..]));
        }
    }

    #[test]
    fn a_file_in_a_locked_folder_is_written_in_its_place() {
        let room = Room::new();
        let path = room.file("a.txt", "one\n");
        let was = path.metadata().unwrap().ino();
        let rights = |mode| fs::set_permissions(room.0.path(), fs::Permissions::from_mode(mode));
        let (mut file, _) = open(&path);
        rights(0o555).unwrap();
        let is_bound = fs::write(room.at("probe"), "").is_err();
        let saved = file.save("two\n", false);
        rights(0o755).unwrap();
        assert_eq!(saved, Ok(Saved::Kept));
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");
        assert_eq!(path.metadata().unwrap().ino() == was, is_bound);
    }
}

#[test]
fn a_replacement_that_stops_halfway_leaves_the_new_text() {
    let room = Room::new();
    let path = room.file("a.txt", "old");
    let (mut file, ..) = TextFile::open_on(Box::new(Halfway), &path, MAX).unwrap();
    assert_eq!(file.save("new", false), Ok(Saved::Kept));
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert_eq!(room.names(), ["a.txt"]);
}
