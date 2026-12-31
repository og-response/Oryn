use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use unicode_normalization::UnicodeNormalization;

use super::program::{program, quiet};
use crate::family::Family;

const LONGEST: Duration = Duration::from_secs(10);
const LOOK_AT_STOP: Duration = Duration::from_millis(25);
const LONGEST_RECORD: u64 = 64 * 1024;
const GIT: &str = ".git";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    New,
    Added,
    Changed,
    Deleted,
    Conflict,
}

impl Mark {
    fn with(self, other: Mark) -> Mark {
        match (self, other) {
            (one, two) if one == two => one,
            (Mark::Conflict, _) | (_, Mark::Conflict) => Mark::Conflict,
            _ => Mark::Changed,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderState {
    pub branch: String,
    pub detached: bool,
    pub ahead: u32,
    pub behind: u32,
    pub marks: HashMap<String, Mark>,
    pub all_new: bool,
}

impl FolderState {
    pub fn with_both_spellings(mut self) -> FolderState {
        let names = self.marks.iter().filter(|(name, _)| !name.is_ascii());
        let names = names.map(|(name, mark)| (name.nfd().collect::<String>(), *mark));
        let names: Vec<_> = names.collect();
        self.marks.extend(names);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub top: PathBuf,
    pub git: PathBuf,
}

impl Repository {
    pub fn of(folder: &Path) -> Option<Repository> {
        let folder = folder.canonicalize().ok()?;
        let inside = Component::Normal(GIT.as_ref());
        if folder.components().any(|part| part == inside) {
            return None;
        }
        folder.ancestors().find_map(|top| {
            let git = git_folder(top)?;
            Some(Repository {
                top: top.into(),
                git,
            })
        })
    }

    pub fn state(&self, folder: &Path, stop: &AtomicBool) -> Option<FolderState> {
        let folder = folder.canonicalize().ok()?;
        let below = folder.strip_prefix(&self.top).ok()?;
        let mut reader = Reader::new(below)?;
        let program = program()?;
        let until = Instant::now() + LONGEST;
        let filters = own_filters(program, &folder, until, stop)?;
        let mut command = quiet(program, &folder);
        for name in &filters {
            for (part, value) in [("clean", ""), ("process", ""), ("required", "false")] {
                command.args(["-c", &format!("filter.{name}.{part}={value}")]);
            }
        }
        command.args([
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=normal",
            "--ignore-submodules=dirty",
            "--no-renames",
            "--",
            ".",
        ]);
        let code = read(command, until, stop, |record| reader.take(record))?;
        (code == 0).then_some(reader.state)
    }
}

fn git_folder(top: &Path) -> Option<PathBuf> {
    const LONGEST_LINK: u64 = 16 * 1024;
    let git = top.join(GIT);
    let facts = git.metadata().ok()?;
    if facts.is_dir() {
        return git.join("HEAD").exists().then_some(git);
    }
    if !facts.is_file() || facts.len() > LONGEST_LINK {
        return None;
    }
    let link = std::fs::read_to_string(git).ok()?;
    let there = top.join(link.strip_prefix("gitdir:")?.trim());
    there.join("HEAD").exists().then_some(there)
}

fn own_filters(
    program: &Path,
    folder: &Path,
    until: Instant,
    stop: &AtomicBool,
) -> Option<Vec<String>> {
    let mut command = quiet(program, folder);
    command.args(["config", "--show-scope", "--name-only", "-z"]);
    command.args(["--get-regexp", r"^filter\."]);
    let (mut own, mut names, mut odd) = (false, Vec::new(), false);
    let mut is_scope = true;
    let code = read(command, until, stop, |record| {
        is_scope = !is_scope;
        if !is_scope {
            own = matches!(record, "local" | "worktree");
        } else if own {
            let name = record.strip_prefix("filter.");
            let name = name.and_then(|name| Some(name.rsplit_once('.')?.0));
            odd |= name.is_none_or(|name| name.contains(['=', '\n', '\u{fffd}']));
            names.extend(name.map(String::from));
        }
    })?;
    const NONE_FOUND: i32 = 1;
    if odd || !matches!(code, 0 | NONE_FOUND) {
        return None;
    }
    names.sort_unstable();
    names.dedup();
    Some(names)
}

fn read(
    mut command: Command,
    until: Instant,
    stop: &AtomicBool,
    mut take: impl FnMut(&str),
) -> Option<i32> {
    let mut family = Family::spawn(&mut command).ok()?;
    let out = family.child.stdout.take()?;
    let family = Mutex::new(family);
    let kill = || {
        let mut family = family.lock().unwrap_or_else(PoisonError::into_inner);
        family.kill();
    };
    let (done, wait) = channel::<()>();
    let whole = thread::scope(|scope| {
        let guard = scope.spawn(|| {
            let wait = wait;
            loop {
                match wait.recv_timeout(LOOK_AT_STOP) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => return true,
                }
                if stop.load(Ordering::Relaxed) || Instant::now() > until {
                    kill();
                    return false;
                }
            }
        });
        let read = records(BufReader::new(out), &mut take);
        if read.is_none() {
            kill();
        }
        drop(done);
        guard.join().unwrap_or(false) && read.is_some()
    });
    let family = family.into_inner();
    let mut family = family.unwrap_or_else(PoisonError::into_inner);
    let status = family.child.wait().ok()?;
    status.code().filter(|_| whole)
}

fn records(mut out: impl BufRead, take: &mut impl FnMut(&str)) -> Option<()> {
    let mut record = Vec::new();
    loop {
        record.clear();
        let read = out
            .by_ref()
            .take(LONGEST_RECORD)
            .read_until(0, &mut record)
            .ok()?;
        if read == 0 {
            return Some(());
        }
        record.pop_if(|last| *last == 0)?;
        take(&String::from_utf8_lossy(&record));
    }
}

struct Reader {
    below: String,
    state: FolderState,
}

impl Reader {
    fn new(below: &Path) -> Option<Reader> {
        let mut path = String::new();
        for part in below {
            path.push_str(part.to_str()?);
            path.push('/');
        }
        Some(Reader {
            below: path.nfc().collect(),
            state: FolderState::default(),
        })
    }

    fn take(&mut self, record: &str) {
        let Some((kind, rest)) = record.split_once(' ') else {
            return;
        };
        let after = |count: usize| rest.splitn(count + 1, ' ').nth(count);
        match kind {
            "#" => self.head(rest),
            "?" => self.mark(rest, Mark::New),
            "1" => {
                if let Some(path) = after(7) {
                    self.mark(path, mark_of(rest));
                }
            }
            "u" => {
                if let Some(path) = after(9) {
                    self.mark(path, Mark::Conflict);
                }
            }
            _ => {}
        }
    }

    fn head(&mut self, head: &str) {
        const SHORT: usize = 7;
        let state = &mut self.state;
        let Some((name, value)) = head.split_once(' ') else {
            return;
        };
        match name {
            "branch.oid" => state.branch = value.chars().take(SHORT).collect(),
            "branch.head" if value == "(detached)" => state.detached = true,
            "branch.head" => state.branch = value.into(),
            "branch.ab" => {
                let mut counts = value.split(' ').map(|count| {
                    let count = count.trim_start_matches(['+', '-']);
                    count.parse().unwrap_or(0)
                });
                state.ahead = counts.next().unwrap_or(0);
                state.behind = counts.next().unwrap_or(0);
            }
            _ => {}
        }
    }

    fn mark(&mut self, path: &str, mark: Mark) {
        let path: String = path.nfc().collect();
        let Some(rest) = path.strip_prefix(&self.below) else {
            self.state.all_new |=
                mark == Mark::New && path.ends_with('/') && self.below.starts_with(&path);
            return;
        };
        let (name, mark) = match rest.split_once('/') {
            None => (rest, mark),
            Some((name, "")) => (name, mark),
            Some((name, _)) if mark == Mark::Conflict => (name, mark),
            Some((name, _)) => (name, Mark::Changed),
        };
        if name.is_empty() {
            self.state.all_new |= mark == Mark::New;
            return;
        }
        let marks = &mut self.state.marks;
        match marks.get_mut(name) {
            Some(known) => *known = known.with(mark),
            None => {
                marks.insert(name.into(), mark);
            }
        }
    }
}

fn mark_of(states: &str) -> Mark {
    let mut states = states.chars();
    match (states.next(), states.next()) {
        (_, Some('D')) => Mark::Deleted,
        (Some('D'), _) => Mark::Deleted,
        (Some('A'), _) => Mark::Added,
        _ => Mark::Changed,
    }
}

#[cfg(test)]
#[path = "folder/tests.rs"]
mod tests;
