use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::packed::inside;
use super::{
    Archives, CheckCopies, Dates, KeepTags, Parts, Permit, Remakes, Seals, Tagged, TrashCan,
    Utilities,
};
use crate::format::number;
use crate::system::{folded, trash};
use crate::{
    Again, Bring, Change, Choice, Clash, Clashes, Facts, Moment, Outcome, Packing, Remake, Rewrite,
    Running, Seal, Secret, Selected, Spares, Sum, Thrown, Trouble, Troubles, Unseal,
};
use organza_files::{FileId, Moved};
use oryn_words::tr;

#[path = "archives.rs"]
mod archives;
#[path = "check.rs"]
mod check;
#[path = "date.rs"]
mod date;
#[path = "deed.rs"]
mod deed;
#[path = "delete.rs"]
mod delete;
#[path = "fresh.rs"]
mod fresh;
pub use fresh::Pasted;
#[path = "link.rs"]
mod link;
#[path = "pace.rs"]
pub mod pace;
#[path = "parts.rs"]
mod parts;
#[path = "past.rs"]
mod past;
#[path = "permit.rs"]
mod permit;
#[path = "queue.rs"]
mod queue;
#[path = "reach.rs"]
mod reach;
#[path = "remake.rs"]
mod remake;
#[path = "restore.rs"]
mod restore;
#[path = "rewrite.rs"]
mod rewrite;
#[path = "seal.rs"]
mod seal;
#[path = "spare.rs"]
mod spare;
#[path = "sync.rs"]
mod sync;
#[path = "unfinished.rs"]
pub mod unfinished;
#[path = "worker.rs"]
mod worker;

use deed::Deed;
use pace::{Pause, Ways};
use past::{History, Step, Way};
use seal::Turn;
use unfinished::{Mark, Notes};
pub use worker::{Tools, Worker};

const QUIET: Duration = Duration::from_millis(250);
const PACE: Duration = Duration::from_millis(100);
const LISTED: usize = 1000;

#[derive(Debug)]
pub enum Task {
    Put {
        files: Vec<PathBuf>,
        to: PathBuf,
        moves: bool,
        checks: Option<bool>,
    },
    NewFolder {
        folder: PathBuf,
        name: String,
    },
    Link(Vec<PathBuf>),
    Date(Vec<PathBuf>, Moment),
    PasteAsFile {
        folder: PathBuf,
        pasted: Pasted,
    },
    NewFile {
        folder: PathBuf,
        name: String,
    },
    Gather {
        files: Vec<PathBuf>,
        name: String,
    },
    Rename {
        folder: PathBuf,
        names: Vec<(String, String)>,
    },
    Extract(Vec<PathBuf>),
    Compress {
        files: Vec<PathBuf>,
        name: String,
        packing: Packing,
        password: Option<Secret>,
    },
    Encrypt {
        files: Vec<PathBuf>,
        with: Seal,
    },
    Decrypt {
        files: Vec<PathBuf>,
        with: Unseal,
    },
    Split {
        file: PathBuf,
        size: u64,
    },
    Join(PathBuf),
    Remake(Vec<PathBuf>, Remake),
    Trash(Vec<PathBuf>),
    TrashSpares(Vec<Spares>),
    Restore(Vec<Thrown>),
    Purge(Vec<Thrown>),
    Sync(Vec<Bring>),
    Rewrite(Vec<Rewrite>),
    KeepSums {
        folder: PathBuf,
        name: String,
        sums: Vec<Sum>,
    },
    Delete(Vec<PathBuf>),
    Permit(Vec<PathBuf>, Change),
    Undo(Option<u64>),
    Redo(Option<u64>),
}

impl Task {
    fn asks_checks(&self) -> Option<bool> {
        match self {
            Task::Put { checks, .. } => *checks,
            _ => None,
        }
    }

    fn can_be_undone(&self) -> bool {
        !matches!(self, Task::Delete(_) | Task::Purge(_) | Task::Permit(..))
    }

