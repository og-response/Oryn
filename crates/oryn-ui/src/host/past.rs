use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::system::trash;
use crate::{Outcome, Rewrite, Selected, Went};
use organza_files::{Moved, relocate, rename};
use oryn_words::tr;

use super::{Count, Deed, Desk, Id, Tagged, facts, locked, name_of, says, selected};

pub const PAST: usize = 50;
pub const PAST_FILES: usize = 200_000;
const OF_THE_SYSTEM: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Copied {
        path: PathBuf,
        id: Id,
    },
    Folder(PathBuf),
    Moved {
        before: PathBuf,
        now: PathBuf,
    },
    Thrown {
        before: PathBuf,
        now: PathBuf,
    },
    Rewritten(Rewrite),
    Dated {
        path: PathBuf,
        before: SystemTime,
        after: SystemTime,
    },
}

impl Step {
    pub fn went(&self) -> Option<(&Path, &Path)> {
        match self {
            Step::Moved { before, now } | Step::Thrown { before, now } => Some((before, now)),
            Step::Copied { .. } | Step::Folder(_) | Step::Rewritten(_) | Step::Dated { .. } => None,
        }
    }

    fn way(&self, back: bool) -> Option<Went> {
        let (before, now) = self.went()?;
        let (from, to) = if back { (now, before) } else { (before, now) };
        Some(Went {
            from: from.into(),
            to: to.into(),
            thrown: !back && matches!(self, Step::Thrown { .. }),
        })
    }

    fn moved(&self) -> Option<(PathBuf, PathBuf)> {
        match self {
            Step::Moved { before, now } => Some((before.clone(), now.clone())),
            _ => None,
        }
    }
}

fn ways_back(steps: &[Step]) -> Vec<Went> {
    steps.iter().filter_map(|step| step.way(true)).collect()
}

pub struct Past {
    pub number: u64,
    pub job: u64,
    pub steps: Vec<Step>,
    pub whole: bool,
    pub tried: bool,
    pub lost: Option<Vec<Tagged>>,
}

#[derive(Default)]
pub struct History {
    count: u64,
    pub past: Vec<Past>,
}

impl History {
    pub fn last(&self) -> Option<&Past> {
        self.past.last()
    }

    fn add(&mut self, past: Past) -> Option<u64> {
        let number = past.number;
        self.past.push(past);
        let mut files: usize = self.past.iter().map(|past| past.steps.len()).sum();
        while self.past.len() > 1 && (self.past.len() > PAST || files > PAST_FILES) {
            files -= self.past.remove(0).steps.len();
        }
        Some(number)
    }
}

impl Desk {
    pub(super) fn keep(&self, steps: Vec<Step>, whole: bool, mut outcome: Outcome) -> Outcome {
        if steps.is_empty() {
            return outcome;
        }
        outcome.went = steps.iter().filter_map(|step| step.way(false)).collect();
        let mut history = locked(&self.past);
        let lost = self.take_tags_along(&steps);
        let lost = lost.map_err(|why| say_tags_stayed(&mut outcome, &why));
        history.count += 1;
        let number = history.count;
        outcome.undo = history.add(Past {
            number,
            job: self.job,
            steps,
            whole,
            tried: false,
            lost: lost.ok(),
        });
        outcome
    }

    fn take_tags_along(&self, steps: &[Step]) -> Result<Vec<Tagged>, String> {
        let moved: Vec<_> = steps.iter().filter_map(Step::moved).collect();
        match &self.tags {
            Some(tags) if !moved.is_empty() => tags.go_along(&moved),
            _ => Ok(Vec::new()),
        }
    }

    fn take_tags_back(&self, past: &mut Past, undone: &[Step], outcome: &mut Outcome) {
        let (Some(tags), Some(lost)) = (&self.tags, &mut past.lost) else {
            return;
        };
        let moved = undone.iter().filter_map(Step::moved);
        let moved: Vec<_> = moved.map(|(before, now)| (now, before)).collect();
        if moved.is_empty() {
            return;
        }
        let places: HashSet<&Path> = moved.iter().map(|(now, _)| now.as_path()).collect();
        let is_free = |path: &Path| path.ancestors().any(|above| places.contains(above));
        let all = std::mem::take(lost).into_iter();
        let (free, taken): (Vec<_>, _) = all.partition(|(path, _)| is_free(path));
        *lost = taken;
        if let Err(why) = tags.go_back(&moved, &free) {
            say_tags_stayed(outcome, &why);
        }
    }

    pub(super) fn undo(&self, number: Option<u64>) -> Outcome {
        let mut history = locked(&self.past);
        let last = history.last().map(|past| past.number);
        if number.is_some() && last != number {
            return says(
                tr!("Something else was done after that. The command Undo takes it back first")
                    .into(),
            );
        }
        let past = history.past.pop();
        drop(history);
        match past {
            None => says(tr!("There is nothing to undo").into()),
            Some(past) if past.whole => self.undo_names(past),
            Some(past) => self.undo_steps(past),
        }
    }

