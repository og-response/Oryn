use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::Path;

use super::*;
use crate::services::archive_format::Codec;
use crate::services::fs_archive::test_archives::{seven_z, tar_as, Item};
use crate::services::fs_archive::{extract_picked, Cancelled, NotExtracted};
use crate::services::zip_lock::{Cipher, Locked, ZipLock};

const ITEMS: [Item<'_>; 7] = [
    Item::Dir("docs"),
    Item::File("docs/a.txt", b"alpha"),
    Item::File("docs/deep/b.txt", b"bee"),
    Item::File("docs.txt", b"no folder"),
    Item::File("./top.txt", b"top"),
    Item::File("__MACOSX/._top.txt", b"finder"),
    Item::File("../out.txt", b"out"),
];

fn zip_as(path: &Path, items: &[Item<'_>]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let date = zip::DateTime::from_date_and_time(2021, 7, 1, 10, 10, 0).unwrap();
    let options = zip::write::SimpleFileOptions::default().last_modified_time(date);
    for item in items {
        match item {
            Item::Dir(name) => zip.add_directory(*name, options).unwrap(),
            Item::File(name, body) => {
                zip.start_file(*name, options).unwrap();
                zip.write_all(body).unwrap();
            }
            Item::Link(name, target) => zip.add_symlink(*name, *target, options).unwrap(),
            Item::Anti(_) => {}
        }
    }
    zip.finish().unwrap();
}

fn each_kind(items: &[Item<'_>], check: impl Fn(&Path, &Path)) {
    let room = tempfile::tempdir().unwrap();
    let codecs = [
        ("a.tar", Codec::Plain),
        ("a.tar.gz", Codec::Gzip),
        ("a.tar.bz2", Codec::Bzip2),
        ("a.tar.xz", Codec::Xz),
        ("a.tar.zst", Codec::Zstd),
    ];
    for (name, codec) in codecs {
        tar_as(&room.path().join(name), codec, items);
    }
    zip_as(&room.path().join("a.zip"), items);
    seven_z(&room.path().join("a.7z"), items);
    for name in codecs
        .map(|(name, _)| name)
        .iter()
        .chain(&["a.zip", "a.7z"])
    {
        let out = room.path().join(format!("{name} out"));
        fs::create_dir(&out).unwrap();
        check(&room.path().join(name), &out);
    }
}

fn read(archive: &Path) -> Index {
    Index::read(archive, &|_| true).unwrap()
}

fn picks(folder: &str, names: &[&str]) -> Picks {
    Picks::new(folder, names.iter().map(|name| name.to_string()))
}

fn listed(index: &Index, folder: &str) -> Option<Vec<(String, bool, u64)>> {
    let members = index.folder(folder)?.into_iter();
    let mut members: Vec<_> = members.map(|m| (m.name, m.folder, m.size)).collect();
    members.sort();
    Some(members)
}

#[test]
fn every_kind_of_archive_lists_like_a_folder() {
    each_kind(&ITEMS, |archive, _| {
        let index = read(archive);
        let named = |name: &str, folder, size| (name.to_string(), folder, size);
        let top = [
            named("docs", true, 0),
            named("docs.txt", false, 9),
            named("top.txt", false, 3),
        ];
        assert_eq!(listed(&index, "").unwrap(), top, "{}", archive.display());
        let docs = [named("a.txt", false, 5), named("deep", true, 0)];
        assert_eq!(listed(&index, "docs").unwrap(), docs);
        assert_eq!(listed(&index, "/docs/deep/").unwrap().len(), 1);
        for none in ["gone", "docs/a.txt", "doc", ".."] {
            assert_eq!(listed(&index, none), None, "{none}");
        }
        let docs = index.folder("docs").unwrap();
        let dated = docs.iter().find(|member| member.name == "a.txt");
        let date = dated.unwrap().modified;
        assert!(date.is_some());
        let deep = docs.iter().find(|member| member.name == "deep");
        assert_eq!(deep.unwrap().modified, date, "that of what is in it");
    });
}

#[test]
fn an_empty_folder_opens_and_a_later_file_takes_the_place_of_the_first() {
    let items = [
        Item::Dir("empty"),
        Item::File("a.txt", b"old"),
        Item::File("a.txt", b"newer"),
    ];
    let room = tempfile::tempdir().unwrap();
    let tar = room.path().join("a.tar");
    tar_as(&tar, Codec::Plain, &items);
    let index = read(&tar);
    assert_eq!(listed(&index, "empty"), Some(Vec::new()));
    let top = listed(&index, "").unwrap();
    assert_eq!(top[0], ("a.txt".into(), false, 5));
    assert_eq!(top.len(), 2);
}

#[test]
fn only_what_is_picked_comes_out() {
    each_kind(&ITEMS, |archive, out| {
        extract_picked(archive, picks("docs", &["deep"]), out, &|_| true).unwrap();
        assert_eq!(fs::read(out.join("deep/b.txt")).unwrap(), b"bee");
        assert_eq!(fs::read_dir(out).unwrap().count(), 1);
        let both = picks("", &["top.txt", "docs"]);
        extract_picked(archive, both, out, &|_| true).unwrap();
        assert_eq!(fs::read(out.join("docs/a.txt")).unwrap(), b"alpha");
        assert_eq!(fs::read(out.join("top.txt")).unwrap(), b"top");
        assert!(!out.join("docs.txt").exists());
    });
}

#[test]
fn a_picked_folder_cannot_lead_out() {
    let items = [
        Item::File("docs/a.txt", b"a"),
        Item::File("docs/../../evil.txt", b"evil"),
        Item::Link("docs/link", "../../secret"),
    ];
    let room = tempfile::tempdir().unwrap();
    let (tar, out) = (room.path().join("a.tar"), room.path().join("in/out"));
    tar_as(&tar, Codec::Plain, &items);
    let done = extract_picked(&tar, picks("", &["docs"]), &out, &|_| true);
    let missing = done.unwrap_err().downcast::<NotExtracted>().unwrap().0;
    assert_eq!(missing.len(), 2);
    assert!(out.join("docs/a.txt").exists());
    assert!(!room.path().join("in/evil.txt").exists());
    assert!(!room.path().join("evil.txt").exists());
}

#[test]
fn a_hard_link_comes_along_with_its_file_or_is_named() {
    let room = tempfile::tempdir().unwrap();
    let tar = room.path().join("a.tar");
    let mut builder = tar::Builder::new(File::create(&tar).unwrap());
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o644);
    header.set_size(4);
    builder
        .append_data(&mut header, "docs/a.txt", &b"same"[..])
        .unwrap();
    header.set_entry_type(tar::EntryType::Link);
    header.set_size(0);
    builder
        .append_link(&mut header, "docs/b.txt", "docs/a.txt")
        .unwrap();
    builder.into_inner().unwrap();

    let out = room.path().join("both");
    extract_picked(&tar, picks("docs", &["a.txt", "b.txt"]), &out, &|_| true).unwrap();
    assert_eq!(fs::read(out.join("b.txt")).unwrap(), b"same");
    let out = room.path().join("one");
    let done = extract_picked(&tar, picks("docs", &["b.txt"]), &out, &|_| true);
    let missing = done.unwrap_err().downcast::<NotExtracted>().unwrap().0;
    assert_eq!(missing[0].name, "docs/b.txt");
    assert!(missing[0].why.contains("not taken along"));
}

#[test]
fn a_locked_file_is_listed_and_does_not_stop_the_open_ones() {
    let room = tempfile::tempdir().unwrap();
    let secret = room.path().join("secret.txt");
    fs::write(&secret, "secret").unwrap();
    let zip = room.path().join("a.zip");
    let lock = ZipLock {
        cipher: Cipher::Aes256,
        password: "secret".to_string().into(),
    };
    crate::services::fs_archive::compress_zip_locked(&[secret], &zip, Some(&lock)).unwrap();
    let mut writer =
        zip::ZipWriter::new_append(File::options().read(true).write(true).open(&zip).unwrap())
            .unwrap();
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("open.txt", options).unwrap();
    writer.write_all(b"open").unwrap();
    writer.finish().unwrap();

    let index = read(&zip);
    assert_eq!(listed(&index, "").unwrap().len(), 2);
    let out = room.path().join("out");
    extract_picked(&zip, picks("", &["open.txt"]), &out, &|_| true).unwrap();
    assert_eq!(fs::read(out.join("open.txt")).unwrap(), b"open");
    let locked = extract_picked(&zip, picks("", &["secret.txt"]), &out, &|_| true);
    assert!(locked.unwrap_err().is::<Locked>());
}

#[test]
fn it_says_how_much_there_is_to_read_and_to_write() {
    each_kind(&ITEMS, |archive, _| {
        let index = read(archive);
        let some = picks("docs", &["a.txt", "deep"]);
        assert_eq!(index.size_of(&some), 8);
        let whole = fs::metadata(archive).unwrap().len();
        if archive.ends_with("a.zip") {
            assert!(index.read_for(&some) > 0 && index.read_for(&some) < whole);
        } else {
            assert_eq!(index.read_for(&some), whole);
        }
    });
}

#[test]
fn a_damaged_or_missing_archive_says_why_and_a_stop_ends_the_reading() {
    let room = tempfile::tempdir().unwrap();
    for name in [
        "a.zip",
        "a.7z",
        "a.tar.gz",
        "a.tar.xz",
        "a.tar.zst",
        "a.txt",
    ] {
        let path = room.path().join(name);
        assert!(Index::read(&path, &|_| true).is_err(), "{name}");
        fs::write(&path, "not an archive at all").unwrap();
        assert!(Index::read(&path, &|_| true).is_err(), "{name}");
    }
    let why = Index::read(&room.path().join("a.zip"), &|_| true).err();
    assert!(why.unwrap().to_string().starts_with("it is damaged"));
    let tar = room.path().join("a.tar");
    tar_as(&tar, Codec::Plain, &ITEMS);
    let steps = Cell::new(0);
    let stopped = Index::read(&tar, &|_| {
        steps.set(steps.get() + 1);
        steps.get() < 4
    });
    assert!(stopped.err().unwrap().is::<Cancelled>());
}

#[test]
fn a_time_before_1970_is_negative() {
    let before = UNIX_EPOCH - std::time::Duration::from_secs(5);
    assert_eq!((seconds(before), seconds(UNIX_EPOCH)), (-5, 0));
}

#[test]
fn a_zip_file_shows_its_exact_time() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("exact.zip");
    let mut options = zip::write::FileOptions::<zip::write::ExtendedFileOptions>::default();
    options
        .add_extra_data(0x5455, [1, 0x79, 0x56, 0x34, 0x12], false)
        .unwrap();
    let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
    zip.add_directory("../out", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.start_file("a.txt", options).unwrap();
    zip.finish().unwrap();

    let members = read(&archive).folder("").unwrap();

    assert_eq!(members.len(), 1);
    assert_eq!(members[0].modified, Some(0x1234_5679));
}