    fn files(&self) -> String {
        if let Task::Restore(items) | Task::Purge(items) = self {
            return few(items.iter().map(|item| item.name.clone()));
        }
        let files = match self {
            Task::Put { files, .. }
            | Task::Extract(files)
            | Task::Compress { files, .. }
            | Task::Encrypt { files, .. }
            | Task::Decrypt { files, .. }
            | Task::Remake(files, _)
            | Task::Link(files)
            | Task::Date(files, _)
            | Task::Gather { files, .. }
            | Task::Trash(files)
            | Task::Delete(files)
            | Task::Permit(files, _) => &files[..],
            _ => &[],
        };
        few(files.iter().map(|file| name_of(file)))
    }

    fn words(&self) -> String {
        match self {
            Task::Put {
                files, to, moves, ..
            } => {
                let to = &name_of(to);
                let deed = match moves {
                    true => Deed::Move { to },
                    false => Deed::Copy { to },
                };
                deed.doing(files.len())
            }
            Task::Extract(files) => Deed::Extract { to: None }.doing(files.len()),
            Task::Encrypt { files, .. } => Deed::Encrypt.doing(files.len()),
            Task::Decrypt { files, .. } => Deed::Decrypt.doing(files.len()),
            Task::Split { file, .. } => tr!("Splitting {name}", name = name_of(file)),
            Task::Join(file) => tr!("Joining {name}", name = name_of(file)),
            Task::Link(files) => Deed::Link.doing(files.len()),
            Task::Date(files, _) => Deed::Date.doing(files.len()),
            Task::Remake(files, _) => Deed::Remake.doing(files.len()),
            Task::Trash(files) => Deed::Throw.doing(files.len()),
            Task::TrashSpares(spares) => Deed::Throw.doing(spares.len()),
            Task::Restore(items) => Deed::Restore.doing(items.len()),
            Task::Sync(all) => Deed::Sync.doing(all.len()),
            Task::Rewrite(all) => Deed::Rewrite.doing(all.len()),
            Task::Undo(_) => Deed::Undo.doing(1),
            Task::Redo(_) => Deed::Redo.doing(1),
            Task::Gather { files, name } => Deed::Move { to: name }.doing(files.len()),
            Task::NewFolder { name, .. }
            | Task::NewFile { name, .. }
            | Task::Compress { name, .. }
            | Task::KeepSums { name, .. } => tr!("Making {name}", name = name),
            Task::PasteAsFile { pasted, .. } => tr!("Making {name}", name = pasted.name(1)),
            Task::Rename { names, .. } => tr!(
                "Renaming {count} item",
                "Renaming {count} items",
                count = names.len()
            ),
            Task::Delete(files) => delete::doing(files.len()),
            Task::Purge(items) => delete::doing(items.len()),
            Task::Permit(files, _) => tr!(
                "Changing {count} item",
                "Changing {count} items",
                count = files.len()
            ),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum News {
    Working {
        job: u64,
        words: String,
        paused: bool,
    },
    Works(Vec<Running>),
    Ask(Clashes),
    Done(Outcome),
}

type Answers = Mutex<Receiver<Option<Vec<Choice>>>>;

struct Desk {
    job: u64,
    tell: Box<dyn Fn(News) + Send>,
    answers: Arc<Answers>,
    stop: Arc<AtomicBool>,
    pause: Arc<Pause>,
    ways: Arc<Ways>,
    asked_checks: Option<bool>,
    checks: Option<Arc<dyn CheckCopies>>,
    trash: fn(&Path) -> io::Result<PathBuf>,
    past: Arc<Mutex<History>>,
    notes: Option<Arc<Notes>>,
    permit: Option<Permit>,
    tags: Option<Arc<dyn KeepTags>>,
    archives: Option<Arc<dyn Archives>>,
    utilities: Option<Arc<dyn Utilities>>,
    seals: Option<Arc<dyn Seals>>,
    parts: Option<Arc<dyn Parts>>,
    remakes: Option<Arc<dyn Remakes>>,
    dates: Option<Arc<dyn Dates>>,
    can: Option<Arc<dyn TrashCan>>,
}

struct Progress<'a> {
    desk: &'a Desk,
    words: String,
    whole: u64,
    done: u64,
    brought: u64,
    next: Instant,
    percent: Option<u64>,
}

impl Progress<'_> {
    fn at(&mut self, part: u64) -> bool {
        let percent = (self.done + part) * 100 / self.whole.max(1);
        let percent = percent.min(99);
        if self.percent != Some(percent) && Instant::now() >= self.next {
            self.percent = Some(percent);
            self.next = Instant::now() + PACE;
            let words = match self.whole {
                0 => self.words.clone(),
                _ => format!("{}, {percent}%", self.words),
            };
            (self.desk.tell)(News::Working {
                job: self.desk.job,
                words,
                paused: false,
            });
        }
        self.desk.pause.wait(&self.desk.stop);
        self.goes_on()
    }

    fn bring(&mut self, part: u64) -> bool {
        let new = part.saturating_sub(std::mem::replace(&mut self.brought, part));
        self.desk.ways.limit.spend(new, &self.desk.stop);
        self.at(part)
    }

    fn size(&mut self, path: &Path) -> u64 {
        let (mut size, mut open) = (0, vec![path.to_path_buf()]);
        while let Some(path) = open.pop() {
            if !self.at(0) {
                break;
            }
            let Ok(facts) = fs::symlink_metadata(&path) else {
                continue;
            };
            if facts.is_dir() {
                let files = fs::read_dir(&path).into_iter().flatten().flatten();
                open.extend(files.map(|file| file.path()));
            } else {
                size += facts.len();
            }
        }
        size
    }

    fn goes_on(&self) -> bool {
        !self.desk.stop.load(Ordering::Acquire)
    }
}

#[derive(Default)]
struct Count {
    done: usize,
    troubles: Troubles,
}

impl Count {
    fn say(&mut self, path: &Path, words: &str) {
        self.troubles.count += 1;
        if self.troubles.list.len() < LISTED {
            let name = format!("{}: ", name_of(path));
            self.troubles.list.push(Trouble {
                path: path.display().to_string(),
                why: words.strip_prefix(&name).unwrap_or(words).into(),
            });
        }
    }

