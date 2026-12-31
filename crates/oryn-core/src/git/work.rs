use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::ask::{lines, records, Look};
use super::folder::{Head, Mark, Repository};
use super::program::{acting, program, quiet};
use crate::family::Family;

const MOST_FILES: usize = 10_000;
const MOST_BRANCHES: usize = 1_000;
const MOST_SAID: u64 = 64 * 1024;
const LOOK_AT_END: Duration = Duration::from_millis(15);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoGit,
    Stopped,
    Unread,
    NoRemote,
    Said(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub staged: Option<Mark>,
    pub unstaged: Option<Mark>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub head: Head,
    pub branches: Vec<String>,
    pub files: Vec<Change>,
    pub left_out: usize,
    pub more: bool,
}

impl Repository {
    pub fn changes(&self, stop: &AtomicBool) -> Result<Changes, Trouble> {
        let unread = || self.why(stop);
        let look = Look::new(&self.top, stop).ok_or_else(unread)?;
        let mut command = look.command();
        command.args(["status", "--porcelain=v2", "--branch", "-z"]);
        command.args(["--untracked-files=normal", "--ignore-submodules=dirty"]);
        command.arg("--no-renames");
        let mut all = Changes::default();
        let code = look.read(command, |out| records(out, &mut |record| all.take(record)));
        if code != Some(0) {
            return Err(unread());
        }
        let mut command = look.command();
        command.args(["for-each-ref", "--sort=-committerdate"]);
        command.arg(format!("--count={MOST_BRANCHES}"));
        command.args(["--format=%(refname)", "refs/heads"]);
        let code = look.read(command, |out| {
            lines(out, &mut |name| {
                let name = name.strip_prefix("refs/heads/");
                all.branches.extend(name.map(String::from));
            })
        });
        match code {
            Some(0) => Ok(all),
            _ => Err(unread()),
        }
    }

    fn why(&self, stop: &AtomicBool) -> Trouble {
        if stop.load(Ordering::Relaxed) {
            return Trouble::Stopped;
        }
        let Some(program) = program() else {
            return Trouble::NoGit;
        };
        let mut command = quiet(program, &self.top);
        command.args(["rev-parse", "--git-dir"]);
        say(command, b"", Some(stop))
            .err()
            .unwrap_or(Trouble::Unread)
    }

    pub fn stage(&self, paths: &[String]) -> Result<(), Trouble> {
        self.with_paths(&["add", "-A"], paths)
    }

    pub fn unstage(&self, paths: &[String]) -> Result<(), Trouble> {
        self.with_paths(&["reset", "-q"], paths)
    }

    pub fn discard(&self, path: &str) -> Result<(), Trouble> {
        self.with_paths(&["checkout", "-q"], &[path.to_string()])
    }

    fn with_paths(&self, args: &[&str], paths: &[String]) -> Result<(), Trouble> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut command = self.command()?;
        command.args(args);
        command.args(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        say(command, paths.join("\0").as_bytes(), None).map(drop)
    }

    pub fn commit(&self, message: &str) -> Result<(), Trouble> {
        let mut command = self.command()?;
        command.args(["commit", "-q", "--cleanup=whitespace", "-F", "-"]);
        say(command, message.as_bytes(), None).map(drop)
    }

    pub fn switch(&self, branch: &str, create: bool) -> Result<(), Trouble> {
        let mut command = self.command()?;
        command.args(["switch", "-q"]);
        match create {
            true => command.args(["-c", branch]),
            false => command.args(["--no-guess", branch]),
        };
        say(command, b"", None).map(drop)
    }

    pub fn pull(&self, stop: &AtomicBool) -> Result<(), Trouble> {
        let mut fetch = self.command()?;
        fetch.args(["fetch", "-q"]);
        say(fetch, b"", Some(stop))?;
        let mut merge = self.command()?;
        merge.args(["merge", "-q", "--ff-only", "@{upstream}"]);
        say(merge, b"", None).map(drop)
    }

