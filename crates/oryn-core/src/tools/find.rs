use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use regex::{Regex, RegexBuilder};

use crate::search::matcher::{build_name_matcher, NameMatcher};
use crate::tools::filter::{unix_secs, DateRange, SizeRange};

const MAX_CONTENT_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct FindQuery {
    pub root: PathBuf,
    pub name: String,
    pub content: String,
    pub case_sensitive: bool,
    pub regex: bool,
    pub hidden: bool,
    pub limit: usize,
    pub size: Option<SizeRange>,
    pub modified: Option<DateRange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_link: bool,
    pub hidden: bool,
    pub size: u64,
    /// The time of the last change, in seconds since 1970 in UTC.
    pub modified: i64,
    pub line: Option<(usize, String)>,
}

/// How a search went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub found: usize,
    /// Whether there is more than the limit let through.
    pub more: bool,
    /// How many folders, and files whose text was wanted, could not be read.
    pub unread: usize,
}

fn name_mode(name: &str, regex: bool) -> &'static str {
    if regex {
        "regex"
    } else if name.contains(['*', '?', '[']) {
        "glob"
    } else {
        "substring"
    }
}

fn content_regex(q: &FindQuery) -> Result<Option<Regex>, String> {
    if q.content.is_empty() {
        return Ok(None);
    }
    let pattern = if q.regex {
        q.content.clone()
    } else {
        regex::escape(&q.content)
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!q.case_sensitive)
        .build()
        .map(Some)
        .map_err(|e| format!("Text: {}", reason(&e.to_string())))
}

/// What is wrong with a pattern, without the picture of it that comes before.
fn reason(error: &str) -> &str {
    let last = error.lines().last().unwrap_or(error);
    last.strip_prefix("error: ").unwrap_or(last)
}

fn passes_filters(q: &FindQuery, entry: &walkdir::DirEntry, meta: Option<&fs::Metadata>) -> bool {
    if let Some(range) = q.size {
        match meta {
            Some(m) if entry.file_type().is_file() && range.contains(m.len()) => {}
            _ => return false,
        }
    }
    if let Some(range) = q.modified {
        let modified = meta.and_then(|m| m.modified().ok());
        match modified {
            Some(t) if range.contains(unix_secs(t)) => {}
            _ => return false,
        }
    }
    true
}

/// The first line that matches. A binary file has none.
fn first_match(
    path: &Path,
    re: &Regex,
    cancel: &AtomicBool,
) -> io::Result<Option<(usize, String)>> {
    let mut file = BufReader::new(fs::File::open(path)?);
    if file.fill_buf()?.contains(&0) {
        return Ok(None);
    }
    for (ix, line) in file.split(b'\n').enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let line = line?;
        // Text of another encoding still has its plain letters.
        let line = String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(&line));
        if re.is_match(&line) {
            let text: String = line.trim().chars().take(200).collect();
            return Ok(Some((ix + 1, text)));
        }
    }
    Ok(None)
}

/// A search whose patterns can be read, so that nothing stops it but the user.
pub struct Finder {
    query: FindQuery,
    name: Option<NameMatcher>,
    content: Option<Regex>,
}

impl Finder {
    /// Reads the patterns, or says what is wrong with them.
    pub fn new(query: FindQuery) -> Result<Finder, String> {
        let parts: Vec<String> = query
            .name
            .split(if query.regex { '\u{0}' } else { ' ' })
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        let mode = name_mode(&query.name, query.regex);
        let name = match parts.is_empty() {
            true => None,
            false => Some(
                build_name_matcher(&parts, mode, query.case_sensitive)
                    .map_err(|e| format!("Name: {}", reason(&e)))?,
            ),
        };
        let content = content_regex(&query)?;
        Ok(Finder {
            query,
            name,
            content,
        })
    }

