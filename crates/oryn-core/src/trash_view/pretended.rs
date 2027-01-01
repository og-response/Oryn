//! Stands in for the `trash` crate in the tests, so that they put nothing in the
//! Trash of whoever runs them. Each test has one of its own, which goes with it.

use std::borrow::Borrow;
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use trash::{Error, TrashItem, TrashItemMetadata, TrashItemSize};

struct Trashed {
    item: TrashItem,
    at: PathBuf,
    _room: TempDir,
}

thread_local! {
    static TRASH: RefCell<Vec<Trashed>> = const { RefCell::new(Vec::new()) };
}

fn failed(error: io::Error) -> Error {
    Error::Unknown {
        description: error.to_string(),
    }
}

/// Lays the files out as the system does: on Linux in `files`, with a note in
/// `info` that is the id, and on Windows the file itself is the id. What reads
/// that is under test, so nothing of it is used here.
pub fn delete(path: impl AsRef<Path>) -> Result<(), Error> {
    let path = path.as_ref();
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(Error::TargetedRoot);
    };
    let room = tempfile::tempdir().map_err(failed)?;
    let files = room.path().join("files");
    fs::create_dir(&files).map_err(failed)?;
    let at = files.join(name);
    fs::rename(path, &at).map_err(failed)?;
    let id = if cfg!(windows) {
        at.clone()
    } else {
        let mut note = name.to_os_string();
        note.push(".trashinfo");
        room.path().join("info").join(note)
    };
    let item = TrashItem {
        id: id.into(),
        name: name.into(),
        original_parent: parent.into(),
        time_deleted: chrono::Utc::now().timestamp(),
    };
    TRASH.with_borrow_mut(|trash| {
        trash.push(Trashed {
            item,
            at,
            _room: room,
        })
    });
    Ok(())
}

pub fn list() -> Result<Vec<TrashItem>, Error> {
    Ok(TRASH.with_borrow(|trash| trash.iter().map(|one| one.item.clone()).collect()))
}

fn place(item: &TrashItem) -> Result<PathBuf, Error> {
    let at = TRASH.with_borrow(|trash| {
        let one = trash.iter().find(|one| one.item.id == item.id);
        one.map(|one| one.at.clone())
    });
    at.ok_or_else(|| failed(io::ErrorKind::NotFound.into()))
}

pub fn metadata(item: &TrashItem) -> Result<TrashItemMetadata, Error> {
    let at = place(item)?;
    let size = match fs::read_dir(&at) {
        Ok(inside) => TrashItemSize::Entries(inside.count()),
        Err(_) => TrashItemSize::Bytes(at.symlink_metadata().map_err(failed)?.len()),
    };
    Ok(TrashItemMetadata { size })
}

pub fn restore_all(items: impl IntoIterator<Item = TrashItem>) -> Result<(), Error> {
    for item in items {
        let to = item.original_path();
        if to.symlink_metadata().is_ok() {
            return Err(failed(io::ErrorKind::AlreadyExists.into()));
        }
        fs::rename(place(&item)?, to).map_err(failed)?;
        purge_all([item])?;
    }
    Ok(())
}

pub fn purge_all(items: impl IntoIterator<Item = impl Borrow<TrashItem>>) -> Result<(), Error> {
    for item in items {
        TRASH.with_borrow_mut(|trash| trash.retain(|one| one.item.id != item.borrow().id));
    }
    Ok(())
}
