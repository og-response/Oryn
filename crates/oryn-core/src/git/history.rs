use std::collections::HashMap;
use std::io::BufRead;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::ask::{records, Look};
use super::diff::Diff;
use super::folder::Repository;
use super::work::Trouble;

const LONGEST: Duration = Duration::from_secs(60);
const MOST_COMMITS: usize = 1_000;
const MOST_LINES: usize = 10_000;
const LONGEST_LINE: usize = 1_000;
const LONGEST_READ: u64 = 1024 * 1024;
const START: char = '\u{1e}';
const BETWEEN: char = '\u{1f}';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub author: String,
    pub time: i64,
    pub subject: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub commits: Vec<Commit>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub commit: usize,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    pub commits: Vec<Commit>,
    pub lines: Vec<Written>,
    pub more: bool,
}

impl Commit {
    pub fn is_none_yet(&self) -> bool {
        self.id.bytes().all(|digit| digit == b'0')
    }
}

impl Repository {
    pub fn path_of(&self, file: &Path) -> Option<String> {
        let folder = file.parent()?.canonicalize().ok()?;
        let below = folder.strip_prefix(&self.top).ok()?;
        let mut parts = Vec::new();
        for part in below.iter().chain(file.file_name()) {
            parts.push(part.to_str()?);
        }
        Some(parts.join("/"))
    }

    pub fn history(&self, path: &str, stop: &AtomicBool) -> Result<History, Trouble> {
        let look = Look::within(LONGEST, &self.top, stop).ok_or(Trouble::Unread)?;
        let mut command = look.command();
        command.args(["log", "-z", "--follow", "--name-only", "--no-color"]);
        command.args(["--no-show-signature", "--no-ext-diff", "--no-textconv"]);
        command.arg(format!("--max-count={}", MOST_COMMITS + 1));
        command.arg("--format=%x1e%H%x1f%an%x1f%at%x1f%s%x1f");
        command.args(["--", path]);
        let mut commits = Vec::new();
        let code = look.read(command, |out| {
            records(out, &mut |record| take(&mut commits, record))
        });
        let more = commits.len() > MOST_COMMITS || code.is_none() && !commits.is_empty();
        commits.truncate(MOST_COMMITS);
        match code {
            Some(0) => Ok(History { commits, more }),
            None if more => Ok(History { commits, more }),
            Some(_) if self.is_unborn(stop) => Ok(History::default()),
            _ => Err(Trouble::Unread),
        }
    }

    fn is_unborn(&self, stop: &AtomicBool) -> bool {
        let look = Look::within(LONGEST, &self.top, stop);
        look.is_some_and(|look| {
            let mut command = look.command();
            command.args(["rev-parse", "-q", "--verify", "HEAD"]);
            look.read(command, |out| {
                std::io::copy(out, &mut std::io::sink()).ok()?;
                Some(())
            }) == Some(1)
        })
    }

    pub fn change_in(&self, commit: &Commit, stop: &AtomicBool) -> Result<Diff, Trouble> {
        let id = &commit.id[..];
        if id.is_empty() || !id.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return Err(Trouble::Unread);
        }
        let args = [
            "show",
            "--no-show-signature",
            "--diff-merges=first-parent",
            "--format=",
            id,
        ];
        self.changed(&args, &[&commit.path], stop)
    }

    pub fn lines(&self, path: &str, stop: &AtomicBool) -> Result<Lines, Trouble> {
        let look = Look::within(LONGEST, &self.top, stop).ok_or(Trouble::Unread)?;
        let mut command = look.command();
        command.args(["-c", "blame.ignoreRevsFile=", "blame", "--porcelain"]);
        command.args(["--no-textconv", &format!("-L1,{}", MOST_LINES + 1)]);
        command.args(["--", path]);
        let mut reader = Reader::default();
        let code = look.read(command, |out| reader.read(out));
        if code != Some(0) {
            return Err(Trouble::Unread);
        }
        let mut lines = reader.lines;
        lines.more = lines.lines.len() > MOST_LINES;
        lines.lines.truncate(MOST_LINES);
        Ok(lines)
    }
}

fn take(commits: &mut Vec<Commit>, record: &str) {
    let record = record.trim_start_matches('\n');
    let Some(record) = record.strip_prefix(START) else {
        return name(commits, record);
    };
    let mut parts = record.splitn(5, BETWEEN);
    let mut part = || parts.next().unwrap_or_default().to_string();
    let commit = Commit {
        id: part(),
        author: part(),
        time: part().parse().unwrap_or(0),
        subject: part(),
        path: String::new(),
    };
    let rest = part();
    commits.push(commit);
    name(commits, rest.trim_start_matches('\n'));
}

fn name(commits: &mut [Commit], path: &str) {
    if let Some(commit) = commits.last_mut().filter(|commit| commit.path.is_empty()) {
        commit.path = path.into();
    }
}

