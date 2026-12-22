//! Does what the user wants done with files: one thing after another, on a
//! thread of its own.
//!
//! Nothing is removed for good but the original of a move to another disk, once
//! its copy is there. What else goes away goes to the Trash, and what was done
//! can be taken back, the last thing first.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use organza_files::Moved;
use oryn_ui::{Choice, Clash, Clashes, Facts, Outcome, Selected, items};

#[path = "past.rs"]
mod past;
#[path = "unfinished.rs"]
pub mod unfinished;

use past::{Past, Step};
use unfinished::Mark;

/// How long work goes on before the window says so, and how often it does then.
const QUIET: Duration = Duration::from_millis(250);
const PACE: Duration = Duration::from_millis(100);
/// How long the end of the program waits for the work to stop.
const PARTING: Duration = Duration::from_secs(3);

/// One thing to do.
#[derive(Debug)]
pub enum Task {
    /// Copy or move files into a folder.
    Put {
        files: Vec<PathBuf>,
        to: PathBuf,
        moves: bool,
    },
    NewFolder {
        folder: PathBuf,
        name: String,
    },
    /// Give files of a folder other names: each old one with its new one.
    Rename {
        folder: PathBuf,
        names: Vec<(String, String)>,
    },
    Trash(Vec<PathBuf>),
    /// Take back the last thing, if it has this number.
    Undo(Option<u64>),
}

/// What there is to tell the window.
#[derive(Debug, PartialEq)]
pub enum News {
    /// What is being done.
    Working(String),
    /// A question. The work waits for [`Worker::settle`].
    Ask(Clashes),
    Done(Outcome),
}

/// The thread and the ways to it.
pub struct Worker {
    tasks: Sender<Task>,
    answers: Sender<Option<Vec<Choice>>>,
    stop: Arc<AtomicBool>,
    /// Hears that the thread has ended.
    ended: Receiver<()>,
}

impl Worker {
    /// Starts the thread. It notes in the folder `notes` where it copies to.
    pub fn start(notes: Option<PathBuf>, tell: impl Fn(News) + Send + 'static) -> Worker {
        let ((tasks, next), (answers, heard)) = (channel(), channel());
        let (end, ended) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut desk = Desk {
            tell: Box::new(tell),
            answers: heard,
            stop: stop.clone(),
            trash: organza_files::trash,
            past: Vec::new(),
            count: 0,
            notes,
        };
        thread::spawn(move || {
            // Lives as long as the thread does.
            let _end: Sender<()> = end;
            for task in next {
                desk.stop.store(false, Ordering::Release);
                let outcome = desk.work(task);
                (desk.tell)(News::Done(outcome));
            }
        });
        Worker {
            tasks,
            answers,
            stop,
            ended,
        }
    }

    pub fn ask(&self, task: Task) {
        // The thread listens for as long as this is here.
        let _ = self.tasks.send(task);
    }

    /// Answers [`News::Ask`].
    pub fn settle(&self, choices: Option<Vec<Choice>>) {
        let _ = self.answers.send(choices);
    }

    /// Ends what is being done. What was done so far stays.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Ends the work and waits until no half of a copy is left on the disk.
    pub fn close(self) {
        let Worker {
            tasks,
            answers,
            stop,
            ended,
        } = self;
        drop((tasks, answers));
        // A thing that waits its turn begins as if nothing had been stopped.
        let end = Instant::now() + PARTING;
        while Instant::now() < end {
            stop.store(true, Ordering::Release);
            match ended.recv_timeout(Duration::from_millis(10)) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => return,
            }
        }
    }
}

struct Desk {
    tell: Box<dyn Fn(News) + Send>,
    answers: Receiver<Option<Vec<Choice>>>,
    stop: Arc<AtomicBool>,
    /// Puts a file in the Trash. The tests have one of their own.
    trash: fn(&Path) -> io::Result<PathBuf>,
    /// What was done, the last thing at the end, and how many things in all.
    past: Vec<Past>,
    count: u64,
    /// Where it notes what it copies.
    notes: Option<PathBuf>,
}

/// How far the work has come.
struct Progress<'a> {
    desk: &'a Desk,
    /// Such as "Copying 3 items to Work".
    words: String,
    /// How much there is to do, and how much of it is done. The unit is a byte
    /// or a file. 0 is for what cannot be counted.
    whole: u64,
    done: u64,
    /// When there may be news again.
    next: Instant,
    percent: Option<u64>,
}

impl Progress<'_> {
    /// Hears how much of the file at hand is done. Returns whether to go on.
    fn at(&mut self, part: u64) -> bool {
        // More may have come since it was counted.
        let percent = (self.done + part) * 100 / self.whole.max(1);
        let percent = percent.min(99);
        if self.percent != Some(percent) && Instant::now() >= self.next {
            self.percent = Some(percent);
            self.next = Instant::now() + PACE;
            let words = match self.whole {
                0 => self.words.clone(),
                _ => format!("{}, {percent}%", self.words),
            };
            (self.desk.tell)(News::Working(words));
        }
        self.goes_on()
    }

    /// How many bytes a file or all files in a folder have.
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

