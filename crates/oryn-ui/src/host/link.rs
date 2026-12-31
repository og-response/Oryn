use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use oryn_words::tr;

use super::{Count, Deed, Desk, Id, Outcome, Step, name_of, says, selected};
use crate::names::split;

impl Desk {
    pub(super) fn link(&self, files: &[PathBuf]) -> Outcome {
        let deed = Deed::Link;
        let Some(folder) = files.first().and_then(|file| file.parent()) else {
            return says(deed.nothing().into());
        };
        let mut progress = self.progress(deed.doing(files.len()), files.len() as u64);
        let (mut count, mut steps, mut made) = (Count::default(), Vec::new(), Vec::new());
        for file in files {
            if !progress.at(0) {
                break;
            }
            match link_to(file) {
                Ok(path) => {
                    count.done += 1;
                    if path.parent() == Some(folder) {
                        made.push(name_of(&path));
                    }
                    steps.extend(Id::of(&path).map(|id| Step::Copied { path, id }));
                }
                Err(error) => count.fail(file, None, &error),
            }
            progress.done += 1;
        }
        let outcome = Outcome {
            words: count.words(deed, files.len()),
            made: selected(folder, made),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }
}

fn link_to(file: &Path) -> io::Result<PathBuf> {
    file.symlink_metadata()?;
    for number in 1.. {
        let path = beside(file, number);
        match make(file, &path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            done => return done.map(|()| path).map_err(explained),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

pub(super) fn beside(file: &Path, number: usize) -> PathBuf {
    let name = name_of(file);
    let (stem, ending) = split(&name, file.is_dir());
    let link = tr!("{name} link", name = stem);
    file.with_file_name(match number {
        1 => format!("{link}{ending}"),
        _ => format!("{link} {number}{ending}"),
    })
}

#[cfg(unix)]
fn make(file: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(file, link)
}

#[cfg(windows)]
fn make(file: &Path, link: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    match file.is_dir() {
        true => symlink_dir(file, link),
        false => symlink_file(file, link),
    }
}

fn explained(error: io::Error) -> io::Error {
    const NOT_ALLOWED: i32 = 1314;
    match error.raw_os_error() {
        Some(NOT_ALLOWED) if cfg!(windows) => io::Error::other(tr!(
            "Windows makes links only in Developer Mode or for an administrator"
        )),
        _ => error,
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
