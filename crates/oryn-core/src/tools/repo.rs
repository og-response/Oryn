use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::git::query::{parse_git_blame_porcelain, GitBlameLine};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    pub when: String,
    pub subject: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Hunk,
    Context,
    Added,
    Removed,
    Meta,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env("GIT_LITERAL_PATHSPECS", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

pub fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = command(root, args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "Git is not installed.".to_string()
        } else {
            e.to_string()
        }
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("git {} failed", args.first().unwrap_or(&""))
        } else {
            err
        })
    }
}

pub fn root(dir: &Path) -> Option<PathBuf> {
    run(dir, &["rev-parse", "--show-toplevel"])
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty())
}

pub fn parse_diff(raw: &str) -> Vec<DiffLine> {
    let mut out = Vec::new();
    let (mut old, mut new) = (0u32, 0u32);
    let mut in_hunk = false;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("@@") {
            let mut nums = rest.split_whitespace();
            let parse = |s: Option<&str>, sign: char| {
                s.and_then(|s| s.strip_prefix(sign))
                    .and_then(|s| s.split(',').next())
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0)
            };
            old = parse(nums.next(), '-');
            new = parse(nums.next(), '+');
            in_hunk = true;
            out.push(DiffLine {
                kind: LineKind::Hunk,
                old: None,
                new: None,
                text: line.to_string(),
            });
            continue;
        }
        if !in_hunk {
            out.push(DiffLine {
                kind: LineKind::Meta,
                old: None,
                new: None,
                text: line.to_string(),
            });
            continue;
        }
        let (kind, o, n) = match line.chars().next() {
            Some('+') => {
                new += 1;
                (LineKind::Added, None, Some(new - 1))
            }
            Some('-') => {
                old += 1;
                (LineKind::Removed, Some(old - 1), None)
            }
            Some('\\') => (LineKind::Meta, None, None),
            _ => {
                old += 1;
                new += 1;
                (LineKind::Context, Some(old - 1), Some(new - 1))
            }
        };
        out.push(DiffLine {
            kind,
            old: o,
            new: n,
            text: line.get(1..).unwrap_or("").to_string(),
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCommit {
    pub id: String,
    pub path: String,
    pub commit: Commit,
}

const NOT_TRACKED: &str = "This file is not in Git yet.";

fn split_file(file: &Path) -> Result<(&Path, String), String> {
    let dir = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let name = file.file_name().ok_or("Not a file.")?;
    Ok((dir, name.to_string_lossy().into_owned()))
}

fn tracked(dir: &Path, name: &str) -> Result<(), String> {
    run(
        dir,
        &[
            "--literal-pathspecs",
            "ls-files",
            "--error-unmatch",
            "--",
            name,
        ],
    )
    .map(|_| ())
    .map_err(|_| NOT_TRACKED.to_string())
}

pub fn file_log(file: &Path, limit: usize) -> Result<Vec<FileCommit>, String> {
    let (dir, name) = split_file(file)?;
    tracked(dir, &name)?;
    let n = format!("-{limit}");
    let raw = run(
        dir,
        &[
            "--literal-pathspecs",
            "log",
            "-z",
            "--follow",
            "--name-only",
            &n,
            "--date=relative",
            "--format=%x1e%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1f",
            "--",
            &name,
        ],
    )?;
    Ok(raw
        .split('\x1e')
        .filter_map(|rec| {
            let f: Vec<&str> = rec.split('\x1f').collect();
            (f.len() == 6).then(|| FileCommit {
                id: f[0].trim().into(),
                path: path_field(f[5]).into(),
                commit: Commit {
                    hash: f[1].into(),
                    author: f[2].into(),
                    when: f[3].into(),
                    subject: f[4].into(),
                },
            })
        })
        .collect())
}

fn path_field(raw: &str) -> &str {
    let raw = raw.trim_start_matches('\0');
    let raw = raw.strip_prefix('\n').unwrap_or(raw);
    raw.split('\0').next().unwrap_or("")
}

pub fn blame(file: &Path) -> Result<Vec<GitBlameLine>, String> {
    let (dir, name) = split_file(file)?;
    tracked(dir, &name)?;
    let raw = run(
        dir,
        &[
            "--literal-pathspecs",
            "blame",
            "--line-porcelain",
            "--",
            &name,
        ],
    )?;
    Ok(parse_git_blame_porcelain(&raw))
}

pub fn diff_head(file: &Path) -> Result<Vec<DiffLine>, String> {
    let (dir, name) = split_file(file)?;
    tracked(dir, &name)?;
    let raw = run(
        dir,
        &[
            "--literal-pathspecs",
            "diff",
            "--no-color",
            "HEAD",
            "--",
            &name,
        ],
    )?;
    Ok(parse_diff(&raw))
}

pub fn show_file_at(file: &Path, commit: &FileCommit) -> Result<Vec<DiffLine>, String> {
    let id = commit.id.as_str();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Not a commit.".into());
    }
    let (dir, name) = split_file(file)?;
    let (dir, name) = match root(dir) {
        Some(top) if !commit.path.is_empty() => (top, commit.path.clone()),
        _ => (dir.to_path_buf(), name),
    };
    let raw = run(
        &dir,
        &[
            "--literal-pathspecs",
            "show",
            "--no-color",
            "--diff-merges=first-parent",
            "--format=",
            id,
            "--",
            &name,
        ],
    )?;
    Ok(parse_diff(&raw))
}

pub fn ymd(epoch: i64) -> String {
    chrono::DateTime::from_timestamp(epoch, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_unified_diff() {
        let raw = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3,3 +3,3 @@ fn x\n a\n-b\n+c\n d\n";
        let d = parse_diff(raw);
        assert_eq!(d[0].kind, LineKind::Meta);
        assert_eq!(d[3].kind, LineKind::Hunk);
        assert_eq!((d[4].old, d[4].new), (Some(3), Some(3)));
        assert_eq!((d[5].kind, d[5].old), (LineKind::Removed, Some(4)));
        assert_eq!((d[6].kind, d[6].new), (LineKind::Added, Some(4)));
        assert_eq!((d[7].old, d[7].new), (Some(5), Some(5)));
        assert_eq!(d[6].text, "c");
    }

    fn history_repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        run(r, &["init", "-q", "-b", "main"]).unwrap();
        run(r, &["config", "user.email", "t@example.com"]).unwrap();
        run(r, &["config", "user.name", "T"]).unwrap();
        run(r, &["config", "commit.gpgsign", "false"]).unwrap();
        tmp
    }

    fn commit_all(r: &Path, message: &str) {
        run(r, &["add", "-A"]).unwrap();
        run(r, &["commit", "-q", "-m", message]).unwrap();
    }

    #[test]
    fn file_log_lists_commits_newest_first_and_follows_renames() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("old.txt"), "one\n").unwrap();
        commit_all(r, "add old");
        run(r, &["mv", "old.txt", "new.txt"]).unwrap();
        fs::write(r.join("new.txt"), "one\ntwo\n").unwrap();
        commit_all(r, "rename and extend");
        fs::write(r.join("other.txt"), "x\n").unwrap();
        commit_all(r, "unrelated");

        let log = file_log(&r.join("new.txt"), 10).unwrap();
        let subjects: Vec<&str> = log.iter().map(|c| c.commit.subject.as_str()).collect();
        assert_eq!(subjects, ["rename and extend", "add old"]);
        assert_eq!(log[0].id.len(), 40);
        assert!(log[0].id.starts_with(&log[0].commit.hash));
        assert_eq!(file_log(&r.join("new.txt"), 1).unwrap().len(), 1);
    }

    #[test]
    fn file_log_of_a_file_git_does_not_track_is_an_error() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("a.txt"), "one\n").unwrap();
        commit_all(r, "first");
        fs::write(r.join("free.txt"), "new\n").unwrap();
        assert_eq!(
            file_log(&r.join("free.txt"), 10).unwrap_err(),
            "This file is not in Git yet."
        );
    }

    #[test]
    fn blame_names_the_commit_and_author_of_each_line() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("a.txt"), "a\nb\n").unwrap();
        commit_all(r, "first");
        fs::write(r.join("a.txt"), "a\nb2\n").unwrap();
        commit_all(r, "second");
        fs::write(r.join("a.txt"), "a\nb2\nc\n").unwrap();

        let lines = blame(&r.join("a.txt")).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].line_num, 1);
        assert_eq!(lines[0].summary, "first");
        assert_eq!(lines[0].author, "T");
        assert_eq!(lines[0].content, "a");
        assert_eq!(lines[1].summary, "second");
        assert_eq!(lines[1].content, "b2");
        assert_eq!(lines[1].commit_short.len(), 8);
        assert!(lines[2].commit_hash.chars().all(|c| c == '0'));
    }

    #[test]
    fn blame_of_an_untracked_file_is_an_error() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("free.txt"), "new\n").unwrap();
        assert_eq!(
            blame(&r.join("free.txt")).unwrap_err(),
            "This file is not in Git yet."
        );
    }

    #[test]
    fn diff_head_joins_staged_and_unstaged_changes() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("a.txt"), "one\n").unwrap();
        commit_all(r, "first");
        fs::write(r.join("a.txt"), "two\n").unwrap();
        run(r, &["add", "a.txt"]).unwrap();
        fs::write(r.join("a.txt"), "three\n").unwrap();

        let d = diff_head(&r.join("a.txt")).unwrap();
        assert!(d
            .iter()
            .any(|l| l.kind == LineKind::Removed && l.text == "one"));
        assert!(d
            .iter()
            .any(|l| l.kind == LineKind::Added && l.text == "three"));
        assert!(!d.iter().any(|l| l.text == "two"));
    }

    #[test]
    fn diff_head_of_an_untracked_file_is_an_error() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("a.txt"), "one\n").unwrap();
        commit_all(r, "first");
        fs::write(r.join("free.txt"), "new\n").unwrap();
        assert_eq!(
            diff_head(&r.join("free.txt")).unwrap_err(),
            "This file is not in Git yet."
        );
    }

    #[test]
    fn show_file_at_lists_only_what_that_commit_changed_in_the_file() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("a.txt"), "one\n").unwrap();
        commit_all(r, "first");
        fs::write(r.join("a.txt"), "two\n").unwrap();
        fs::write(r.join("b.txt"), "x\n").unwrap();
        commit_all(r, "second");

        let file = r.join("a.txt");
        let log = file_log(&file, 10).unwrap();
        let second = show_file_at(&file, &log[0]).unwrap();
        assert!(second
            .iter()
            .any(|l| l.kind == LineKind::Added && l.text == "two"));
        assert!(second
            .iter()
            .any(|l| l.kind == LineKind::Removed && l.text == "one"));
        assert!(!second.iter().any(|l| l.text == "x"));

        let first = show_file_at(&file, &log[1]).unwrap();
        assert!(first
            .iter()
            .any(|l| l.kind == LineKind::Added && l.text == "one"));
        let bad = FileCommit {
            id: "not a hash".into(),
            ..log[0].clone()
        };
        assert!(show_file_at(&file, &bad).is_err());
    }

    #[test]
    fn a_commit_from_before_a_rename_still_shows_its_change() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::create_dir(r.join("docs")).unwrap();
        fs::write(r.join("docs/ old name's.txt"), "one\n").unwrap();
        commit_all(r, "add old");
        run(r, &["mv", "docs/ old name's.txt", "new.txt"]).unwrap();
        commit_all(r, "move");

        let file = r.join("new.txt");
        let log = file_log(&file, 10).unwrap();
        assert_eq!(log[0].path, "new.txt");
        assert_eq!(log[1].path, "docs/ old name's.txt");
        let old = show_file_at(&file, &log[1]).unwrap();
        assert!(old
            .iter()
            .any(|l| l.kind == LineKind::Added && l.text == "one"));
    }

    #[test]
    fn ymd_formats_unix_seconds_as_local_dates() {
        use chrono::TimeZone;
        let noon = chrono::Local
            .with_ymd_and_hms(2000, 2, 29, 12, 0, 0)
            .unwrap()
            .timestamp();
        assert_eq!(ymd(noon), "2000-02-29");
    }

    #[test]
    fn a_path_without_a_file_name_is_not_a_file() {
        assert_eq!(file_log(Path::new("/"), 5).unwrap_err(), "Not a file.");
        assert_eq!(blame(Path::new("/")).unwrap_err(), "Not a file.");
    }

    #[test]
    fn show_file_at_reads_the_file_in_place_when_the_commit_names_no_path() {
        let tmp = history_repo();
        let r = tmp.path();
        fs::write(r.join("a.txt"), "one\n").unwrap();
        commit_all(r, "first");
        fs::write(r.join("a.txt"), "two\n").unwrap();
        commit_all(r, "second");

        let file = r.join("a.txt");
        let log = file_log(&file, 10).unwrap();
        let plain = show_file_at(&file, &log[0]).unwrap();
        let unnamed = FileCommit {
            path: String::new(),
            ..log[0].clone()
        };
        assert_eq!(show_file_at(&file, &unnamed).unwrap(), plain);
        assert!(plain
            .iter()
            .any(|l| l.kind == LineKind::Added && l.text == "two"));
    }
}
