use std::borrow::Cow;
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use oryn_words::tr;
use regex::{Regex, RegexBuilder};
use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};

use crate::cloud::{self, CloudState};
use crate::preview::whole_text;
use crate::tools::filter::{unix_secs, DateRange, SizeRange};
use crate::tools::wildcard;
use crate::tools::work_queue::{Queue, Turn};

const MAX_CONTENT_BYTES: u64 = 20 * 1024 * 1024;
const HITS_AT_ONCE: usize = 256;
const HITS_WAIT: Duration = Duration::from_millis(100);
const WAITING_BATCHES: usize = 16;
const WAITING_TEXTS: usize = 256;
const MIN_WORKERS: usize = 2;
const MAX_WORKERS: usize = 8;

enum Work {
    Folder(PathBuf),
    Text(Hit),
}

#[derive(Clone, Debug, Default)]
pub struct FindQuery {
    pub root: PathBuf,
    pub name: String,
    pub content: String,
    pub case_sensitive: bool,
    pub regex: bool,
    pub hidden: bool,
    pub here: bool,
    pub all: bool,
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
    pub modified: i64,
    pub line: Option<(usize, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub found: usize,
    pub more: bool,
    pub unread: usize,
}

fn composed(text: &str) -> Cow<'_, str> {
    match is_nfc_quick(text.chars()) {
        IsNormalized::Yes => text.into(),
        _ => text.nfc().collect(),
    }
}

fn pattern(pattern: &str, case_sensitive: bool) -> Result<Regex, String> {
    let read = |pattern: &str| {
        RegexBuilder::new(pattern)
            .case_insensitive(!case_sensitive)
            .build()
    };
    read(&composed(pattern))
        .or_else(|_| read(pattern))
        .map_err(|e| reason(&e.to_string()).to_string())
}

fn name_regex(q: &FindQuery) -> Result<Option<Regex>, String> {
    let words = if q.regex {
        q.name.clone()
    } else {
        let words = q.name.split(' ').filter(|word| !word.is_empty());
        if words.clone().any(|word| word.len() > 4_000) {
            return Err(tr!("Name: The word is too long").into());
        }
        let words: Vec<String> = words.map(|w| wildcard::regex(&composed(w))).collect();
        words.join("|")
    };
    if words.is_empty() {
        return Ok(None);
    }
    let name = pattern(&words, q.case_sensitive);
    name.map(Some).map_err(|why| {
        if q.regex && q.name.starts_with(['*', '?']) {
            return tr!("Name: Turn off Regular expressions to use * and ? as in *.txt").into();
        }
        tr!("Name: {why}", why = why)
    })
}

fn content_regex(q: &FindQuery) -> Result<Option<Regex>, String> {
    if q.content.is_empty() {
        return Ok(None);
    }
    let text = if q.regex {
        q.content.clone()
    } else {
        regex::escape(&composed(&q.content))
    };
    let text = pattern(&text, q.case_sensitive);
    text.map(Some).map_err(|why| tr!("Text: {why}", why = why))
}

pub(crate) fn reason(error: &str) -> &str {
    let last = error.lines().last().unwrap_or(error);
    last.strip_prefix("error: ").unwrap_or(last)
}

