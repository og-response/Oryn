use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::program::{program, quiet};
use crate::family::Family;

const LONGEST: Duration = Duration::from_secs(10);
const LOOK_AT_STOP: Duration = Duration::from_millis(25);
const LONGEST_RECORD: u64 = 64 * 1024;

pub(super) type Out = BufReader<ChildStdout>;

pub(super) struct Look<'a> {
    program: &'static Path,
    folder: PathBuf,
    filters: Vec<String>,
    until: Instant,
    stop: &'a AtomicBool,
}

impl<'a> Look<'a> {
    pub fn new(folder: &Path, stop: &'a AtomicBool) -> Option<Look<'a>> {
        Look::within(LONGEST, folder, stop)
    }

    pub fn within(time: Duration, folder: &Path, stop: &'a AtomicBool) -> Option<Look<'a>> {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let program = program()?;
        let until = Instant::now() + time;
        Some(Look {
            program,
            folder: folder.into(),
            filters: own_filters(program, folder, until, stop)?,
            until,
            stop,
        })
    }

    pub fn command(&self) -> Command {
        let mut command = quiet(self.program, &self.folder);
        for name in &self.filters {
            for (part, value) in [("clean", ""), ("process", ""), ("required", "false")] {
                command.args(["-c", &format!("filter.{name}.{part}={value}")]);
            }
        }
        command
    }

    pub fn read(&self, command: Command, take: impl FnOnce(&mut Out) -> Option<()>) -> Option<i32> {
        read(command, self.until, self.stop, take)
    }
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
    let mut take = |record: &str| {
        is_scope = !is_scope;
        if !is_scope {
            own = matches!(record, "local" | "worktree");
        } else if own {
            let name = record.strip_prefix("filter.");
            let name = name.and_then(|name| Some(name.rsplit_once('.')?.0));
            odd |= name.is_none_or(|name| name.contains(['=', '\n', '\u{fffd}']));
            names.extend(name.map(String::from));
        }
    };
    let code = read(command, until, stop, |out| records(out, &mut take))?;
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
    take: impl FnOnce(&mut Out) -> Option<()>,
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
        let read = take(&mut BufReader::new(out));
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

pub(super) fn lines(out: &mut impl BufRead, take: &mut impl FnMut(&str)) -> Option<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = out
            .by_ref()
            .take(LONGEST_RECORD)
            .read_until(b'\n', &mut line);
        if read.ok()? == 0 {
            return Some(());
        }
        line.pop_if(|last| *last == b'\n')?;
        take(&String::from_utf8_lossy(&line));
    }
}

pub(super) fn records(mut out: impl BufRead, take: &mut impl FnMut(&str)) -> Option<()> {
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

#[cfg(test)]
mod tests {
    use super::super::room::Room;
    use super::*;

    #[test]
    fn a_look_ends_when_it_is_stopped() {
        let room = Room::new();
        let folder = room.path("");
        let begun = Instant::now();
        let mut command = quiet(program().unwrap(), &folder);
        command
            .args(["cat-file", "--batch"])
            .stdin(std::process::Stdio::piped());
        let until = Instant::now() + LONGEST;
        let stop = AtomicBool::new(true);
        assert_eq!(
            read(command, until, &stop, |out| records(out, &mut |_| {})),
            None
        );
        assert!(begun.elapsed() < LONGEST);
    }

    #[test]
    fn a_record_without_an_end_is_not_taken() {
        let mut taken = Vec::new();
        let mut take = |record: &str| taken.push(record.to_string());
        assert_eq!(records(&b"a\0b\0"[..], &mut take), Some(()));
        assert_eq!(records(&b"c\0d"[..], &mut take), None);
        let long = vec![b'x'; LONGEST_RECORD as usize + 1];
        assert_eq!(records(&long[..], &mut take), None);
        assert_eq!(taken, ["a", "b", "c"]);
    }

    #[test]
    fn a_look_ends_at_a_record_that_is_too_long() {
        let room = Room::new();
        room.put("long", &"x".repeat(200_000));
        room.commit();
        let mut command = quiet(program().unwrap(), &room.path(""));
        command.args(["cat-file", "blob", "HEAD:long"]);
        let until = Instant::now() + LONGEST;
        let read = read(command, until, &AtomicBool::new(false), |out| {
            records(out, &mut |_| {})
        });
        assert_eq!(read, None);
    }
}