    fn undo_names(&self, mut past: Past) -> Outcome {
        let all = past.steps.len();
        let mut progress = self.progress(Deed::Undo.doing(all), all as u64);
        let (mut undone, mut failed) = (Vec::new(), None);
        for (i, step) in past.steps.iter().enumerate().rev() {
            progress.at(0);
            if let Some((before, now)) = step.went() {
                match rename(now, before) {
                    Ok(()) => undone.push(i),
                    Err(error) => {
                        failed = Some((now.to_path_buf(), before.to_path_buf(), error));
                        break;
                    }
                }
            }
            progress.done += 1;
        }
        let Some((now, before, error)) = failed else {
            let mut outcome = Outcome {
                words: tr!("Undone").into(),
                made: back(&past.steps),
                ..Outcome::default()
            };
            let mut steps = std::mem::take(&mut past.steps);
            steps.reverse();
            outcome.went = ways_back(&steps);
            self.take_tags_back(&mut past, &steps, &mut outcome);
            return outcome;
        };
        let mut count = Count::default();
        count.fail(&now, before.parent(), &error);
        undone.reverse();
        undone.retain(|&i| {
            let went = past.steps[i].went();
            went.is_some_and(|(before, now)| rename(before, now).is_err())
        });
        count.done = undone.len();
        let undone = undone.into_iter().rev();
        let undone: Vec<Step> = undone.map(|i| past.steps.remove(i)).collect();
        let mut outcome = Outcome {
            words: count.words(Deed::Undo, all),
            went: ways_back(&undone),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.take_tags_back(&mut past, &undone, &mut outcome);
        outcome.undo = self.keep_again(past);
        outcome
    }

    fn undo_steps(&self, mut past: Past) -> Outcome {
        let steps = std::mem::take(&mut past.steps);
        let all = steps.len();
        let mut progress = self.progress(Deed::Undo.doing(all), 0);
        let mut to = Vec::new();
        let mut sizes = Vec::new();
        for step in &steps {
            let mut size = 0;
            if let Some((before, now)) = step.went()
                && !super::is_same_disk(now, before.parent().unwrap_or(before))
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
                Step::Dated {
                    path,
                    before,
                    after,
                } => self.date_back(path, *before, *after),
                Step::Rewritten(file) => self.rewrite_one(file).map(drop),
                Step::Moved { before, now } | Step::Thrown { before, now } => {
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
                        Step::Moved { before, now } | Step::Thrown { before, now } => {
                            (now, before.parent())
                        }
                        Step::Copied { path, .. }
                        | Step::Folder(path)
                        | Step::Dated { path, .. }
                        | Step::Rewritten(Rewrite { path, .. }) => (path, None),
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
            _ if count.done < all || count.troubles.count > 0 => count.words(Deed::Undo, all),
            0 => tr!("Undone").into(),
            1 => tr!("Undone. The copy is in the {trash}", trash = trash()),
            _ => tr!("Undone. The copies are in the {trash}", trash = trash()),
        };
        past.tried = past.tried && count.done == 0;
        let mut outcome = Outcome {
            words,
            made: back(&went),
            went: ways_back(&went),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.take_tags_back(&mut past, &went, &mut outcome);
        outcome.undo = self.keep_again(past);
        outcome
    }

    fn keep_again(&self, mut past: Past) -> Option<u64> {
        if past.steps.is_empty() || past.tried {
            return None;
        }
        past.tried = true;
        locked(&self.past).add(past)
    }

    fn throw_copy(&self, path: &Path, id: &Id) -> io::Result<()> {
        if !Id::of(path)?.is_same(id) {
            return Err(io::Error::other(tr!("it is another file by now")));
        }
        (self.trash)(path).map(drop)
    }

    fn remove_new_folder(&self, path: &Path) -> io::Result<()> {
        match fs::remove_dir(path) {
            Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => {
                for file in fs::read_dir(path)? {
                    let name = file?.file_name();
                    if !OF_THE_SYSTEM.iter().any(|own| name == *own) {
                        return Err(io::Error::other(tr!("there are files in it by now")));
                    }
                }
                (self.trash)(path).map(drop)
            }
            done => done,
        }
    }
}

fn say_tags_stayed(outcome: &mut Outcome, why: &str) {
    outcome.words += &format!(". {}", tr!("The tags did not go along. {why}", why = why));
}

fn back(went: &[Step]) -> Option<Selected> {
    let before = went.iter().filter_map(|step| Some(step.went()?.0));
    let before: Vec<_> = before.collect();
    let folder = before.last()?.parent()?;
    let here = before.iter().filter(|path| path.parent() == Some(folder));
    let names = here.filter(|path| facts(path).is_ok()).map(|p| name_of(p));
    selected(folder, names.collect())
}
