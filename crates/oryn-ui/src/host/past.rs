use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::system::trash;
use crate::{Outcome, Rewrite, Selected, Went};
use organza_files::{Moved, relocate, rename};
use oryn_words::tr;

use super::{Count, Deed, Desk, Id, Progress, Tagged, facts, locked, name_of, says, selected};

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
    NoFolder(PathBuf),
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
            _ => None,
        }
    }

    fn path(&self) -> &Path {
        match self {
            Step::Moved { now, .. } | Step::Thrown { now, .. } => now,
            Step::Copied { path, .. }
            | Step::Folder(path)
            | Step::NoFolder(path)
            | Step::Dated { path, .. }
            | Step::Rewritten(Rewrite { path, .. }) => path,
        }
    }

    fn brings(&self) -> Option<&Path> {
        match self {
            Step::NoFolder(path) => Some(path),
            step => step.went().map(|(before, _)| before),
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

impl Past {
    fn is_kept_again(&mut self) -> bool {
        let kept = !self.steps.is_empty() && !self.tried;
        self.tried = true;
        kept
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

impl Way {
    fn deed(self) -> Deed<'static> {
        match self {
            Way::Undo => Deed::Undo,
            Way::Redo => Deed::Redo,
        }
    }

    fn done(self, copies: usize) -> String {
        match (self, copies) {
            (Way::Redo, _) => tr!("Redone").into(),
            (Way::Undo, 0) => tr!("Undone").into(),
            (Way::Undo, 1) => tr!("Undone. The copy is in the {trash}", trash = trash()),
            (Way::Undo, _) => tr!("Undone. The copies are in the {trash}", trash = trash()),
        }
    }
}

#[derive(Default)]
struct Walked {
    went: Vec<Step>,
    turned: Vec<Step>,
}

#[derive(Default)]
pub struct History {
    count: u64,
    pub past: Vec<Past>,
    ahead: Vec<Past>,
}

impl History {
    pub fn last(&self, way: Way) -> Option<&Past> {
        match way {
            Way::Undo => self.past.last(),
            Way::Redo => self.ahead.last(),
        }
    }

    fn take(&mut self, way: Way) -> Option<Past> {
        match way {
            Way::Undo => self.past.pop(),
            Way::Redo => self.ahead.pop(),
        }
    }

    fn next(&mut self) -> u64 {
        self.count += 1;
        self.count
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
    pub(super) fn keep(&self, steps: Vec<Step>, whole: bool, outcome: Outcome) -> Outcome {
        if steps.is_empty() {
            return outcome;
        }
        locked(&self.past).ahead.clear();
        self.keep_done(steps, whole, outcome)
    }

    fn keep_done(&self, steps: Vec<Step>, whole: bool, mut outcome: Outcome) -> Outcome {
        outcome.went = steps.iter().filter_map(|step| step.way(false)).collect();
        let mut history = locked(&self.past);
        let lost = self.take_tags_along(&steps);
        let lost = lost.map_err(|why| say_tags_stayed(&mut outcome, &why));
        let number = history.next();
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

    pub(super) fn walk(&self, way: Way, number: Option<u64>) -> Outcome {
        let mut history = locked(&self.past);
        let last = history.last(way).map(|past| past.number);
        if number.is_some() && last != number {
            return says(match way {
                Way::Undo => {
                    tr!("Something else was done after that. The command Undo takes it back first")
                        .into()
                }
                Way::Redo => tr!("There is nothing to redo").into(),
            });
        }
        let past = history.take(way);
        drop(history);
        match (past, way) {
            (None, Way::Undo) => says(tr!("There is nothing to undo").into()),
            (None, Way::Redo) => says(tr!("There is nothing to redo").into()),
            (Some(past), way) if past.whole => self.walk_names(way, past),
            (Some(past), way) => self.walk_steps(way, past),
        }
    }

    fn walk_names(&self, way: Way, mut past: Past) -> Outcome {
        let all = past.steps.len();
        let mut progress = self.progress(way.deed().doing(all), all as u64);
        let (mut done, mut failed) = (Vec::new(), None);
        for (i, step) in past.steps.iter().enumerate().rev() {
            progress.at(0);
            if let Some((before, now)) = step.went() {
                match rename(now, before) {
                    Ok(()) => done.push(i),
                    Err(error) => {
                        failed = Some((now.to_path_buf(), before.to_path_buf(), error));
                        break;
                    }
                }
            }
            progress.done += 1;
        }
        let mut count = Count::default();
        let mut outcome = Outcome {
            words: way.done(0),
            ..Outcome::default()
        };
        if let Some((now, before, error)) = failed {
            count.fail(&now, before.parent(), &error);
            done.reverse();
            done.retain(|&i| {
                let went = past.steps[i].went();
                went.is_some_and(|(before, now)| rename(before, now).is_err())
            });
            done.reverse();
            count.done = done.len();
            outcome.words = count.words(way.deed(), all);
            outcome.troubles = count.troubles;
        } else {
            outcome.made = brought(way, past.steps.iter().rev());
        }
        let went: Vec<_> = done.into_iter().map(|i| past.steps.remove(i)).collect();
        let turned = went.iter().filter_map(|step| {
            let (before, now) = step.went()?;
            Some(Step::Moved {
                before: now.into(),
                now: before.into(),
            })
        });
        let turned = turned.collect();
        self.settle(way, past, Walked { went, turned }, outcome)
    }

    fn walk_steps(&self, way: Way, mut past: Past) -> Outcome {
        let steps = std::mem::take(&mut past.steps);
        let all = steps.len();
        let mut progress = self.progress(way.deed().doing(all), 0);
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
        let (mut walked, mut left) = (Walked::default(), Vec::new());
        for (step, size) in steps.into_iter().zip(sizes).rev() {
            if !progress.at(0) {
                left.push(step);
                continue;
            }
            match self.walk_one(&step, &mut progress, &mut count) {
                Ok(turned) => {
                    count.done += 1;
                    copies += usize::from(matches!(step, Step::Copied { .. }));
                    walked.went.push(step);
                    walked.turned.extend(turned);
                }
                Err(error) => {
                    if error.kind() != ErrorKind::Interrupted {
                        let folder = step.went().and_then(|(before, _)| before.parent());
                        count.fail(step.path(), folder, &error);
                    }
                    left.push(step);
                }
            }
            progress.done += size;
        }
        left.reverse();
        past.steps = left;
        let words = match count.done < all || count.troubles.count > 0 {
            true => count.words(way.deed(), all),
            false => way.done(copies),
        };
        past.tried = past.tried && count.done == 0;
        let outcome = Outcome {
            words,
            made: brought(way, walked.went.iter()),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.settle(way, past, walked, outcome)
    }

    fn walk_one(
        &self,
        step: &Step,
        progress: &mut Progress,
        count: &mut Count,
    ) -> io::Result<Option<Step>> {
        Ok(Some(match step {
            Step::Copied { path, id } => Step::Thrown {
                now: self.throw_copy(path, id)?,
                before: path.clone(),
            },
            Step::Folder(path) => {
                self.remove_new_folder(path)?;
                Step::NoFolder(path.clone())
            }
            Step::NoFolder(path) => {
                fs::create_dir(path)?;
                Step::Folder(path.clone())
            }
            Step::Dated {
                path,
                before,
                after,
            } => Step::Dated {
                path: path.clone(),
                before: *after,
                after: self.date_back(path, *before, *after)?,
            },
            Step::Rewritten(file) => Step::Rewritten(self.rewrite_one(file)?),
            Step::Moved { before, now } | Step::Thrown { before, now } => {
                let moved = relocate(now, before, &mut |bytes| progress.at(bytes))?;
                if let Moved::Left(error) = moved {
                    count.left(now, &super::why(&error));
                }
                match step {
                    Step::Thrown { .. } => {
                        let path = before.clone();
                        return Ok(Id::of(before).ok().map(|id| Step::Copied { path, id }));
                    }
                    _ => Step::Moved {
                        before: now.clone(),
                        now: before.clone(),
                    },
                }
            }
        }))
    }

    fn settle(&self, way: Way, mut past: Past, walked: Walked, mut outcome: Outcome) -> Outcome {
        let Walked { went, turned } = walked;
        if way == Way::Redo {
            if !turned.is_empty() {
                outcome = self.keep_done(turned, past.whole, outcome);
            }
            if past.is_kept_again() {
                locked(&self.past).ahead.push(past);
            }
            return outcome;
        }
        outcome.went = ways_back(&went);
        self.take_tags_back(&mut past, &went, &mut outcome);
        let mut history = locked(&self.past);
        if !turned.is_empty() {
            let number = history.next();
            history.ahead.push(Past {
                number,
                job: self.job,
                steps: turned,
                whole: past.whole,
                tried: false,
                lost: None,
            });
        }
        if past.is_kept_again() {
            outcome.undo = history.add(past);
        }
        outcome
    }

    fn throw_copy(&self, path: &Path, id: &Id) -> io::Result<PathBuf> {
        if !Id::of(path)?.is_same(id) {
            return Err(io::Error::other(tr!("it is another file by now")));
        }
        (self.trash)(path)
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

fn brought<'a>(way: Way, went: impl Iterator<Item = &'a Step>) -> Option<Selected> {
    let brought: Vec<_> = went.filter_map(Step::brings).collect();
    let main = match way {
        Way::Undo => brought.last(),
        Way::Redo => brought.first(),
    };
    let folder = main?.parent()?;
    let here = brought.iter().filter(|path| path.parent() == Some(folder));
    let names = here.filter(|path| facts(path).is_ok()).map(|p| name_of(p));
    selected(folder, names.collect())
}

#[cfg(test)]
#[path = "past_tests.rs"]
mod tests;
