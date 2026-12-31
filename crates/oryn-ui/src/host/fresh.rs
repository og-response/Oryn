use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use oryn_words::tr;

use super::{Choice, Count, Deed, Desk, Id, Outcome, Step, name_of, says, selected, why};

impl Desk {
    pub(super) fn new_folder(&self, folder: &Path, name: &str) -> Outcome {
        let path = folder.join(name);
        let done = fs::create_dir(&path).map(|()| Step::Folder(path));
        let words = tr!("Made the folder {name}", name = name);
        self.keep_new(folder, name, done, words)
    }

    pub(super) fn new_file(&self, folder: &Path, name: &str) -> Outcome {
        let path = folder.join(name);
        let done = File::create_new(&path)
            .and_then(|_| Id::of(&path))
            .map(|id| Step::Copied { path, id });
        let words = tr!("Made the file {name}", name = name);
        self.keep_new(folder, name, done, words)
    }

    pub(super) fn new_text(&self, folder: &Path, text: &str) -> Outcome {
        let mut number = 1;
        let (path, done) = loop {
            let path = pasted(folder, number);
            match written(&path, text) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists || path.is_dir() => {
                    number += 1;
                }
                done => break (path, done),
            }
        };
        let name = name_of(&path);
        let words = tr!("Made the file {name}", name = name);
        let done = done.map(|id| Step::Copied { path, id });
        self.keep_new(folder, &name, done, words)
    }

    fn keep_new(
        &self,
        folder: &Path,
        name: &str,
        done: io::Result<Step>,
        words: String,
    ) -> Outcome {
        match done {
            Ok(step) => {
                let outcome = Outcome {
                    words,
                    made: selected(folder, vec![name.into()]),
                    ..Outcome::default()
                };
                self.keep(vec![step], false, outcome)
            }
            Err(error) => cannot_make(name, &error),
        }
    }

    pub(super) fn gather(&self, files: &[PathBuf], name: &str) -> Outcome {
        let deed = Deed::Move { to: name };
        let Some(folder) = files.first().and_then(|file| file.parent()) else {
            return says(deed.nothing().into());
        };
        let new = folder.join(name);
        if let Err(error) = fs::create_dir(&new) {
            return cannot_make(name, &error);
        }
        let mut progress = self.progress(deed.doing(files.len()), files.len() as u64);
        let (mut count, mut steps) = (Count::default(), vec![Step::Folder(new.clone())]);
        for file in files {
            if !progress.at(0) {
                break;
            }
            match self.put_one(file, &new, true, Choice::KeepBoth, &mut progress) {
                Ok(put) => {
                    count.done += 1;
                    steps.extend(put.steps);
                    if let Some(why) = put.left {
                        count.left(file, &why);
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => break,
                Err(error) => count.fail(file, Some(&new), &error),
            }
            progress.done += 1;
        }
        let made = count.done > 0 || fs::remove_dir(&new).is_err();
        if !made {
            steps.clear();
        }
        let outcome = Outcome {
            words: count.words(deed, files.len()),
            made: made
                .then(|| selected(folder, vec![name_of(&new)]))
                .flatten(),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }
}

pub(super) fn pasted(folder: &Path, number: usize) -> PathBuf {
    let stem = tr!("Pasted text");
    folder.join(match number {
        1 => format!("{stem}.txt"),
        _ => format!("{stem} {number}.txt"),
    })
}

fn written(path: &Path, text: &str) -> io::Result<Id> {
    let mut file = File::create_new(path)?;
    let done = file.write_all(text.as_bytes());
    drop(file);
    done.and_then(|()| Id::of(path)).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

fn cannot_make(name: &str, error: &io::Error) -> Outcome {
    says(tr!(
        "Cannot make {name}: {why}",
        name = name,
        why = why(error)
    ))
}

#[cfg(test)]
#[path = "fresh_tests.rs"]
mod tests;