    fn fail(&mut self, path: &Path, folder: Option<&Path>, error: &io::Error) {
        let gone = folder.filter(|folder| facts(path).is_ok() && facts(folder).is_err());
        self.say(gone.unwrap_or(path), &why(error));
    }

    fn left(&mut self, path: &Path, why: &str) {
        let words = tr!("the original could not be removed. {why}", why = why);
        self.say(path, &words);
    }

    fn words(&self, deed: Deed, all: usize) -> String {
        self.with_reason(deed.done(self.done, all))
    }

    fn with_reason(&self, mut words: String) -> String {
        if let Some(Trouble { path, why }) = self.troubles.list.first() {
            words = format!("{words}. {}: {why}", name_of(Path::new(path)));
            if self.troubles.count > 1 {
                words = tr!(
                    "{words}, and {more} more",
                    words = words,
                    more = number(self.troubles.count - 1),
                );
            }
        }
        words
    }
}

impl Desk {
    fn work(&self, task: Task) -> Outcome {
        match task {
            Task::Put {
                files, to, moves, ..
            } => self.put(files, &to, moves),
            Task::NewFolder { folder, name } => self.new_folder(&folder, &name),
            Task::Link(files) => self.link(&files),
            Task::Date(files, at) => self.set_dates(&files, at),
            Task::PasteAsFile { folder, pasted } => self.paste_as_file(&folder, pasted),
            Task::NewFile { folder, name } => self.new_file(&folder, &name),
            Task::Gather { files, name } => self.gather(&files, &name),
            Task::Rename { folder, names } => self.rename(&folder, names),
            Task::Extract(files) => self.extract(&files),
            Task::Compress {
                files,
                name,
                packing,
                password,
            } => self.compress(&files, &name, (packing, password.as_ref())),
            Task::Encrypt { files, with } => self.turn(&files, Turn::Encrypt(&with)),
            Task::Decrypt { files, with } => self.turn(&files, Turn::Decrypt(&with)),
            Task::Split { file, size } => self.split(&file, size),
            Task::Join(first) => self.join(&first),
            Task::Remake(files, how) => self.remake(&files, how),
            Task::Trash(files) => self.throw(&outermost(files), |_| Ok(())),
            Task::TrashSpares(spares) => self.throw_spares(&spares),
            Task::Restore(items) => self.restore(&items),
            Task::Purge(items) => self.purge(&items),
            Task::Sync(all) => self.sync(&all),
            Task::Rewrite(all) => self.rewrite(&all),
            Task::KeepSums { folder, name, sums } => self.keep_sums(&folder, &name, &sums),
            Task::Delete(files) => self.delete(&outermost(files), |_| Ok(())),
            Task::Permit(files, change) => self.permit(&files, change),
            Task::Undo(number) => self.walk(Way::Undo, number),
            Task::Redo(number) => self.walk(Way::Redo, number),
        }
    }