/// How many files something was done with, and what went wrong.
#[derive(Default)]
struct Count {
    done: usize,
    /// How many files there is something to say about, and what about the first of them.
    trouble: usize,
    why: Option<String>,
}

impl Count {
    fn say(&mut self, path: &Path, words: &str) {
        self.trouble += 1;
        let name = format!("{}: ", name_of(path));
        let words = words.strip_prefix(&name).unwrap_or(words);
        self.why.get_or_insert_with(|| format!("{name}{words}"));
    }

    /// Nothing was done with the file at `path`, which was to go to `folder`.
    fn fail(&mut self, path: &Path, folder: Option<&Path>, error: &io::Error) {
        let gone = folder.filter(|folder| facts(path).is_ok() && facts(folder).is_err());
        self.say(gone.unwrap_or(path), &why(error));
    }

    /// The file is in its new place, and all or a part of it in the old one too.
    fn left(&mut self, path: &Path, why: &str) {
        let words = format!("the original could not be removed. {why}");
        self.say(path, &words);
    }

    /// Such as "Copied 2 of 3 items to Work. a.txt: the disk is full".
    fn words(&self, done: &str, to: &str, all: usize) -> String {
        let mut words = if self.done == all {
            format!("{done} {}{to}", items(all))
        } else if self.done == 0 {
            format!("Nothing {}", done.to_lowercase())
        } else {
            format!("{done} {} of {}{to}", self.done, items(all))
        };
        if let Some(why) = &self.why {
            words = format!("{words}. {why}");
            if self.trouble > 1 {
                words = format!("{words}, and {} more", self.trouble - 1);
            }
        }
        words
    }
}

impl Desk {
    fn work(&mut self, task: Task) -> Outcome {
        match task {
            Task::Put { files, to, moves } => self.put(files, &to, moves),
            Task::NewFolder { folder, name } => self.new_folder(&folder, &name),
            Task::Rename { folder, names } => self.rename(&folder, names),
            Task::Trash(files) => self.throw(&files),
            Task::Undo(number) => self.undo(number),
        }
    }