    /// Goes through the folder and all below it. Links are found and not followed.
    pub fn run(&self, cancel: &AtomicBool, mut on_hit: impl FnMut(Hit)) -> Outcome {
        let (q, mut done) = (&self.query, Outcome::default());
        if self.name.is_none() && self.content.is_none() && q.size.is_none() && q.modified.is_none()
        {
            return done;
        }
        let limit = if q.limit == 0 { 5000 } else { q.limit };
        let mut walker = walkdir::WalkDir::new(&q.root)
            .min_depth(1)
            .follow_links(false)
            .into_iter();
        while let Some(entry) = walker.next() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    // What goes away meanwhile is not missed, but the folder itself is.
                    let gone = error
                        .io_error()
                        .is_some_and(|e| e.kind() == io::ErrorKind::NotFound);
                    done.unread += usize::from(!gone || error.depth() == 0);
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy();
            let is_dir = entry.file_type().is_dir();
            let meta = entry.metadata().ok();
            let hidden = crate::hidden::is_hidden(&name, meta.as_ref());
            if !q.hidden && hidden {
                if is_dir {
                    walker.skip_current_dir();
                }
                continue;
            }
            if self.name.as_ref().is_some_and(|m| !m(&name, is_dir)) {
                continue;
            }
            if !passes_filters(q, &entry, meta.as_ref()) {
                continue;
            }
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let line = match &self.content {
                None => None,
                Some(re) => {
                    if !entry.file_type().is_file() || size > MAX_CONTENT_BYTES {
                        continue;
                    }
                    match first_match(entry.path(), re, cancel) {
                        Ok(Some(line)) => Some(line),
                        Ok(None) => continue,
                        Err(_) => {
                            done.unread += 1;
                            continue;
                        }
                    }
                }
            };
            if done.found >= limit {
                done.more = true;
                break;
            }
            done.found += 1;
            let modified = meta.as_ref().and_then(|m| m.modified().ok());
            on_hit(Hit {
                path: entry.path().to_path_buf(),
                is_dir,
                is_link: entry.path_is_symlink(),
                hidden,
                size: if is_dir { 0 } else { size },
                modified: modified.map_or(0, unix_secs),
                line,
            });
        }
        done
    }
}