fn passes_filters(q: &FindQuery, kind: fs::FileType, meta: Option<&fs::Metadata>) -> bool {
    if let Some(range) = q.size {
        match meta {
            Some(m) if kind.is_file() && range.contains(m.len()) => {}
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

fn first_match(
    path: &Path,
    re: &Regex,
    cancel: &AtomicBool,
) -> io::Result<Option<(usize, String)>> {
    let Some(text) = whole_text(path)? else {
        return Ok(None);
    };
    for (ix, line) in text.split_terminator('\n').enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = composed(line);
        if re.is_match(&line) {
            let text: String = line.trim().chars().take(200).collect();
            return Ok(Some((ix + 1, text)));
        }
    }
    Ok(None)
}

#[derive(Clone)]
pub struct Finder {
    query: FindQuery,
    name: Option<Regex>,
    content: Option<Regex>,
}

impl Finder {
    pub fn new(query: FindQuery) -> Result<Finder, String> {
        let name = name_regex(&query)?;
        let content = content_regex(&query)?;
        Ok(Finder {
            query,
            name,
            content,
        })
    }

    pub fn run(&self, cancel: &AtomicBool, mut on_hit: impl FnMut(Hit)) -> Outcome {
        let (q, mut done) = (&self.query, Outcome::default());
        let filters = self.name.is_some() || self.content.is_some();
        if !q.all && !filters && q.size.is_none() && q.modified.is_none() {
            return done;
        }
        let limit = if q.limit == 0 { 5000 } else { q.limit };
        let (full, unread) = (AtomicBool::new(false), AtomicUsize::new(0));
        let stopped = || cancel.load(Ordering::Relaxed) || full.load(Ordering::Relaxed);
        let queue = Queue::new(Work::Folder(q.root.clone()));
        let (hits, found) = sync_channel(WAITING_BATCHES);
        thread::scope(|scope| {
            for _ in 0..workers() {
                let (finder, hits) = (self.clone(), hits.clone());
                let (queue, stopped, unread) = (&queue, &stopped, &unread);
                scope.spawn(move || {
                    while let Some(mut turn) = queue.next(stopped) {
                        let missed = finder.work(&mut turn, cancel, stopped, &hits);
                        unread.fetch_add(missed, Ordering::Relaxed);
                    }
                });
            }
            drop(hits);
            for hit in found.into_iter().flatten() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if done.found >= limit {
                    done.more = true;
                    full.store(true, Ordering::Relaxed);
                    break;
                }
                done.found += 1;
                on_hit(hit);
            }
        });
        done.unread = unread.into_inner();
        done
    }

    fn work(
        &self,
        turn: &mut Turn<Work>,
        cancel: &AtomicBool,
        stopped: &dyn Fn() -> bool,
        hits: &SyncSender<Vec<Hit>>,
    ) -> usize {
        match turn.take() {
            Some(Work::Folder(folder)) => self.look_in(&folder, turn, cancel, stopped, hits),
            Some(Work::Text(hit)) => self.look_at(hit, cancel, hits),
            None => 0,
        }
    }

    fn look_at(&self, mut hit: Hit, cancel: &AtomicBool, hits: &SyncSender<Vec<Hit>>) -> usize {
        let Some(re) = &self.content else { return 0 };
        match first_match(&hit.path, re, cancel) {
            Ok(Some(line)) => {
                hit.line = Some(line);
                let _ = hits.send(vec![hit]);
                0
            }
            Ok(None) => 0,
            Err(_) => 1,
        }
    }

    fn look_in(
        &self,
        folder: &Path,
        turn: &mut Turn<Work>,
        cancel: &AtomicBool,
        stopped: &dyn Fn() -> bool,
        hits: &SyncSender<Vec<Hit>>,
    ) -> usize {
        let is_root = folder == self.query.root;
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => return usize::from(is_root || !is_gone(&error)),
        };
        let (mut unread, mut batch, mut sent) = (0, Vec::new(), Instant::now());
        for entry in entries {
            if stopped() {
                break;
            }
            if !batch.is_empty() && (batch.len() >= HITS_AT_ONCE || sent.elapsed() >= HITS_WAIT) {
                if hits.send(mem::take(&mut batch)).is_err() {
                    break;
                }
                sent = Instant::now();
            }
            let looked = entry.and_then(|entry| Ok((entry.file_type()?, entry)));
            let (kind, entry) = match looked {
                Ok(looked) => looked,
                Err(error) => {
                    unread += usize::from(!is_gone(&error));
                    continue;
                }
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let fits = self
                .name
                .as_ref()
                .is_none_or(|m| m.is_match(&composed(&name)));
            if !fits && !kind.is_dir() {
                continue;
            }
            let needs_facts = fits || crate::hidden::HAS_FLAG;
            let meta = needs_facts.then(|| entry.metadata().ok()).flatten();
            let hidden = crate::hidden::is_hidden(&name, meta.as_ref());
            if hidden && !self.query.hidden {
                continue;
            }
            if kind.is_dir() && !self.query.here {
                turn.add(Work::Folder(entry.path()));
            }
            if self.query.all && (kind.is_dir() || entry.path().is_dir()) {
                continue;
            }
            if !fits || !passes_filters(&self.query, kind, meta.as_ref()) {
                continue;
            }
            let size = meta.as_ref().map_or(0, |m| m.len());
            let modified = meta.as_ref().and_then(|m| m.modified().ok());
            let hit = Hit {
                path: entry.path(),
                is_dir: kind.is_dir(),
                is_link: kind.is_symlink(),
                hidden,
                size: if kind.is_dir() { 0 } else { size },
                modified: modified.map_or(0, unix_secs),
                line: None,
            };
            if self.content.is_none() {
                batch.push(hit);
            } else if kind.is_file() && size <= MAX_CONTENT_BYTES {
                let in_cloud = meta
                    .as_ref()
                    .is_some_and(|m| cloud::state_of(&hit.path, m) == CloudState::Placeholder);
                if in_cloud {
                    unread += 1;
                } else if let Some(Work::Text(hit)) = turn.share(Work::Text(hit), WAITING_TEXTS) {
                    unread += self.look_at(hit, cancel, hits);
                }
            }
        }
        if !batch.is_empty() {
            let _ = hits.send(batch);
        }
        unread
    }
}

fn is_gone(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

fn workers() -> usize {
    thread::available_parallelism().map_or(MIN_WORKERS, |n| n.get().clamp(MIN_WORKERS, MAX_WORKERS))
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
    use std::time::UNIX_EPOCH;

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

        q.here = true;
        assert!(run(&q).is_empty());
        q.name = "*s*".into();
        assert_eq!(run(&q), ["notes.md", "src"]);
        q.here = false;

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
    fn every_text_of_a_large_folder_is_looked_at() {
        let tmp = tempfile::tempdir().unwrap();
        let count = WAITING_TEXTS * 3;
        for i in 0..count {
            fs::write(tmp.path().join(i.to_string()), "word").unwrap();
        }
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            content: "word".into(),
            ..Default::default()
        };
        assert_eq!(run(&q).len(), count);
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

    #[test]
    fn all_files_are_listed_without_folders_and_links_to_them() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("a/b")).unwrap();
        for file in ["top.txt", "a/b/deep.txt", "a/.dot"] {
            fs::write(tmp.path().join(file), "").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(tmp.path().join("a"), tmp.path().join("way")).unwrap();
        let mut q = FindQuery {
            root: tmp.path().to_path_buf(),
            all: true,
            ..Default::default()
        };
        assert_eq!(run(&q), ["a/b/deep.txt", "top.txt"]);
        q.hidden = cfg!(unix);
        assert_eq!(run(&q).len(), if cfg!(unix) { 3 } else { 2 });
        q.limit = 1;
        assert!(outcome(&q).more);
    }

    fn outcome(q: &FindQuery) -> Outcome {
        let finder = Finder::new(q.clone()).unwrap();
        finder.run(&AtomicBool::new(false), |_| {})
    }

    #[test]
    fn a_large_tree_is_searched_whole_and_each_file_is_found_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut all = Vec::new();
        for i in 0..40 {
            let folder = format!("a{}/b{}/c{i}", i % 3, i % 7);
            fs::create_dir_all(tmp.path().join(&folder)).unwrap();
            for j in 0..25 {
                let file = format!("{folder}/{j}.txt");
                fs::write(tmp.path().join(&file), format!("{j}\n")).unwrap();
                all.push(file);
            }
        }
        all.sort();
        let mut q = FindQuery {
            root: tmp.path().to_path_buf(),
            name: "*.txt".into(),
            ..Default::default()
        };
        assert_eq!(run(&q), all);
        q.content = "^7$".into();
        q.regex = true;
        q.name = String::new();
        assert_eq!(run(&q).len(), 40);
    }

    #[test]
    fn it_ends_when_it_is_stopped_or_full_with_much_left() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..4000 {
            fs::write(tmp.path().join(format!("{i}.txt")), "x").unwrap();
        }
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            name: "txt".into(),
            limit: 3,
            ..Default::default()
        };
        let done = outcome(&q);
        assert_eq!((done.found, done.more), (3, true));
        let stop = AtomicBool::new(false);
        let found = find(&FindQuery { limit: 0, ..q }, &stop, |_| {
            stop.store(true, Ordering::Relaxed)
        });
        assert_eq!(found.unwrap(), 1);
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
        let turn_off = "Name: Turn off Regular expressions to use * and ? as in *.txt";
        for name in ["*.txt", "?a", "*.txt *.md"] {
            assert_eq!(trouble(q(name, "", true)), turn_off, "{name}");
            assert!(Finder::new(q(name, "", false)).is_ok(), "{name}");
        }
        assert!(Finder::new(q(r".*\.txt", "", true)).is_ok());
        let braces = "{".repeat(100_000) + &"}".repeat(100_000);
        assert_eq!(trouble(q(&braces, "", false)), "Name: The word is too long");
        assert_eq!(trouble(q("", "[", true)), "Text: unclosed character class");
        assert!(
            Finder::new(q("(a[", "(", false)).is_ok(),
            "it is plain text"
        );
    }

    #[test]
    fn a_text_is_found_in_any_encoding_that_has_plain_letters() {
        let tmp = tempfile::tempdir().unwrap();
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
    fn a_text_is_found_in_every_encoding_that_quick_view_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let text = "Съешь ещё этих булок\r\nПривет, мир\r\n";
        let units = [0xfeff].into_iter().chain(text.encode_utf16());
        let little: Vec<u8> = units.clone().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = units.flat_map(u16::to_be_bytes).collect();
        for (file, bytes) in [
            ("1251.txt", &encoding_rs::WINDOWS_1251.encode(text).0[..]),
            ("16be.txt", &big),
            ("16le.txt", &little),
            ("8.txt", text.as_bytes()),
        ] {
            fs::write(tmp.path().join(file), bytes).unwrap();
        }
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            content: "^привет, мир$".into(),
            regex: true,
            ..Default::default()
        };
        let mut lines = Vec::new();
        find(&q, &AtomicBool::new(false), |hit| lines.extend(hit.line)).unwrap();
        assert_eq!(lines, vec![(2, "Привет, мир".to_string()); 4]);
        assert_eq!(run(&q), ["1251.txt", "16be.txt", "16le.txt", "8.txt"]);
        let empty = FindQuery {
            content: "^$".into(),
            ..q
        };
        assert!(run(&empty).is_empty(), "no line comes after the last one");
    }
    fn named(files: &[&str], name: &str, regex: bool) -> Vec<String> {
        let tmp = tempfile::tempdir().unwrap();
        for file in files {
            fs::write(tmp.path().join(file), "").unwrap();
        }
        run(&FindQuery {
            root: tmp.path().to_path_buf(),
            name: name.into(),
            regex,
            ..Default::default()
        })
    }

    #[test]
    fn each_word_is_a_part_of_the_name_or_a_pattern_for_all_of_it() {
        let files = ["my report.doc", "a.txt", "a.txt.bak", "Track [01].mp3", "0"];
        for (name, found) in [
            ("report *.txt", vec!["a.txt", "my report.doc"]),
            ("a.txt", vec!["a.txt", "a.txt.bak"]),
            ("[01]", vec!["0", "Track [01].mp3"]),
            ("[01", vec!["Track [01].mp3"]),
            ("*[[]01*", vec!["Track [01].mp3"]),
            (" report  zzz ", vec!["my report.doc"]),
        ] {
            assert_eq!(named(&files, name, false), found, "{name}");
        }
    }

    #[test]
    fn a_letter_is_one_letter_in_a_pattern_whatever_its_case() {
        for name in ["ČESKY*", "?ESKY.TXT", "[ČŠ]esky.txt", "ČESKY", "[Č]"] {
            let found = named(&["česky.txt", "č"], name, false);
            let one = if name == "[Č]" { "č" } else { "česky.txt" };
            assert_eq!(found, [one], "{name}");
        }
        assert_eq!(named(&["č.txt"], "?.txt", false).len(), 1);
    }

    #[test]
    fn an_accent_is_the_same_in_one_character_and_in_two() {
        let (one, two) = ("Kub\u{ed}\u{10d}ek.txt", "Kubi\u{301}c\u{30c}ek.txt");
        for (file, asked) in [(one, two), (two, one), (one, one), (two, two)] {
            let stem = asked.strip_suffix(".txt").unwrap();
            assert_eq!(named(&[file], stem, false).len(), 1);
            assert_eq!(named(&[file], &format!("{stem}*"), false).len(), 1);
            assert_eq!(named(&[file], &format!("^{stem}\\."), true).len(), 1);
            assert_eq!(named(&[file], "^Kub.{2}ek", true).len(), 1);
            let tmp = tempfile::tempdir().unwrap();
            fs::write(tmp.path().join("a"), format!("{file}\n")).unwrap();
            for regex in [false, true] {
                let q = FindQuery {
                    root: tmp.path().to_path_buf(),
                    content: stem.into(),
                    regex,
                    ..Default::default()
                };
                assert_eq!(run(&q), ["a"]);
            }
        }
        assert_eq!(named(&["1\u{323}"], "\\d\u{323}", true).len(), 1);
    }

    #[test]
    fn the_mark_at_the_start_of_a_text_is_no_part_of_it() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), "\u{feff}hello\n").unwrap();
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            content: "^hello$".into(),
            regex: true,
            ..Default::default()
        };
        assert_eq!(run(&q), ["a"]);
    }

    #[test]
    fn a_file_that_is_only_in_the_cloud_is_not_read_but_counted() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, away) = (tmp.path().join("here.txt"), tmp.path().join("away.txt"));
        for path in [&here, &away] {
            fs::write(path, "hello").unwrap();
        }
        cloud::simulate(&away, Some(CloudState::Placeholder));
        let mut q = FindQuery {
            root: tmp.path().to_path_buf(),
            content: "hello".into(),
            ..Default::default()
        };
        assert_eq!(run(&q), ["here.txt"]);
        assert_eq!(outcome(&q).unread, 1);
        q.name = "here".into();
        assert_eq!(outcome(&q).unread, 0, "its name does not fit");
        (q.name, q.content) = ("away".into(), String::new());
        assert_eq!(run(&q), ["away.txt"], "its name is here");
        cloud::simulate(&away, None);
    }

    #[cfg(unix)]
    #[test]
    fn only_a_regular_file_is_read_for_its_text() {
        let tmp = tempfile::tempdir().unwrap();
        let pipe = tmp.path().join("pipe");
        let path = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        let q = FindQuery {
            root: tmp.path().to_path_buf(),
            content: "hello".into(),
            ..Default::default()
        };
        assert_eq!(outcome(&q), Outcome::default());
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