    fn progress(&self, words: String, whole: u64) -> Progress<'_> {
        Progress {
            desk: self,
            words,
            whole,
            done: 0,
            next: Instant::now() + QUIET,
            percent: None,
        }
    }

    /// Notes where a copy goes, until the mark is dropped.
    fn mark(&self, to: &[&Path]) -> Option<Mark> {
        let notes = self.notes.as_deref().filter(|_| !to.is_empty());
        notes.and_then(|notes| Mark::new(notes, to))
    }

    fn put(&mut self, mut files: Vec<PathBuf>, to: &Path, moves: bool) -> Outcome {
        let (doing, did) = if moves {
            ("Moving", "Moved")
        } else {
            ("Copying", "Copied")
        };
        if moves {
            // What is there already stays as it is.
            files.retain(|file| !is_in(file, to));
        }
        let all = files.len();
        if all == 0 {
            return says(format!("Nothing {}", did.to_lowercase()));
        }
        let Some(mut choices) = self.choose(&files, to, moves) else {
            return says(format!("Nothing {}", did.to_lowercase()));
        };
        files.retain(|file| choices.get(file) != Some(&Choice::Skip));
        let chosen = files.len();
        let label = name_of(to);
        let words = format!("{doing} {} to {label}", items(chosen));
        let mut progress = self.progress(words, 0);
        // A move on the same disk writes no bytes.
        let writes = |file: &PathBuf| !moves || !is_same_disk(file, to);
        let mut size = |file| if writes(file) { progress.size(file) } else { 0 };
        let sizes: Vec<u64> = files.iter().map(&mut size).collect();
        progress.whole = sizes.iter().sum();
        let _mark = files.iter().any(writes).then(|| self.mark(&[to]));
        let (mut count, mut steps) = (Count::default(), Vec::new());
        let mut made = Vec::new();
        // Two files of one name may come from two folders. The second does not replace the first.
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
                Err(error) => count.fail(file, Some(to), &error),
            }
            progress.done += size;
        }
        Outcome {
            words: count.words(did, &format!(" to {label}"), chosen),
            undo: self.keep(steps, false),
            made: selected(to, made),
        }
    }

    /// Asks what to do with the files whose names are taken in `to`. None when
    /// the user wants nothing done at all.
    fn choose(
        &self,
        files: &[PathBuf],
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
        if clashes.is_empty() {
            return Some(HashMap::new());
        }
        (self.tell)(News::Ask(Clashes {
            moves,
            from: files[0].parent().map(name_of).unwrap_or_default(),
            to: name_of(to),
            count: files.len(),
            files: clashes,
        }));
        let choices = self.answers.recv().ok().flatten()?;
        Some(asked.into_iter().zip(choices).collect())
    }

    /// Puts one file into the folder `to`.
    fn put_one(
        &self,
        file: &Path,
        to: &Path,
        moves: bool,
        choice: Choice,
        progress: &mut Progress,
    ) -> io::Result<Put> {
        let name = file.file_name().ok_or(ErrorKind::InvalidInput)?;
        let folder = fs::symlink_metadata(file)?.is_dir();
        if folder && holds(file, to) {
            return Err(io::Error::other("a folder cannot go into itself"));
        }
        let mut put = |target: &Path| {
            let told = &mut |bytes| progress.at(bytes);
            if moves {
                organza_files::relocate(file, target, told)
            } else {
                organza_files::copy(file, target, told).map(|()| Moved::Whole)
            }
        };
        let target = to.join(name);
        // The old file with the path that it had, and the one that it has in the Trash.
        let old = if choice == Choice::Replace && facts(&target).is_ok() {
            if holds(&target, file) {
                return Err(io::Error::other("it is in the folder it would replace"));
            }
            let before = as_written(&target);
            Some((before, (self.trash)(&target)?))
        } else {
            None
        };
        let placed = match put(&target) {
            // Also when another program has just made it.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                to_free_name(to, name, folder, &mut put)
            }
            done => done.map(|moved| (target, moved)),
        };
        let (path, moved) = match (placed, &old) {
            (Err(error), Some((before, now))) => {
                return Err(match organza_files::rename(now, before) {
                    Ok(()) => error,
                    Err(_) => io::Error::other(format!(
                        "{}. The file that it was to replace is in the Trash",
                        why(&error)
                    )),
                });
            }
            (placed, _) => placed?,
        };
        if let Moved::Left(error) = moved {
            // There is no way back while the original is in its place.
            let mut left = why(&error);
            if old.is_some() {
                left.push_str(". The file that was replaced is in the Trash");
            }
            return Ok(Put {
                path,
                steps: Vec::new(),
                left: Some(left),
            });
        }
        let old = old.map(|(before, now)| Step::Moved { before, now });
        let new = if moves {
            Step::Moved {
                before: file.into(),
                now: path.clone(),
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

    fn new_folder(&mut self, folder: &Path, name: &str) -> Outcome {
        let path = folder.join(name);
        match fs::create_dir(&path) {
            Ok(()) => Outcome {
                words: format!("Made the folder {name}"),
                undo: self.keep(vec![Step::Folder(path)], false),
                made: selected(folder, vec![name.into()]),
            },
            Err(error) => says(format!("Cannot make {name}: {}", why(&error))),
        }
    }

    /// Gives all files their names, or none of them.
    fn rename(&mut self, folder: &Path, names: Vec<(String, String)>) -> Outcome {
        let all = names.len();
        let mut progress = self.progress(format!("Renaming {}", items(all)), all as u64);
        let mut steps = Vec::new();
        match rename_all(folder, &names, &mut steps, &mut progress) {
            Ok(()) => Outcome {
                words: match &names[..] {
                    [(old, new)] => format!("Renamed {old} to {new}"),
                    _ => format!("Renamed {}", items(all)),
                },
                undo: self.keep(steps, true),
                made: selected(folder, names.into_iter().map(|(_, new)| new).collect()),
            },
            Err((name, error)) => {
                let mut left = Vec::new();
                while let Some(step) = steps.pop() {
                    if let Step::Moved { before, now } = &step
                        && organza_files::rename(now, before).is_err()
                    {
                        left.push(step);
                    }
                }
                left.reverse();
                let mut words = "Nothing renamed".to_string();
                if !left.is_empty() {
                    words = format!("{} kept a new name", items(left.len()));
                }
                if error.kind() != ErrorKind::Interrupted {
                    words = format!("{words}. {name}: {}", why(&error));
                }
                Outcome {
                    words,
                    undo: self.keep(left, true),
                    made: None,
                }
            }
        }
    }

    fn throw(&mut self, files: &[PathBuf]) -> Outcome {
        let words = format!("Moving {} to the Trash", items(files.len()));
        let mut progress = self.progress(words, files.len() as u64);
        let (mut count, mut steps) = (Count::default(), Vec::new());
        for file in files {
            if !progress.at(0) {
                break;
            }
            match (self.trash)(file) {
                Ok(now) => {
                    count.done += 1;
                    steps.push(Step::Moved {
                        before: file.clone(),
                        now,
                    });
                }
                Err(error) => count.fail(file, None, &error),
            }
            progress.done += 1;
        }
        Outcome {
            words: count.words("Moved", " to the Trash", files.len()),
            undo: self.keep(steps, false),
            made: None,
        }
    }
}

/// A file that was put into a folder.
struct Put {
    path: PathBuf,
    /// What takes it back.
    steps: Vec<Step>,
    /// Why the original of a move is still there.
    left: Option<String>,
}

/// Gives files other names in an order in which each name is free when its turn
/// comes. An error comes with the old name of its file.
fn rename_all(
    folder: &Path,
    names: &[(String, String)],
    steps: &mut Vec<Step>,
    progress: &mut Progress,
) -> Result<(), (String, io::Error)> {
    // Most disks take "a" and "A" for one name.
    let owners = names.iter().enumerate();
    let owners: HashMap<String, usize> = owners
        .map(|(i, (old, _))| (old.to_lowercase(), i))
        .collect();
    let mut started = HashSet::new();
    for first in 0..names.len() {
        // The file that has the name goes before the one that wants it.
        let (mut chain, mut next) = (Vec::new(), Some(first));
        while let Some(i) = next.filter(|&i| started.insert(i)) {
            chain.push(i);
            let owner = owners.get(&names[i].1.to_lowercase()).copied();
            next = owner.filter(|&owner| owner != i);
        }
        // Names that go in a circle need one file to step aside.
        let circle = chain.len() > 1 && next == chain.first().copied();
        let mut aside = None;
        let mut give = |old: &Path, new: PathBuf| {
            organza_files::rename(old, &new)?;
            steps.push(Step::Moved {
                before: old.into(),
                now: new,
            });
            io::Result::Ok(())
        };
        if circle {
            let (old, name) = (folder.join(&names[first].0), &names[first].0);
            let away = folder.join(format!(".rename-{}.part", std::process::id()));
            give(&old, away.clone()).map_err(|error| (name.clone(), error))?;
            aside = Some(away);
        }
        for &i in chain.iter().rev() {
            let (old, new) = &names[i];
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

/// Has `put` put a file under the first free name of "a 2.txt", "a 3.txt" and so on.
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

/// Whether a folder with this ending opens as a file does. It would not with another one.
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

/// The path with the name as the disk has it, which may differ in its capital letters.
fn as_written(path: &Path) -> PathBuf {
    let link = fs::symlink_metadata(path).is_ok_and(|facts| facts.is_symlink());
    let whole = path.canonicalize().ok().filter(|_| !link);
    let name = whole.as_deref().and_then(Path::file_name);
    name.map_or_else(|| path.into(), |name| path.with_file_name(name))
}

/// What tells a file from another one that has its name later.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Id {
    number: (u64, u64),
    size: u64,
    modified: (i64, i64),
}

impl Id {
    fn of(path: &Path) -> io::Result<Id> {
        let facts = fs::symlink_metadata(path)?;
        Ok(Id {
            number: (facts.dev(), facts.ino()),
            size: facts.len(),
            modified: (facts.mtime(), facts.mtime_nsec()),
        })
    }

    /// Whether it is the same file, which may have changed. Some disks give a
    /// file with nothing in it another number each time.
    fn is_same(&self, other: &Id) -> bool {
        let empty = self.size == 0 && other.size == 0;
        self.number == other.number || (empty && self.modified == other.modified)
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

/// Whether the folder `above` is `path` or has it somewhere in it.
fn holds(above: &Path, path: &Path) -> bool {
    let whole = |path: &Path| path.canonicalize().ok();
    match (whole(above), whole(path)) {
        (Some(above), Some(path)) => path.starts_with(above),
        _ => false,
    }
}

/// Whether the file is right in the folder `to`, whatever its path.
fn is_in(file: &Path, to: &Path) -> bool {
    let id = |path: &Path| fs::metadata(path).map(|facts| (facts.dev(), facts.ino()));
    let folder = file.parent().and_then(|folder| id(folder).ok());
    folder.is_some() && folder == id(to).ok()
}

fn is_same_disk(a: &Path, b: &Path) -> bool {
    let disk = |path: &Path| fs::symlink_metadata(path).map(|facts| facts.dev()).ok();
    disk(a) == disk(b)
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

/// An outcome that changed nothing.
fn says(words: String) -> Outcome {
    Outcome {
        words,
        ..Outcome::default()
    }
}

/// An error in words for people. That of a file in a folder starts with its name.
fn why(error: &io::Error) -> String {
    let words = match error.kind() {
        ErrorKind::NotFound => "it is not there any more",
        ErrorKind::PermissionDenied => "there is no permission for it",
        ErrorKind::AlreadyExists => "the name is taken",
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::DirectoryNotEmpty => "there is something new in it",
        ErrorKind::ReadOnlyFilesystem => "the disk cannot be written to",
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
