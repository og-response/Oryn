//! What was done, and how it is taken back.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use organza_files::{Moved, relocate, rename};
use oryn_ui::{Outcome, Selected};

use super::{Count, Desk, Id, facts, name_of, says, selected};

/// How much can be taken back: so many things, with so many files in all.
pub const PAST: usize = 50;
pub const PAST_FILES: usize = 200_000;

/// A change to the disk, as it is to be taken back.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// This is a copy. Another file may have its name by now.
    Copied {
        path: PathBuf,
        id: Id,
    },
    /// This folder is new. There was nothing in it.
    Folder(PathBuf),
    Moved {
        before: PathBuf,
        now: PathBuf,
    },
}

/// One thing that was done.
pub struct Past {
    pub number: u64,
    pub steps: Vec<Step>,
    /// All of it goes back, or nothing does.
    pub whole: bool,
    /// It could not be taken back once already.
    pub tried: bool,
}

impl Desk {
    /// Keeps what was done, to take it back. Returns its number if there is anything.
    pub(super) fn keep(&mut self, steps: Vec<Step>, whole: bool) -> Option<u64> {
        if steps.is_empty() {
            return None;
        }
        self.count += 1;
        self.keep_past(Past {
            number: self.count,
            steps,
            whole,
            tried: false,
        })
    }

    fn keep_past(&mut self, past: Past) -> Option<u64> {
        let number = past.number;
        self.past.push(past);
        let mut files: usize = self.past.iter().map(|past| past.steps.len()).sum();
        while self.past.len() > 1 && (self.past.len() > PAST || files > PAST_FILES) {
            files -= self.past.remove(0).steps.len();
        }
        Some(number)
    }

    /// Takes the last thing back, or none if it is not the one with this number.
    pub(super) fn undo(&mut self, number: Option<u64>) -> Outcome {
        let last = self.past.last().map(|past| past.number);
        if number.is_some() && last != number {
            return says("Something else was done after that. ⌘Z takes it back first".into());
        }
        match self.past.pop() {
            None => says("There is nothing to undo".into()),
            Some(past) if past.whole => self.undo_names(past),
            Some(past) => self.undo_steps(past),
        }
    }

    /// Gives files their old names. It is not stopped halfway: a file may have
    /// a name that nobody sees then.
    fn undo_names(&mut self, mut past: Past) -> Outcome {
        let all = past.steps.len();
        let mut progress = self.progress("Undoing".into(), all as u64);
        let (mut undone, mut failed) = (Vec::new(), None);
        for (i, step) in past.steps.iter().enumerate().rev() {
            progress.at(0);
            if let Step::Moved { before, now } = step {
                match rename(now, before) {
                    Ok(()) => undone.push(i),
                    Err(error) => {
                        failed = Some((now.clone(), before.clone(), error));
                        break;
                    }
                }
            }
            progress.done += 1;
        }
        let Some((now, before, error)) = failed else {
            return Outcome {
                words: "Undone".into(),
                undo: None,
                made: back(&past.steps),
            };
        };
        let mut count = Count::default();
        count.fail(&now, before.parent(), &error);
        // What cannot get its new name again has gone back for good.
        undone.reverse();
        undone.retain(|&i| match &past.steps[i] {
            Step::Moved { before, now } => rename(before, now).is_err(),
            _ => false,
        });
        count.done = undone.len();
        for i in undone.into_iter().rev() {
            past.steps.remove(i);
        }
        Outcome {
            words: count.words("Undone", "", all),
            undo: self.keep_again(past),
            made: None,
        }
    }

    /// Takes back each step that can be, the last one first.
    fn undo_steps(&mut self, mut past: Past) -> Outcome {
        let steps = std::mem::take(&mut past.steps);
        let all = steps.len();
        let mut progress = self.progress("Undoing".into(), 0);
        let goes_far = |step: &Step| match step {
            Step::Moved { before, now } => {
                !super::is_same_disk(now, before.parent().unwrap_or(before))
            }
            _ => false,
        };
        let mut to = Vec::new();
        let mut sizes = Vec::new();
        for step in &steps {
            let mut size = 0;
            if let Step::Moved { before, now } = step
                && goes_far(step)
            {
                size = progress.size(now);
                to.extend(before.parent());
            }
            sizes.push(size);
        }
        progress.whole = sizes.iter().sum();
        let _mark = self.mark(&to);
        let (mut count, mut copies) = (Count::default(), 0);
        let (mut went, mut left) = (Vec::new(), Vec::new());
        for (step, size) in steps.into_iter().zip(sizes).rev() {
            if !progress.at(0) {
                left.push(step);
                continue;
            }
            let done = match &step {
                Step::Copied { path, id } => self.throw_copy(path, id).inspect(|_| copies += 1),
                Step::Folder(path) => self.remove_new_folder(path),
                Step::Moved { before, now } => {
                    relocate(now, before, &mut |bytes| progress.at(bytes)).map(|moved| {
                        if let Moved::Left(error) = moved {
                            count.left(now, &super::why(&error));
                        }
                    })
                }
            };
            match done {
                Ok(()) => {
                    count.done += 1;
                    went.push(step);
                }
                Err(error) => {
                    let (path, folder) = match &step {
                        Step::Moved { before, now } => (now, before.parent()),
                        Step::Copied { path, .. } | Step::Folder(path) => (path, None),
                    };
                    if error.kind() != ErrorKind::Interrupted {
                        count.fail(path, folder, &error);
                    }
                    left.push(step);
                }
            }
            progress.done += size;
        }
        left.reverse();
        past.steps = left;
        let words = match copies {
            _ if count.done < all || count.trouble > 0 => count.words("Undone", "", all),
            0 => "Undone".into(),
            1 => "Undone. The copy is in the Trash".into(),
            _ => "Undone. The copies are in the Trash".into(),
        };
        past.tried = past.tried && count.done == 0;
        Outcome {
            words,
            undo: self.keep_again(past),
            made: back(&went),
        }
    }

    /// Keeps what could not be taken back, for one more try: what is in the way
    /// may go. After that, what was done before it has its turn.
    fn keep_again(&mut self, mut past: Past) -> Option<u64> {
        if past.steps.is_empty() || past.tried {
            return None;
        }
        past.tried = true;
        self.keep_past(past)
    }

    fn throw_copy(&self, path: &Path, id: &Id) -> io::Result<()> {
        if !Id::of(path)?.is_same(id) {
            return Err(io::Error::other("it is another file by now"));
        }
        (self.trash)(path).map(drop)
    }

    fn remove_new_folder(&self, path: &Path) -> io::Result<()> {
        match fs::remove_dir(path) {
            Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => {
                // The Finder may have written how it looks.
                for file in fs::read_dir(path)? {
                    if file?.file_name() != ".DS_Store" {
                        return Err(io::Error::other("there are files in it by now"));
                    }
                }
                (self.trash)(path).map(drop)
            }
            done => done,
        }
    }
}

/// The files that are in their old places again, to select those of one folder.
fn back(went: &[Step]) -> Option<Selected> {
    let before = went.iter().filter_map(|step| match step {
        Step::Moved { before, .. } => Some(before),
        _ => None,
    });
    let before: Vec<_> = before.collect();
    let folder = before.last()?.parent()?;
    // A name on the way to another one is there no more.
    let here = before.iter().filter(|path| path.parent() == Some(folder));
    let names = here.filter(|path| facts(path).is_ok()).map(|p| name_of(p));
    selected(folder, names.collect())
}
