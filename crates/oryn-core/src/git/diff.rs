use std::fs::File;
use std::io::{BufRead, Read};
use std::sync::atomic::AtomicBool;

use super::ask::Look;
use super::folder::Repository;
use super::work::Trouble;

const MOST_LINES: usize = 5_000;
const LONGEST_LINE: usize = 1_000;
const MOST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Part,
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub lines: Vec<Line>,
    pub binary: bool,
    pub more: bool,
}

impl Repository {
    pub fn diff(&self, path: &str, first: bool, stop: &AtomicBool) -> Result<Diff, Trouble> {
        let what = if first { "--cached" } else { "HEAD" };
        self.changed(&["diff", "--no-renames", what], &[path], stop)
    }

    pub(super) fn changed(
        &self,
        args: &[&str],
        paths: &[&str],
        stop: &AtomicBool,
    ) -> Result<Diff, Trouble> {
        let look = Look::new(&self.top, stop).ok_or(Trouble::Unread)?;
        let mut command = look.command();
        command.args(args);
        command.args(["--no-color", "--no-ext-diff", "--no-textconv"]);
        command.arg("--ignore-submodules=dirty");
        command.arg("--").args(paths);
        let mut reader = Reader::default();
        let code = look.read(command, |out| reader.read(out));
        match code {
            Some(0) => Ok(reader.diff),
            _ if reader.diff.more => Ok(reader.diff),
            _ => Err(Trouble::Unread),
        }
    }

    pub fn new_file(&self, path: &str) -> Result<Diff, Trouble> {
        let path = self.top.join(path);
        let said = |error: std::io::Error| {
            Trouble::Said(crate::plain_error::plain_error(&error.to_string()))
        };
        let facts = path.symlink_metadata().map_err(said)?;
        if facts.is_symlink() {
            let to = path.read_link().map_err(said)?;
            return Ok(all_new(to.to_string_lossy().as_bytes(), false));
        }
        if !facts.is_file() {
            return Ok(Diff::default());
        }
        let mut bytes = Vec::new();
        let read = File::open(&path).and_then(|file| file.take(MOST_BYTES).read_to_end(&mut bytes));
        read.map_err(said)?;
        Ok(all_new(&bytes, facts.len() > MOST_BYTES))
    }
}

fn all_new(bytes: &[u8], more: bool) -> Diff {
    if bytes.contains(&0) {
        return Diff {
            binary: true,
            ..Diff::default()
        };
    }
    let mut lines = bytes.split_inclusive(|byte| *byte == b'\n');
    let shown = lines.by_ref().take(MOST_LINES).zip(1..);
    let shown = shown.map(|(line, number)| Line {
        kind: Kind::Added,
        old: None,
        new: Some(number),
        text: plain(line),
    });
    Diff {
        lines: shown.collect(),
        binary: false,
        more: lines.next().is_some() || more,
    }
}

fn plain(line: &[u8]) -> String {
    let line = String::from_utf8_lossy(line);
    let line = line.trim_end_matches(['\n', '\r']);
    line.chars().take(LONGEST_LINE).collect()
}

#[derive(Default)]
struct Reader {
    diff: Diff,
    inside: bool,
    old: usize,
    new: usize,
}

impl Reader {
    fn read(&mut self, out: &mut impl BufRead) -> Option<()> {
        let mut whole = MOST_BYTES;
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = out.by_ref().take(whole).read_until(b'\n', &mut line).ok()?;
            whole -= read as u64;
            if self.diff.lines.len() >= MOST_LINES && read > 0 || whole == 0 {
                self.diff.more = true;
                return None;
            }
            if read == 0 {
                return Some(());
            }
            self.take(&line);
        }
    }

    fn take(&mut self, line: &[u8]) {
        if line.starts_with(b"@@ ") {
            let text = plain(line);
            (self.old, self.new) = starts(&text);
            self.inside = true;
            return self.push(Kind::Part, text);
        }
        if !self.inside {
            self.diff.binary |= line.starts_with(b"Binary files ");
            return;
        }
        let kind = match line.first() {
            Some(b'+') => Kind::Added,
            Some(b'-') => Kind::Removed,
            Some(b' ') => Kind::Same,
            _ => return,
        };
        self.push(kind, plain(&line[1..]));
    }

    fn push(&mut self, kind: Kind, text: String) {
        let old = matches!(kind, Kind::Same | Kind::Removed).then_some(self.old);
        let new = matches!(kind, Kind::Same | Kind::Added).then_some(self.new);
        self.old += usize::from(old.is_some());
        self.new += usize::from(new.is_some());
        self.diff.lines.push(Line {
            kind,
            old,
            new,
            text,
        });
    }
}

fn starts(part: &str) -> (usize, usize) {
    let mut words = part.split(' ').skip(1);
    let mut start = |sign| {
        let word = words.next()?.strip_prefix(sign)?;
        word.split(',').next()?.parse().ok()
    };
    (start('-').unwrap_or(0), start('+').unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(raw: &str) -> Diff {
        let mut reader = Reader::default();
        reader.read(&mut raw.as_bytes());
        reader.diff
    }

    fn line(kind: Kind, old: Option<usize>, new: Option<usize>, text: &str) -> Line {
        Line {
            kind,
            old,
            new,
            text: text.into(),
        }
    }

    #[test]
    fn each_line_has_its_numbers() {
        let raw = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3,3 +3,3 @@ fn x\n a\n-b\r\n+--c\n d\n\\ No newline at end of file\n";
        let right = [
            line(Kind::Part, None, None, "@@ -3,3 +3,3 @@ fn x"),
            line(Kind::Same, Some(3), Some(3), "a"),
            line(Kind::Removed, Some(4), None, "b"),
            line(Kind::Added, None, Some(4), "--c"),
            line(Kind::Same, Some(5), Some(5), "d"),
        ];
        assert_eq!(read(raw).lines, right);
        assert!(!read(raw).more);
        assert_eq!(starts("@@ odd"), (0, 0));
    }

    #[test]
    fn what_is_too_long_is_cut() {
        let many = "@@ -0,0 +1,9000 @@\n".to_string() + &"+a\n".repeat(9_000);
        let diff = read(&many);
        assert!(diff.more);
        assert_eq!(diff.lines.len(), MOST_LINES);
        let long = format!("@@ -1 +1 @@\n+{}\n", "я".repeat(5_000));
        assert_eq!(read(&long).lines[1].text.chars().count(), LONGEST_LINE);
        let endless = vec![b'a'; MOST_BYTES as usize + 1];
        let mut reader = Reader::default();
        assert_eq!(reader.read(&mut &endless[..]), None);
        assert!(reader.diff.more);
    }

    #[test]
    fn a_new_file_is_all_new() {
        let diff = all_new(b"one\r\ntwo", false);
        let right = [
            line(Kind::Added, None, Some(1), "one"),
            line(Kind::Added, None, Some(2), "two"),
        ];
        assert_eq!(diff.lines, right);
        assert!(all_new(&b"a\n".repeat(MOST_LINES + 1), false).more);
        assert!(all_new(b"a\0b", false).binary);
        assert_eq!(all_new(b"", false), Diff::default());
    }
}