#[derive(Default)]
struct Reader {
    lines: Lines,
    known: HashMap<String, usize>,
    now: usize,
}

impl Reader {
    fn read(&mut self, out: &mut impl BufRead) -> Option<()> {
        use std::io::Read;
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = out.by_ref().take(LONGEST_READ).read_until(b'\n', &mut line);
            if read.ok()? == 0 {
                return Some(());
            }
            line.pop_if(|last| *last == b'\n')?;
            self.take(&String::from_utf8_lossy(&line));
        }
    }

    fn take(&mut self, line: &str) {
        if let Some(text) = line.strip_prefix('\t') {
            let text = text.trim_end_matches('\r');
            return self.lines.lines.push(Written {
                commit: self.now,
                text: text.chars().take(LONGEST_LINE).collect(),
            });
        }
        let (name, value) = line.split_once(' ').unwrap_or((line, ""));
        if name.len() >= 40 {
            let commits = &mut self.lines.commits;
            self.now = *self.known.entry(name.into()).or_insert_with(|| {
                commits.push(Commit {
                    id: name.into(),
                    ..Commit::default()
                });
                commits.len() - 1
            });
            return;
        }
        let Some(commit) = self.lines.commits.get_mut(self.now) else {
            return;
        };
        match name {
            "author" => commit.author = value.into(),
            "author-time" => commit.time = value.parse().unwrap_or(0),
            "summary" => commit.subject = value.into(),
            "filename" => commit.path = value.into(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::diff::Kind;
    use super::super::room::Room;
    use super::*;

    static GO: AtomicBool = AtomicBool::new(false);

    fn of(room: &Room) -> Repository {
        Repository::of(room.folder.path()).expect("a repository")
    }

    fn moved() -> Room {
        let room = Room::new();
        room.put("old name", "one\n");
        room.git(&["add", "-A"]);
        room.git(&["commit", "-q", "-m", "First: я"]);
        room.git(&["mv", "old name", "[new]"]);
        room.put("n", "other\n");
        room.git(&["add", "-A"]);
        room.git(&["commit", "-q", "-m", "Move"]);
        room.put("[new]", "one\ntwo\n");
        room.git(&["commit", "-q", "-a", "-m", "Second"]);
        room
    }

    #[test]
    fn a_file_is_followed_to_its_old_name() {
        let room = moved();
        let history = of(&room).history("[new]", &GO).unwrap();
        let commits = history.commits.iter();
        let all: Vec<_> = commits.map(|c| (&c.subject[..], &c.path[..])).collect();
        let right = [
            ("Second", "[new]"),
            ("Move", "[new]"),
            ("First: я", "old name"),
        ];
        assert_eq!(all, right);
        assert!(!history.more);
        let first = &history.commits[2];
        assert_eq!((&first.author[..], first.id.len()), ("A", 40));
        assert!(first.time > 1_700_000_000 && !first.is_none_yet());
        let diff = of(&room).change_in(&history.commits[0], &GO).unwrap();
        let added: Vec<_> = diff
            .lines
            .iter()
            .filter(|l| l.kind == Kind::Added)
            .collect();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].text, "two");
        assert!(!of(&room).change_in(first, &GO).unwrap().lines.is_empty());
        assert_eq!(
            of(&room).change_in(&Commit::default(), &GO),
            Err(Trouble::Unread)
        );
    }

    #[test]
    fn each_line_has_the_commit_that_wrote_it() {
        let room = moved();
        room.put("[new]", "one\ntwo\n\tthree\r\n");
        let lines = of(&room).lines("[new]", &GO).unwrap();
        let of_line = |index: usize| &lines.commits[lines.lines[index].commit];
        assert_eq!(of_line(0).subject, "First: я");
        assert_eq!(of_line(0).path, "old name");
        assert_eq!(of_line(1).subject, "Second");
        assert!(of_line(2).is_none_yet());
        assert_eq!(lines.lines[2].text, "\tthree");
        assert!(!lines.more);
    }

    #[test]
    fn a_file_that_git_does_not_know_has_no_history() {
        let room = moved();
        room.put("new", "a\n");
        assert_eq!(of(&room).history("new", &GO), Ok(History::default()));
        assert_eq!(of(&room).lines("new", &GO), Err(Trouble::Unread));
        let stopped = AtomicBool::new(true);
        assert_eq!(of(&room).history("[new]", &stopped), Err(Trouble::Unread));
    }

    #[test]
    fn a_path_is_told_from_the_top_of_the_repository() {
        let room = Room::new();
        room.put("one/two/a", "");
        let path = |name| of(&room).path_of(&room.path(name));
        assert_eq!(path("one/two/a").as_deref(), Some("one/two/a"));
        assert_eq!(path("a").as_deref(), Some("a"));
        assert_eq!(path("none/a"), None);
    }
}
