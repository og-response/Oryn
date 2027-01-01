use std::io;
use std::path::Path;

use oryn_core::plain_error::plain_error;
use oryn_core::stamp::Stamp;
use oryn_core::trash_view::{self, TrashEntry};
use oryn_ui::host::TrashCan;
use oryn_ui::{Finding, Thrown};
use oryn_words::tr;

use crate::utilities::{shown_stamp, why};

pub struct DiskTrash;

impl TrashCan for DiskTrash {
    #[cfg(target_os = "macos")]
    fn note(&self, before: &Path, now: &Path) {
        trash_view::note_landed(now, before);
    }

    #[cfg(not(target_os = "macos"))]
    fn note(&self, _: &Path, _: &Path) {}

    fn is_as_listed(&self, item: &Thrown) -> Result<(), String> {
        let now = shown_stamp(Stamp::of(&item.path).map_err(|error| why(&error))?);
        let then = item.stamp;
        let same = (now.size, now.modified) == (then.size, then.modified);
        match now.id == then.id && (item.folder || same) {
            true => Ok(()),
            false => Err(tr!("it changed since").into()),
        }
    }
}

pub fn list(tell: &mut dyn FnMut(Finding)) -> io::Result<usize> {
    found(trash_view::is_whole(), trash_view::list(), tell)
}

fn found(
    whole: bool,
    entries: Result<Vec<TrashEntry>, String>,
    tell: &mut dyn FnMut(Finding),
) -> io::Result<usize> {
    let entries = match entries {
        Err(error) if whole => return Err(io::Error::other(plain_error(&error))),
        entries => entries.unwrap_or_default(),
    };
    let items = entries.into_iter().filter_map(shown).collect();
    tell(Finding::Trash { items, whole });
    Ok(0)
}

fn shown(entry: TrashEntry) -> Option<Thrown> {
    let stamp = shown_stamp(Stamp::of(&entry.path).ok()?);
    Some(Thrown {
        size: if entry.is_dir { 0 } else { stamp.size },
        inside: entry.size.filter(|_| entry.is_dir).map(|n| n as usize),
        path: entry.path,
        name: entry.name,
        place: entry.original,
        gone: entry.deleted,
        folder: entry.is_dir,
        stamp,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::start::tests::Room;

    fn entry(path: PathBuf, place: Option<PathBuf>) -> TrashEntry {
        TrashEntry {
            ident: None,
            id: "id".into(),
            name: "a.txt".into(),
            is_dir: path.is_dir(),
            path,
            original: place,
            deleted: 7,
            size: Some(2),
        }
    }

    #[test]
    fn what_was_listed_is_known_again_until_it_changes() {
        let room = Room::new("trash");
        let (file, folder) = (room.0.join("a.2.txt"), room.0.join("Work"));
        std::fs::write(&file, "text").expect("a file");
        std::fs::create_dir(&folder).expect("a folder");
        let place = Some(PathBuf::from("/home/a.txt"));
        let item = shown(entry(file.clone(), place.clone())).expect("it is there");
        assert_eq!((item.size, item.inside, item.gone), (4, None, 7));
        assert_eq!((&item.place, &item.name[..]), (&place, "a.txt"));
        let inside = shown(entry(folder.clone(), None)).expect("it is there");
        assert_eq!((inside.size, inside.inside), (0, Some(2)));
        assert_eq!(DiskTrash.is_as_listed(&item), Ok(()));

        std::fs::write(&file, "other text").expect("a change");
        std::fs::write(folder.join("new"), "").expect("a file");

        assert_eq!(DiskTrash.is_as_listed(&inside), Ok(()));
        assert_eq!(
            DiskTrash.is_as_listed(&item).unwrap_err(),
            "it changed since"
        );
        std::fs::remove_file(&file).expect("it goes");
        assert!(DiskTrash.is_as_listed(&item).is_err());
        assert!(shown(entry(file, None)).is_none());
    }

    #[test]
    fn a_trash_that_cannot_be_listed_says_why_unless_a_part_is_hidden() {
        let room = Room::new("trash-list");
        let file = room.0.join("a.txt");
        std::fs::write(&file, "text").expect("a file");
        for (whole, entries, right) in [
            (true, Ok(vec![entry(file, None)]), Some((1, true))),
            (true, Err(String::from("denied")), None),
            (false, Err(String::from("denied")), Some((0, false))),
        ] {
            let mut told = Vec::new();
            let done = found(whole, entries, &mut |finding| told.push(finding));
            let shown = match &told[..] {
                [Finding::Trash { items, whole }] => Some((items.len(), *whole)),
                _ => None,
            };
            assert_eq!((done.is_ok(), shown), (right.is_some(), right));
        }
        DiskTrash.note(Path::new("/before/a"), Path::new("/nowhere/a"));
    }
}