    pub fn push(&self, upstream: bool, stop: &AtomicBool) -> Result<(), Trouble> {
        let mut push = self.command()?;
        push.args(["push", "-q"]);
        if !upstream {
            let remote = self.remote(stop)?;
            push.args(["-u", &remote, "HEAD"]);
        }
        say(push, b"", Some(stop)).map(drop)
    }

    fn remote(&self, stop: &AtomicBool) -> Result<String, Trouble> {
        let mut command = self.command()?;
        command.arg("remote");
        let said = say(command, b"", Some(stop))?;
        let names: Vec<_> = said.lines().collect();
        let name = match names[..] {
            [only] => Some(only),
            _ => names.into_iter().find(|name| *name == "origin"),
        };
        name.map(String::from).ok_or(Trouble::NoRemote)
    }

    fn command(&self) -> Result<Command, Trouble> {
        Ok(acting(program().ok_or(Trouble::NoGit)?, &self.top))
    }
}

impl Changes {
    fn take(&mut self, record: &str) {
        let Some((kind, rest)) = record.split_once(' ') else {
            return;
        };
        let after = |count: usize| rest.splitn(count + 1, ' ').nth(count);
        let both = |mark| (mark, mark);
        let (path, (staged, unstaged)) = match kind {
            "#" => return self.head.take(rest),
            "?" => (Some(rest), (None, Some(Mark::New))),
            "1" => (after(7), marks(rest)),
            "u" => (after(9), both(Some(Mark::Conflict))),
            _ => return,
        };
        let Some(path) = path else { return };
        if path.contains('\u{fffd}') {
            self.left_out += 1;
        } else if self.files.len() == MOST_FILES {
            self.more = true;
        } else {
            self.files.push(Change {
                path: path.into(),
                staged,
                unstaged,
            });
        }
    }
}

fn marks(states: &str) -> (Option<Mark>, Option<Mark>) {
    let mut marks = states.chars().map(|state| match state {
        '.' => None,
        'A' => Some(Mark::Added),
        'D' => Some(Mark::Deleted),
        _ => Some(Mark::Changed),
    });
    (marks.next().flatten(), marks.next().flatten())
}

fn say(mut command: Command, input: &[u8], stop: Option<&AtomicBool>) -> Result<String, Trouble> {
    let failed =
        |error: io::Error| Trouble::Said(crate::plain_error::plain_error(&error.to_string()));
    let (status, mut said) = run(&mut command, input, stop).map_err(failed)?;
    let status = status.ok_or(Trouble::Stopped)?;
    let mut words = Vec::new();
    let start = said.seek(SeekFrom::Start(0));
    let read = start.and_then(|_| said.take(MOST_SAID).read_to_end(&mut words));
    read.map_err(failed)?;
    let words = String::from_utf8_lossy(&words);
    match status.success() {
        true => Ok(words.into()),
        false if words.trim().is_empty() => Err(Trouble::Unread),
        false => Err(Trouble::Said(words.trim().into())),
    }
}

fn run(
    command: &mut Command,
    input: &[u8],
    stop: Option<&AtomicBool>,
) -> io::Result<(Option<ExitStatus>, File)> {
    let said = tempfile::tempfile()?;
    if !input.is_empty() {
        let mut given = tempfile::tempfile()?;
        given.write_all(input)?;
        given.seek(SeekFrom::Start(0))?;
        command.stdin(Stdio::from(given));
    }
    command.stdout(Stdio::from(said.try_clone()?));
    command.stderr(Stdio::from(said.try_clone()?));
    let mut family = Family::spawn(command)?;
    loop {
        if let Some(status) = family.child.try_wait()? {
            return Ok((Some(status), said));
        }
        if stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            family.kill();
            family.child.wait()?;
            return Ok((None, said));
        }
        thread::sleep(LOOK_AT_END);
    }
}

#[cfg(test)]
#[path = "work/tests.rs"]
mod tests;