    fn progress(&self, words: String, whole: u64) -> Progress<'_> {
        Progress {
            desk: self,
            words,
            whole,
            done: 0,
            brought: 0,
            next: Instant::now() + QUIET,
            percent: None,
        }
    }

    fn mark(&self, to: &[&Path]) -> Option<Mark> {
        let notes = self.notes.as_ref().filter(|_| !to.is_empty());
        notes.and_then(|notes| notes.mark(to))
    }

    fn put(&self, mut files: Vec<PathBuf>, to: &Path, moves: bool) -> Outcome {
        let archives = self.archives.as_deref();
        if let Some(packed) = archives.and_then(|archives| inside(archives, &files)) {
            return self.take_out(&packed, to);
        }
        let label = name_of(to);
        let deed = if moves {
            Deed::Move { to: &label }
        } else {
            Deed::Copy { to: &label }
        };
        if moves {
            files = outermost(files);
            files.retain(|file| !is_in(file, to));
        }
        let all = files.len();
        if all == 0 {
            return says(deed.nothing().into());
        }
        let from = files[0].parent();
        let of_one = files.iter().all(|file| file.parent() == from);
        let from = match of_one {
            true => from.map(name_of).unwrap_or_default(),
            false => tr!("different folders").into(),
        };
        let Some(mut choices) = self.choose(&files, from, to, moves) else {
            return says(deed.nothing().into());
        };
        files.retain(|file| choices.get(file) != Some(&Choice::Skip));
        let chosen = files.len();
        let mut progress = self.progress(deed.doing(chosen), 0);
        let writes = |file: &PathBuf| !moves || !is_same_disk(file, to);
        let times = 1 + u64::from(self.checker().is_some());
        let mut size = |file| match writes(file) {
            true => times * progress.size(file),
            false => 0,
        };
        let sizes: Vec<u64> = files.iter().map(&mut size).collect();
        progress.whole = sizes.iter().sum();
        let _mark = files.iter().any(writes).then(|| self.mark(&[to]));
        let (mut count, mut steps) = (Count::default(), Vec::new());
        let (mut made, mut failed) = (Vec::new(), Vec::new());
        let mut filled = HashSet::new();
        for (file, size) in files.iter().zip(sizes) {
            if !progress.at(0) {
                break;
            }
            let mut choice = choices.remove(file).unwrap_or_default();
            let there = file
                .file_name()
                .and_then(|name| Id::of(&to.join(name)).ok());
            if there.is_some_and(|there| filled.contains(&there)) {
                choice = Choice::KeepBoth;
            }
            match self.put_one(file, to, moves, choice, &mut progress) {
                Ok(put) => {
                    count.done += 1;
                    made.push(name_of(&put.path));
                    filled.extend(Id::of(&put.path));
                    steps.extend(put.steps);
                    if let Some(why) = put.left {
                        count.left(file, &why);
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => break,
                Err(error) => {
                    count.fail(file, Some(to), &error);
                    failed.extend(facts(file).is_ok().then(|| file.clone()));
                }
            }
            progress.done += size;
        }
        let outcome = Outcome {
            words: count.words(deed, chosen),
            made: selected(to, made),
            again: (!failed.is_empty()).then(|| Again {
                files: failed,
                to: to.into(),
                moves,
                checks: self.asked_checks,
            }),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    fn choose(
        &self,
        files: &[PathBuf],
        from: String,
        to: &Path,
        moves: bool,
    ) -> Option<HashMap<PathBuf, Choice>> {
        let mut asked = Vec::new();
        let mut clashes = Vec::new();
        for file in files.iter().filter(|file| !is_in(file, to)) {
            let Some(name) = file.file_name() else {
                continue;
            };
            if let (Ok(coming), Ok(there)) = (facts(file), facts(&to.join(name))) {
                asked.push(file.clone());
                clashes.push(Clash {
                    name: name.to_string_lossy().into(),
                    coming,
                    there,
                });
            }
        }
        let choices = self.ask(clashes, (from, name_of(to)), files.len(), moves)?;
        Some(asked.into_iter().zip(choices).collect())
    }

    fn ask(
        &self,
        files: Vec<Clash>,
        (from, to): (String, String),
        count: usize,
        moves: bool,
    ) -> Option<Vec<Choice>> {
        if files.is_empty() {
            return Some(Vec::new());
        }
        let answers = locked(&self.answers);
        (self.tell)(News::Ask(Clashes {
            moves,
            from,
            to,
            count,
            files,
        }));
        answers.recv().ok().flatten()
    }

    fn put_one(
        &self,
        file: &Path,
        to: &Path,
        moves: bool,
        choice: Choice,
        progress: &mut Progress,
    ) -> io::Result<Put> {
        let name = file.file_name().ok_or(ErrorKind::InvalidInput)?;
        self.put_as(file, (to, name), moves, choice, progress)
    }

    fn put_as(
        &self,
        file: &Path,
        (to, name): (&Path, &OsStr),
        moves: bool,
        choice: Choice,
        progress: &mut Progress,
    ) -> io::Result<Put> {
        let folder = fs::symlink_metadata(file)?.is_dir();
        if folder && holds(file, to) {
            return Err(io::Error::other(tr!("a folder cannot go into itself")));
        }
        let mut put = |target: &Path| self.bring(file, target, moves, progress);
        let target = to.join(name);
        let old = if choice == Choice::Replace && facts(&target).is_ok() {
            if holds(&target, file) {
                return Err(io::Error::other(tr!(
                    "it is in the folder it would replace"
                )));
            }
            let before = as_written(&target);
            Some((before, self.throw_away(&target)?))
        } else {
            None
        };
        let placed = match put(&target) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                to_free_name(to, name, folder, &mut put)
            }
            done => done.map(|moved| (target, moved)),
        };
        let (path, moved) = match (placed, &old) {
            (Err(error), Some((before, now))) => {
                return Err(match organza_files::rename(now, before) {
                    Ok(()) => error,
                    Err(_) => io::Error::other(tr!(
                        "{why}. The file that it was to replace is in the {trash}",
                        why = why(&error),
                        trash = trash(),
                    )),
                });
            }
            (placed, _) => placed?,
        };
        if let Moved::Left(error) = moved {
            let mut left = why(&error);
            if old.is_some() {
                left = tr!(
                    "{why}. The file that was replaced is in the {trash}",
                    why = left,
                    trash = trash(),
                );
            }
            return Ok(Put {
                path,
                steps: Vec::new(),
                left: Some(left),
            });
        }
        let old = old.map(|(before, now)| Step::Thrown { before, now });
        let new = if moves {
            Step::Moved {
                before: file.into(),
                now: path.clone(),
                id: None,
            }
        } else {
            Step::Copied {
                id: Id::of(&path)?,
                path: path.clone(),
            }
        };
        let steps = old.into_iter().chain([new]).collect();
        Ok(Put {
            path,
            steps,
            left: None,
        })
    }

    fn checker(&self) -> Option<&dyn CheckCopies> {
        let always = || self.ways.checks.load(Ordering::Acquire);
        let checks = self.asked_checks.unwrap_or_else(always);
        self.checks.as_deref().filter(|_| checks)
    }

    fn bring(
        &self,
        file: &Path,
        target: &Path,
        moves: bool,
        progress: &mut Progress,
    ) -> io::Result<Moved> {
        let around = target.parent().unwrap_or(target);
        let limited = !is_same_disk(file, around);
        progress.brought = 0;
        let mut brought = 0;
        let mut told = |bytes| {
            brought = bytes;
            match limited {
                true => progress.bring(bytes),
                false => progress.at(bytes),
            }
        };
        let Some(checks) = self.checker() else {
            return match moves {
                true => organza_files::relocate(file, target, &mut told),
                false => organza_files::copy(file, target, &mut told).map(|()| Moved::Whole),
            };
        };
        if moves {
            match organza_files::rename(file, target) {
                Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
                done => return done.map(|()| Moved::Whole),
            }
        }
        organza_files::copy(file, target, &mut told)?;
        let checked = check::check(checks, file, target, &mut |read| {
            progress.at(brought + read)
        });
        match checked {
            Ok(checked) if moves => Ok(checked.remove()),
            Ok(_) => Ok(Moved::Whole),
            Err(error) => {
                organza_files::delete(target, &mut |_, _| true);
                Err(error)
            }
        }
    }

    fn rename(&self, folder: &Path, names: Vec<(String, String)>) -> Outcome {
        let all = names.len();
        let mut progress = self.progress(
            tr!(
                "Renaming {count} item",
                "Renaming {count} items",
                count = all
            ),
            all as u64,
        );
        let mut steps = Vec::new();
        match rename_all(folder, &inner_first(&names), &mut steps, &mut progress) {
            Ok(()) => {
                let outcome = Outcome {
                    words: match &names[..] {
                        [(old, new)] => tr!(
                            "Renamed {old} to {new}",
                            old = name_of(Path::new(old)),
                            new = name_of(Path::new(new)),
                        ),
                        _ => tr!("Renamed {count} item", "Renamed {count} items", count = all),
                    },
                    made: selected(folder, names.into_iter().map(|(_, new)| new).collect()),
                    ..Outcome::default()
                };
                self.keep(steps, true, outcome)
            }
            Err((name, error)) => {
                let mut left = Vec::new();
                while let Some(step) = steps.pop() {
                    if let Some((before, now)) = step.went()
                        && organza_files::rename(now, before).is_err()
                    {
                        left.push(step);
                    }
                }
                left.reverse();
                let mut words = tr!("Nothing renamed").to_string();
                if !left.is_empty() {
                    words = tr!(
                        "{count} item kept a new name",
                        "{count} items kept a new name",
                        count = left.len(),
                    );
                }
                if error.kind() != ErrorKind::Interrupted {
                    words = format!("{words}. {}: {}", name_of(Path::new(&name)), why(&error));
                }
                self.keep(left, true, says(words))
            }
        }
    }

    fn throw(&self, files: &[PathBuf], may_go: impl Fn(usize) -> Result<(), String>) -> Outcome {
        let mut progress = self.progress(Deed::Throw.doing(files.len()), files.len() as u64);
        let (mut count, mut steps) = (Count::default(), Vec::new());
        for (index, file) in files.iter().enumerate() {
            if !progress.at(0) {
                break;
            }
            progress.done += 1;
            if let Err(why) = may_go(index) {
                count.say(file, &why);
                continue;
            }
            if !progress.goes_on() {
                break;
            }
            match self.throw_away(file) {
                Ok(now) => {
                    count.done += 1;
                    steps.push(Step::Thrown {
                        before: file.clone(),
                        now,
                    });
                }
                Err(error) => count.fail(file, None, &error),
            }
        }
        let outcome = Outcome {
            words: count.words(Deed::Throw, files.len()),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }
}

pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Put {
    path: PathBuf,
    steps: Vec<Step>,
    left: Option<String>,
}

fn few(mut names: impl Iterator<Item = String>) -> String {
    let first = names.next().unwrap_or_default();
    match names.next() {
        Some(_) => format!("{first}, …"),
        None => first,
    }
}

fn outermost(mut files: Vec<PathBuf>) -> Vec<PathBuf> {
    let parent = files.first().and_then(|file| file.parent());
    if files.iter().all(|file| file.parent() == parent) {
        return files;
    }
    let all: HashSet<PathBuf> = files.iter().cloned().collect();
    files.retain(|file| !file.ancestors().skip(1).any(|above| all.contains(above)));
    files
}

fn inner_first(names: &[(String, String)]) -> Vec<&(String, String)> {
    let mut names: Vec<_> = names.iter().collect();
    names.sort_by_cached_key(|(old, _)| Reverse(Path::new(old).components().count()));
    names
}

fn aside_in(folder: &Path) -> PathBuf {
    folder.join(format!(".rename-{}.part", std::process::id()))
}

fn rename_all(
    folder: &Path,
    names: &[&(String, String)],
    steps: &mut Vec<Step>,
    progress: &mut Progress,
) -> Result<(), (String, io::Error)> {
    let owners = names.iter().enumerate();
    let owners: HashMap<String, usize> = owners.map(|(i, &(old, _))| (folded(old), i)).collect();
    let mut started = HashSet::new();
    for first in 0..names.len() {
        let (mut chain, mut next) = (Vec::new(), Some(first));
        while let Some(i) = next.filter(|&i| started.insert(i)) {
            chain.push(i);
            let owner = owners.get(&folded(&names[i].1)).copied();
            next = owner.filter(|&owner| owner != i);
        }
        let circle = chain.len() > 1 && next == chain.first().copied();
        let mut aside = None;
        let mut give = |old: &Path, new: PathBuf| {
            organza_files::rename(old, &new)?;
            steps.push(Step::Moved {
                before: old.into(),
                now: new,
                id: None,
            });
            io::Result::Ok(())
        };
        if circle {
            let (old, name) = (folder.join(&names[first].0), &names[first].0);
            let away = aside_in(old.parent().unwrap_or(folder));
            give(&old, away.clone()).map_err(|error| (name.clone(), error))?;
            aside = Some(away);
        }
        for &i in chain.iter().rev() {
            let (old, new) = names[i];
            let fail = |error| (old.clone(), error);
            if !progress.at(0) {
                return Err(fail(ErrorKind::Interrupted.into()));
            }
            let from = aside.take_if(|_| i == first);
            let from = from.unwrap_or_else(|| folder.join(old));
            give(&from, folder.join(new)).map_err(fail)?;
            progress.done += 1;
        }
    }
    Ok(())
}

fn to_free_name(
    to: &Path,
    name: &OsStr,
    folder: bool,
    put: &mut dyn FnMut(&Path) -> io::Result<Moved>,
) -> io::Result<(PathBuf, Moved)> {
    let name = Path::new(name);
    let whole = (name, None);
    let (stem, ending) = match (name.file_stem(), name.extension()) {
        (Some(stem), Some(ending)) if !folder || is_package(ending) => {
            (Path::new(stem), Some(ending))
        }
        _ => whole,
    };
    for n in 2.. {
        let mut free = stem.as_os_str().to_os_string();
        free.push(format!(" {n}"));
        if let Some(ending) = ending {
            free.push(".");
            free.push(ending);
        }
        let path = to.join(free);
        if facts(&path).is_ok() {
            continue;
        }
        match put(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            done => return done.map(|moved| (path, moved)),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn is_package(ending: &OsStr) -> bool {
    const ENDINGS: [&str; 25] = [
        "app",
        "appex",
        "band",
        "bundle",
        "component",
        "download",
        "fcpbundle",
        "framework",
        "imovielibrary",
        "key",
        "logicx",
        "numbers",
        "pages",
        "photoslibrary",
        "pkg",
        "playground",
        "plugin",
        "prefpane",
        "rtfd",
        "saver",
        "sketch",
        "vst3",
        "workflow",
        "xcodeproj",
        "xcworkspace",
    ];
    ENDINGS.iter().any(|e| ending.eq_ignore_ascii_case(e))
}

fn as_written(path: &Path) -> PathBuf {
    let link = fs::symlink_metadata(path).is_ok_and(|facts| facts.is_symlink());
    let whole = path.canonicalize().ok().filter(|_| !link);
    let name = whole.as_deref().and_then(Path::file_name);
    name.map_or_else(|| path.into(), |name| path.with_file_name(name))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Id {
    file: FileId,
    size: u64,
    modified: Option<SystemTime>,
}

impl Id {
    fn of(path: &Path) -> io::Result<Id> {
        let facts = fs::symlink_metadata(path)?;
        Ok(Id {
            file: FileId::of(path)?,
            size: facts.len(),
            modified: facts.modified().ok(),
        })
    }

    fn is_same(&self, other: &Id) -> bool {
        let empty = self.size == 0 && other.size == 0;
        self.file == other.file || (empty && self.modified == other.modified)
    }
}

fn facts(path: &Path) -> io::Result<Facts> {
    let facts = fs::symlink_metadata(path)?;
    let modified = facts.modified().ok();
    let modified = modified.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    Ok(Facts {
        folder: facts.is_dir(),
        size: facts.len(),
        modified: modified.map_or(0, |time| time.as_secs() as i64),
    })
}

fn holds(above: &Path, path: &Path) -> bool {
    let whole = |path: &Path| path.canonicalize().ok();
    match (whole(above), whole(path)) {
        (Some(above), Some(path)) => path.starts_with(above),
        _ => false,
    }
}

fn is_in(file: &Path, to: &Path) -> bool {
    let id = |path: &Path| FileId::of(&path.canonicalize().ok()?).ok();
    let folder = file.parent().and_then(id);
    folder.is_some() && folder == id(to)
}

fn is_same_disk(a: &Path, b: &Path) -> bool {
    match (FileId::of(a), FileId::of(b)) {
        (Ok(a), Ok(b)) => a.is_on_disk_of(b),
        (a, b) => a.is_err() && b.is_err(),
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into()
}

fn selected(folder: &Path, names: Vec<String>) -> Option<Selected> {
    (!names.is_empty()).then(|| Selected {
        folder: folder.to_string_lossy().into(),
        names,
    })
}

fn says(words: String) -> Outcome {
    Outcome {
        words,
        ..Outcome::default()
    }
}

pub fn why(error: &io::Error) -> String {
    let words = match error.kind() {
        ErrorKind::NotFound => tr!("it is not there any more"),
        ErrorKind::PermissionDenied => tr!("there is no permission for it"),
        ErrorKind::AlreadyExists => tr!("the name is taken"),
        ErrorKind::StorageFull => tr!("the disk is full"),
        ErrorKind::DirectoryNotEmpty => tr!("there is something new in it"),
        ErrorKind::ReadOnlyFilesystem => tr!("the disk cannot be written to"),
        _ => {
            let words = error.to_string();
            let end = words.find(" (os error").unwrap_or(words.len());
            return words[..end].into();
        }
    };
    let whole = error.get_ref().map(ToString::to_string);
    match whole.as_deref().and_then(|whole| whole.rsplit_once(": ")) {
        Some((name, _)) => format!("{name}: {words}"),
        None => words.into(),
    }
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "spare_tests.rs"]
mod spare_tests;

#[cfg(test)]
#[path = "rewrite_tests.rs"]
mod rewrite_tests;

#[cfg(test)]
#[path = "sync_tests.rs"]
mod sync_tests;

#[cfg(test)]
#[path = "again_tests.rs"]
mod again_tests;

#[cfg(test)]
#[path = "restore_tests.rs"]
mod restore_tests;
