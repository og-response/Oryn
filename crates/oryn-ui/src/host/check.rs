use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use organza_files::Moved;
use oryn_words::tr;

use crate::host::{CheckCopies, Step};

pub struct Checked {
    files: Vec<(PathBuf, Seen)>,
    folders: Vec<PathBuf>,
}

#[derive(PartialEq)]
struct Seen {
    size: u64,
    modified: Option<SystemTime>,
}

impl Seen {
    fn of(path: &Path) -> io::Result<Seen> {
        let facts = fs::symlink_metadata(path)?;
        Ok(Seen {
            size: facts.len(),
            modified: facts.modified().ok(),
        })
    }
}

pub fn check(
    checks: &dyn CheckCopies,
    from: &Path,
    copy: &Path,
    step: &mut Step,
) -> io::Result<Checked> {
    let mut checked = Checked {
        files: Vec::new(),
        folders: Vec::new(),
    };
    let (mut open, mut done) = (vec![(from.to_path_buf(), copy.to_path_buf())], 0);
    while let Some((from, copy)) = open.pop() {
        if !step(done) {
            return Err(ErrorKind::Interrupted.into());
        }
        let kind = fs::symlink_metadata(&from)?.file_type();
        let there = fs::symlink_metadata(&copy).map(|facts| facts.file_type());
        if !there.is_ok_and(|there| there == kind) {
            return Err(differs(&from));
        }
        if kind.is_dir() {
            for file in fs::read_dir(&from)? {
                let name = file?.file_name();
                open.push((from.join(&name), copy.join(name)));
            }
            settle(&copy);
            checked.folders.push(from);
            continue;
        }
        let seen = Seen::of(&from)?;
        let same = if kind.is_symlink() {
            fs::read_link(&from)? == fs::read_link(&copy)?
        } else {
            checks.is_same(&from, &copy, &mut |read| step(done + read))?
        };
        if !same {
            return Err(differs(&from));
        }
        done += seen.size;
        checked.files.push((from, seen));
    }
    copy.parent().iter().for_each(|folder| settle(folder));
    Ok(checked)
}

fn differs(file: &Path) -> io::Error {
    io::Error::other(tr!(
        "the copy of {name} is not the same as the original, so it was removed",
        name = super::name_of(file),
    ))
}

fn settle(folder: &Path) {
    if cfg!(unix) {
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
}

impl Checked {
    pub fn remove(self) -> Moved {
        let files = self.files.iter().try_for_each(|(path, seen)| {
            if Seen::of(path)? != *seen {
                return Err(io::Error::other(tr!("it has changed in the meantime")));
            }
            fs::remove_file(path)
        });
        let mut folders = self.folders.iter().rev();
        match files.and_then(|()| folders.try_for_each(fs::remove_dir)) {
            Ok(()) => Moved::Whole,
            Err(error) => Moved::Left(error),
        }
    }
}
