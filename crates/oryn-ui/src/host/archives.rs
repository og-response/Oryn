use std::collections::BTreeSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Archives, Count, Desk, Id, Progress, Step, facts, name_of, says, selected};
use crate::{Outcome, Packing, Troubles, archive_stem, items};

const NO_ARCHIVES: &str = "This window does not work with archives";
const FIRST_NUMBER: u32 = 1 << 31;

struct Aside(PathBuf);

impl Aside {
    fn new(folder: &Path) -> Aside {
        static NEXT: AtomicU32 = AtomicU32::new(FIRST_NUMBER);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(".copy-{}-{number}.part", std::process::id());
        Aside(folder.join(name))
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = match fs::symlink_metadata(&self.0) {
            Ok(facts) if facts.is_dir() => fs::remove_dir_all(&self.0),
            Ok(_) => fs::remove_file(&self.0),
            Err(gone) => Err(gone),
        };
    }
}

impl Desk {
    pub(super) fn extract(&self, files: &[PathBuf]) -> Outcome {
        let Some(archives) = self.archives.clone() else {
            return says(NO_ARCHIVES.into());
        };
        let words = match files {
            [file] => format!("Extracting {}", name_of(file)),
            _ => format!("Extracting {}", items(files.len())),
        };
        let mut progress = self.progress(words, 0);
        let size = |file: &PathBuf| facts(file).map_or(0, |facts| facts.size);
        let sizes: Vec<u64> = files.iter().map(size).collect();
        progress.whole = sizes.iter().sum();
        let folders: BTreeSet<&Path> = files.iter().filter_map(|file| file.parent()).collect();
        let _mark = self.mark(&folders.iter().copied().collect::<Vec<_>>());
        let (mut count, mut steps, mut made) = (Count::default(), Vec::new(), Vec::new());
        for (file, size) in files.iter().zip(sizes) {
            if !progress.at(0) {
                break;
            }
            match extract_one(&*archives, file, &mut progress) {
                Ok((path, id, troubles)) => {
                    count.done += 1;
                    count.troubles.count += troubles.count;
                    count.troubles.list.extend(troubles.list);
                    made.push(path.clone());
                    steps.push(Step::Copied { path, id });
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => break,
                Err(error) => count.fail(file, file.parent(), &error),
            }
            progress.done += size;
        }
        count.troubles.list.truncate(super::LISTED);
        let to = match &made[..] {
            [folder] if files.len() == 1 => format!(" to {}", name_of(folder)),
            _ => String::new(),
        };
        let folder = made.last().and_then(|path| path.parent());
        let here = made.iter().filter(|path| path.parent() == folder);
        let outcome = Outcome {
            words: count.words("Extracted", &to, files.len()),
            made: folder.and_then(|folder| selected(folder, here.map(|p| name_of(p)).collect())),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    pub(super) fn compress(&self, files: &[PathBuf], name: &str, packing: Packing) -> Outcome {
        let Some(archives) = self.archives.clone() else {
            return says(NO_ARCHIVES.into());
        };
        let Some(folder) = files.first().and_then(|file| file.parent()) else {
            return says("Nothing compressed".into());
        };
        let all = items(files.len());
        let mut progress = self.progress(format!("Compressing {all} to {name}"), 0);
        progress.whole = files.iter().map(|file| progress.size(file)).sum();
        let _mark = self.mark(&[folder]);
        let aside = Aside::new(folder);
        let mut read = 0;
        let done = archives.compress(files, &aside.0, packing, &mut |bytes| {
            read += bytes;
            progress.at(read)
        });
        if !progress.goes_on() {
            return says("Nothing compressed".into());
        }
        let stem = archive_stem(name).unwrap_or(name);
        let named = done.map_err(io::Error::other).and_then(|()| {
            let path = to_free(&aside.0, folder, stem, &name[stem.len()..])?;
            Ok((Id::of(&path)?, path))
        });
        match named {
            Ok((id, path)) => {
                let name = name_of(&path);
                let outcome = Outcome {
                    words: format!("Compressed {all} to {name}"),
                    made: selected(folder, vec![name]),
                    ..Outcome::default()
                };
                self.keep(vec![Step::Copied { path, id }], false, outcome)
            }
            Err(error) => says(format!("Nothing compressed. {}", super::why(&error))),
        }
    }
}

pub fn folder_of(archive: &Path) -> Option<PathBuf> {
    let name = name_of(archive);
    let stem = match archive_stem(&name)?.trim_end_matches(['.', ' ']) {
        "" => "Archive",
        stem => stem,
    };
    Some(archive.parent()?.join(stem))
}

fn extract_one(
    archives: &dyn Archives,
    file: &Path,
    progress: &mut Progress,
) -> io::Result<(PathBuf, Id, Troubles)> {
    let whole = folder_of(file).ok_or_else(|| io::Error::other("it is no archive"))?;
    let (folder, stem) = (
        whole.parent().ok_or(ErrorKind::InvalidInput)?,
        &name_of(&whole),
    );
    let aside = Aside::new(folder);
    fs::create_dir(&aside.0)?;
    let mut read = 0;
    let done = archives.extract(file, &aside.0, &mut |bytes| {
        read += bytes;
        progress.at(read)
    });
    if !progress.goes_on() {
        return Err(ErrorKind::Interrupted.into());
    }
    let troubles = done.map_err(io::Error::other)?;
    let top = names_in(&aside.0)?;
    if let (true, Some(first)) = (top.is_empty(), troubles.list.first()) {
        let why = format!("{} was not extracted, as {}", first.path, first.why);
        return Err(io::Error::other(why));
    }
    let from = match &top[..] {
        [only] if *only == *stem && facts(&aside.0.join(only))?.folder => aside.0.join(only),
        _ => aside.0.clone(),
    };
    let path = to_free(&from, folder, stem, "")?;
    Ok((path.clone(), Id::of(&path)?, troubles))
}

fn names_in(folder: &Path) -> io::Result<Vec<String>> {
    let some = fs::read_dir(folder)?.take(2);
    some.map(|file| Ok(file?.file_name().to_string_lossy().into()))
        .collect()
}

fn to_free(from: &Path, folder: &Path, stem: &str, ending: &str) -> io::Result<PathBuf> {
    for n in 1.. {
        let number = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let path = folder.join(format!("{stem}{number}{ending}"));
        if facts(&path).is_ok() {
            continue;
        }
        match organza_files::rename(from, &path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            done => return done.map(|()| path),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
#[path = "archives_tests.rs"]
mod tests;
