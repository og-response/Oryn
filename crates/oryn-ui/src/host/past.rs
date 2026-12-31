use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::system::trash;
use crate::{Outcome, Rewrite, Selected, Went};
use organza_files::{Moved, relocate, rename};
use oryn_words::tr;

use super::date::date_of;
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
        id: Option<Id>,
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
            Step::Moved { before, now, .. } | Step::Thrown { before, now } => Some((before, now)),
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

    fn changes(&self) -> impl Iterator<Item = &Path> {
        let path = self.path();
        let from = self.went().and_then(|(before, _)| before.parent());
        [Some(path), path.parent(), from].into_iter().flatten()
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

    fn check(&self) -> io::Result<()> {
        match self {
            Step::Moved {
                now, id: Some(id), ..
            } => id.check(now),
            _ => Ok(()),
        }
    }

    fn back_at(before: &Path, now: &Path) -> Step {
        Step::Moved {
            before: now.into(),
            now: before.into(),
            id: Id::of(before).ok(),
        }
    }

    fn moved(&self) -> Option<(PathBuf, PathBuf)> {
        match self {
            Step::Moved { before, now, .. } => Some((before.clone(), now.clone())),
            _ => None,
        }
    }
}

impl Id {
    fn check(&self, path: &Path) -> io::Result<()> {
        match Id::of(path)?.is_same(self) {
            true => Ok(()),
            false => Err(io::Error::other(tr!("it is another file by now"))),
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
    restored: bool,
    age: u64,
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

    fn done(self, copies: usize, restored: bool) -> String {
        match (self, copies) {
            (Way::Undo, 1) if restored => {
                tr!("Undone. The item is back in the {trash}", trash = trash())
            }
            (Way::Undo, 2..) if restored => {
                tr!("Undone. The items are back in the {trash}", trash = trash())
            }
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
    age: u64,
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
        let taken = match way {
            Way::Undo => self.past.pop(),
            Way::Redo => self.ahead.pop(),
        };
        taken.map(|past| Past {
            age: self.age,
            ..past
        })
    }

    fn end_ahead(&mut self) {
        self.age += 1;
        self.ahead.clear();
    }

    fn add_ahead(&mut self, past: Past) {
        if past.age == self.age {
            self.ahead.push(past);
        }
    }

    fn date_ahead(&mut self, done: &[Step]) {
        let ahead = self.ahead.iter_mut().rev();
        let mut dated: Vec<_> = ahead
            .flat_map(|past| past.steps.iter_mut().rev())
            .filter_map(|step| match step {
                Step::Dated { path, after, .. } => Some((path.as_path(), after)),
                _ => None,
            })
            .collect();
        if dated.is_empty() {
            return;
        }
        let changed: HashSet<&Path> = done.iter().flat_map(Step::changes).collect();
        let mut seen = HashSet::new();
        dated.retain(|(path, _)| changed.contains(path) && path.is_dir() && seen.insert(*path));
        for (path, after) in dated {
            if let Ok(now) = date_of(path) {
                *after = now;
            }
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
        locked(&self.past).end_ahead();
        self.keep_done(steps, whole, outcome)
    }

    pub(super) fn keep_restored(&self, steps: Vec<Step>, outcome: Outcome) -> Outcome {
        let outcome = self.keep(steps, false, outcome);
        self.mark_restored(&outcome);
        outcome
    }

    fn mark_restored(&self, outcome: &Outcome) {
        let mut history = locked(&self.past);
        let mut past = history.past.iter_mut();
        if let Some(past) = past.find(|past| Some(past.number) == outcome.undo) {
            past.restored = true;
        }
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
            restored: false,
            age: 0,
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
        let (mut done, mut turned, mut failed) = (Vec::new(), Vec::new(), None);
        for (i, step) in past.steps.iter().enumerate().rev() {
            progress.at(0);
            if let Some((before, now)) = step.went() {
                match step.check().and_then(|()| rename(now, before)) {
                    Ok(()) => {
                        turned.push(Step::back_at(before, now));
                        done.push(i);
                    }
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
            words: way.done(0, false),
            ..Outcome::default()
        };
        if let Some((now, before, error)) = failed {
            count.fail(&now, before.parent(), &error);
            let mut left: Vec<_> = done.into_iter().zip(turned).rev().collect();
            left.retain(|(i, _)| {
                let went = past.steps[*i].went();
                went.is_some_and(|(before, now)| rename(before, now).is_err())
            });
            (done, turned) = left.into_iter().rev().unzip();
            count.done = done.len();
            outcome.words = count.words(way.deed(), all);
            outcome.troubles = count.troubles;
        } else {
            outcome.made = brought(way, past.steps.iter().rev());
        }
        let went: Vec<_> = done.into_iter().map(|i| past.steps.remove(i)).collect();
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
        let mut missing: Vec<PathBuf> = Vec::new();
        for (step, size) in steps.into_iter().zip(sizes).rev() {
            let is_missing = |to: &Path| missing.iter().any(|folder| to.starts_with(folder));
            if !progress.at(0) || step.brings().is_some_and(is_missing) {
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
                    if let Step::NoFolder(path) = &step {
                        missing.push(path.clone());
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
            false => way.done(copies, past.restored),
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
            Step::Moved { before, now, .. } | Step::Thrown { before, now } => {
                step.check()?;
                let moved = relocate(now, before, &mut |bytes| progress.at(bytes))?;
                if let Moved::Left(error) = moved {
                    count.left(now, &super::why(&error));
                }
                match step {
                    Step::Thrown { .. } => {
                        let path = before.clone();
                        return Ok(Id::of(before).ok().map(|id| Step::Copied { path, id }));
                    }
                    _ => Step::back_at(before, now),
                }
            }
        }))
    }

    fn settle(&self, way: Way, mut past: Past, walked: Walked, mut outcome: Outcome) -> Outcome {
        let Walked { went, turned } = walked;
        if way == Way::Redo {
            if !turned.is_empty() {
                locked(&self.past).date_ahead(&turned);
                outcome = self.keep_done(turned, past.whole, outcome);
                if past.restored {
                    self.mark_restored(&outcome);
                }
            }
            if past.is_kept_again() {
                locked(&self.past).add_ahead(past);
            }
            return outcome;
        }
        outcome.went = ways_back(&went);
        self.take_tags_back(&mut past, &went, &mut outcome);
        let mut history = locked(&self.past);
        if !turned.is_empty() {
            let number = history.next();
            history.add_ahead(Past {
                number,
                job: self.job,
                steps: turned,
                whole: past.whole,
                tried: false,
                lost: None,
                restored: past.restored,
                age: past.age,
            });
        }
        if past.is_kept_again() {
            outcome.undo = history.add(past);
        }
        outcome
    }

    fn throw_copy(&self, path: &Path, id: &Id) -> io::Result<PathBuf> {
        id.check(path)?;
        self.throw_away(path)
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
                self.throw_away(path).map(drop)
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