pub fn find(q: &FindQuery, cancel: &AtomicBool, on_hit: impl FnMut(Hit)) -> Result<usize, String> {
    Ok(Finder::new(q.clone())?.run(cancel, on_hit).found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::filter::{parse_modified_at, parse_size};
    use chrono::{DateTime, Local, TimeZone};
    use std::path::Path;
    use std::time::{Duration, UNIX_EPOCH};

    fn run(q: &FindQuery) -> Vec<String> {
        let mut v = Vec::new();
        find(q, &AtomicBool::new(false), |h| {
            v.push(
                h.path
                    .strip_prefix(&q.root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            )
        })
        .unwrap();
        v.sort();
        v
    }

    #[test]
    fn finds_by_name_glob_and_content() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src/.git")).unwrap();
        fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    println!(\"Hello\");\n}\n",
        )
        .unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn hello() {}\n").unwrap();
        fs::write(root.join("notes.md"), "hello world\n").unwrap();
        fs::write(root.join("src/.git/HEAD"), "hello\n").unwrap();
        fs::write(root.join("blob.bin"), [0u8, 1, 2, b'h', b'e']).unwrap();

        let mut q = FindQuery {
            root: root.to_path_buf(),
            name: "*.rs".into(),
            ..Default::default()
        };
        assert_eq!(run(&q), ["src/lib.rs", "src/main.rs"]);

        q.name = "MAIN".into();
        assert_eq!(run(&q), ["src/main.rs"]);

        q.name.clear();
        q.content = "hello".into();
        assert_eq!(run(&q), ["notes.md", "src/lib.rs", "src/main.rs"]);

        q.hidden = true;
        assert_eq!(run(&q).len(), 4);

        q.hidden = false;
        q.case_sensitive = true;
        q.content = "Hello".into();
        let mut hits = Vec::new();
        find(&q, &AtomicBool::new(false), |h| hits.push(h)).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, Some((2, "println!(\"Hello\");".into())));

        q.content = "(".into();
        assert!(find(&q, &AtomicBool::new(false), |_| {}).is_ok());
        q.regex = true;
        assert!(find(&q, &AtomicBool::new(false), |_| {}).is_err());
        q.content = "fn \\w+\\(\\)".into();
        q.case_sensitive = false;
        assert_eq!(run(&q), ["src/lib.rs", "src/main.rs"]);
    }

    #[test]
    fn empty_query_finds_nothing_and_cancel_stops() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), "").unwrap();
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            ..Default::default()
        };
        assert_eq!(run(&q), Vec::<String>::new());
        let q = FindQuery {
            name: "a".into(),
            ..q
        };
        assert_eq!(find(&q, &AtomicBool::new(true), |_| {}).unwrap(), 0);
    }

    fn outcome(q: &FindQuery) -> Outcome {
        let finder = Finder::new(q.clone()).unwrap();
        finder.run(&AtomicBool::new(false), |_| {})
    }

    #[test]
    fn it_says_when_there_is_more_than_the_limit() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..5 {
            fs::write(tmp.path().join(format!("{i}.txt")), "x").unwrap();
        }
        let q = |limit| FindQuery {
            root: tmp.path().to_path_buf(),
            name: "txt".into(),
            limit,
            ..Default::default()
        };
        let done = |found, more| Outcome {
            found,
            more,
            unread: 0,
        };
        assert_eq!(outcome(&q(4)), done(4, true));
        assert_eq!(outcome(&q(5)), done(5, false), "all of them fit");
        assert_eq!(outcome(&q(0)), done(5, false));
    }

    #[test]
    fn a_pattern_that_cannot_be_read_says_which_and_why() {
        let q = |name: &str, content: &str, regex| FindQuery {
            name: name.into(),
            content: content.into(),
            regex,
            ..Default::default()
        };
        let trouble = |q| Finder::new(q).err().unwrap();
        assert_eq!(trouble(q("(", "", true)), "Name: unclosed group");
        assert_eq!(trouble(q("", "[", true)), "Text: unclosed character class");
        let glob = trouble(q("a[", "", false));
        assert!(glob.starts_with("Name: ") && !glob.contains('\n'), "{glob}");
        assert!(Finder::new(q("", "(", false)).is_ok(), "it is plain text");
    }

    #[test]
    fn a_text_is_found_in_any_encoding_that_has_plain_letters() {
        let tmp = tempfile::tempdir().unwrap();
        // Latin-1, and lines that end as on Windows.
        fs::write(tmp.path().join("old.txt"), b"caf\xe9\r\nhello\r\n").unwrap();
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            content: "^hello$".into(),
            regex: true,
            ..Default::default()
        };
        assert_eq!(run(&q), ["old.txt"]);
    }

    #[test]
    fn a_folder_that_is_not_there_is_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        let q = FindQuery {
            root: tmp.path().join("gone"),
            name: "a".into(),
            ..Default::default()
        };
        assert_eq!(outcome(&q).unread, 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_found_and_not_followed_and_what_is_locked_is_counted() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/a.txt"), "x").unwrap();
        symlink(root, root.join("sub/loop a")).unwrap();
        let mut q = FindQuery {
            root: root.to_path_buf(),
            name: "a".into(),
            ..Default::default()
        };
        assert_eq!(run(&q), ["sub/a.txt", "sub/loop a"]);
        let locked = |path: &str, mode| {
            fs::set_permissions(root.join(path), fs::Permissions::from_mode(mode)).unwrap();
        };
        locked("sub/a.txt", 0);
        // The administrator of the computer may read it all the same.
        if fs::File::open(root.join("sub/a.txt")).is_err() {
            assert_eq!(outcome(&q).unread, 0, "its text is not wanted");
            q.content = "x".into();
            assert_eq!(outcome(&q).unread, 1);
            q.content.clear();
            locked("sub", 0);
            let left = Outcome {
                unread: 1,
                ..Outcome::default()
            };
            assert_eq!(outcome(&q), left);
            locked("sub", 0o700);
        }
    }

    fn set_mtime(path: &Path, when: DateTime<Local>) {
        let t = UNIX_EPOCH + Duration::from_secs(when.timestamp() as u64);
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn size_filter_matches_files_only_and_works_without_a_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("big")).unwrap();
        fs::write(root.join("small.txt"), "x").unwrap();
        fs::write(root.join("big/large.bin"), vec![0u8; 2048]).unwrap();
        fs::write(root.join("old.log"), vec![0u8; 3000]).unwrap();

        let mut q = FindQuery {
            root: root.to_path_buf(),
            size: parse_size(">1 kB").unwrap(),
            ..Default::default()
        };
        assert_eq!(run(&q), ["big/large.bin", "old.log"]);

        q.name = "*.log".into();
        assert_eq!(run(&q), ["old.log"]);

        q.name.clear();
        q.size = parse_size("<2 kB").unwrap();
        assert_eq!(run(&q), ["small.txt"]);
    }

    #[test]
    fn modified_filter_uses_the_entry_time_without_a_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let now = Local.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            fs::write(root.join(name), "x").unwrap();
        }
        set_mtime(
            &root.join("a.txt"),
            Local.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap(),
        );
        set_mtime(
            &root.join("b.txt"),
            Local.with_ymd_and_hms(2026, 11, 20, 12, 0, 0).unwrap(),
        );
        set_mtime(
            &root.join("c.txt"),
            Local.with_ymd_and_hms(2026, 10, 15, 12, 0, 0).unwrap(),
        );

        let mut q = FindQuery {
            root: root.to_path_buf(),
            modified: parse_modified_at(">2026-11-01", now).unwrap(),
            ..Default::default()
        };
        assert_eq!(run(&q), ["a.txt", "b.txt"]);

        q.modified = parse_modified_at("<2026-11-25", now).unwrap();
        assert_eq!(run(&q), ["b.txt", "c.txt"]);

        q.modified = parse_modified_at("2026-11-10..2026-11-20", now).unwrap();
        assert_eq!(run(&q), ["b.txt"]);

        q.modified = parse_modified_at("2d", now).unwrap();
        assert_eq!(run(&q), ["a.txt"]);

        q.modified = parse_modified_at("3w", now).unwrap();
        assert_eq!(run(&q), ["a.txt", "b.txt"]);

        q.name = "*.txt".into();
        q.size = parse_size("1 B..1 kB").unwrap();
        assert_eq!(run(&q), ["a.txt", "b.txt"]);
    }
}
