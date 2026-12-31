use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use oryn_words::tr;
use regex::{Regex, RegexBuilder};
use walkdir::WalkDir;

use crate::duplicates::{enters, Progress};
use crate::preview::whole_text;
use crate::stamp::Stamp;
use crate::text_file::{Print, Saved, TextFile};
use crate::tools::checksum::not_downloaded;
use crate::tools::find::reason;
use crate::tools::wildcard;
use crate::tools::work_queue::on_threads;

#[cfg(test)]
mod tests;

const MOST_BYTES: u64 = 20 << 20;
const MOST_PLACES: usize = 10_000;
const MOST_MATCHED: usize = 64 << 20;
const AROUND: usize = 160;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub find: String,
    pub replace: String,
    pub names: String,
    pub case_sensitive: bool,
    pub regex: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swap {
    pub at: usize,
    pub len: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub path: PathBuf,
    pub print: Print,
    pub swaps: Vec<Swap>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub swap: Swap,
    pub line: usize,
    pub before: String,
    pub old: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub path: PathBuf,
    pub places: Result<(Print, Vec<Place>), String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<Match>,
    pub left_out: usize,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Changed,
    Failed(String),
}

impl From<String> for Refusal {
    fn from(why: String) -> Refusal {
        Refusal::Failed(why)
    }
}

impl Edit {
    pub fn apply(&self) -> Result<Edit, Refusal> {
        let (mut file, text) = TextFile::open_exact(&self.path, u64::MAX - 1)?;
        if file.print() != self.print {
            return Err(Refusal::Changed);
        }
        let (mut new, mut back) = (String::with_capacity(text.len()), Vec::new());
        let mut end = 0;
        for swap in &self.swaps {
            let old = swap.at..swap.at.saturating_add(swap.len);
            let (Some(kept), Some(old)) = (text.get(end..swap.at), text.get(old)) else {
                return Err(Refusal::Changed);
            };
            new.push_str(kept);
            back.push(Swap {
                at: new.len(),
                len: swap.text.len(),
                text: old.into(),
            });
            new.push_str(&swap.text);
            end = swap.at + swap.len;
        }
        new.push_str(&text[end..]);
        match file.save_exact(&new)? {
            Saved::Kept => Ok(Edit {
                path: self.path.clone(),
                print: file.print(),
                swaps: back,
            }),
            Saved::Changed | Saved::Gone => Err(Refusal::Changed),
        }
    }
}

pub struct Finder<'a> {
    text: Regex,
    replace: String,
    expands: bool,
    names: Option<Regex>,
    hidden: bool,
    most: usize,
    progress: &'a Progress,
    stop: &'a AtomicBool,
}

struct Counts {
    left_out: AtomicUsize,
    places: AtomicUsize,
    matched: AtomicUsize,
    more: AtomicBool,
}

impl<'a> Finder<'a> {
    pub fn new(
        rule: &Rule,
        hidden: bool,
        progress: &'a Progress,
        stop: &'a AtomicBool,
    ) -> Result<Finder<'a>, String> {
        if rule.find.is_empty() {
            return Err(tr!("Type the text to look for").into());
        }
        let text = match rule.regex {
            true => rule.find.clone(),
            false => regex::escape(&rule.find),
        };
        let text = RegexBuilder::new(&text)
            .case_insensitive(!rule.case_sensitive)
            .multi_line(true)
            .crlf(true)
            .build()
            .map_err(|error| reason(&error.to_string()).to_string())?;
        let words = rule.names.split([' ', ',', ';']);
        let words = words.filter(|word| !word.is_empty()).map(wildcard::regex);
        let words = words.collect::<Vec<_>>().join("|");
        let names = (!words.is_empty()).then(|| {
            let names = RegexBuilder::new(&words).case_insensitive(true).build();
            names.map_err(|error| reason(&error.to_string()).to_string())
        });
        Ok(Finder {
            text,
            replace: rule.replace.clone(),
            expands: rule.regex,
            names: names.transpose()?,
            hidden,
            most: MOST_PLACES,
            progress,
            stop,
        })
    }

    pub fn find(&self, root: &Path) -> io::Result<Option<Found>> {
        root.read_dir()?;
        let counts = Counts {
            left_out: AtomicUsize::new(0),
            places: AtomicUsize::new(0),
            matched: AtomicUsize::new(0),
            more: AtomicBool::new(false),
        };
        let files = self.files(root, &counts);
        let whole = files.iter().map(|(_, size)| size).sum();
        self.progress.whole.store(whole, Ordering::Relaxed);
        let ends = || self.stopped() || counts.more.load(Ordering::Relaxed);
        let mut files = on_threads(files, &ends, |(path, size)| {
            let found = self.look(path, &counts);
            self.progress.done.fetch_add(size, Ordering::Relaxed);
            found
        });
        files.sort_unstable_by(|a, b| a.0.path.cmp(&b.0.path));
        let mut seen = HashSet::new();
        files.retain(|(_, id)| seen.insert(*id));
        Ok((!self.stopped()).then(|| Found {
            files: files.into_iter().map(|(file, _)| file).collect(),
            left_out: counts.left_out.into_inner(),
            more: counts.more.into_inner(),
        }))
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn files(&self, root: &Path, counts: &Counts) -> Vec<(PathBuf, u64)> {
        let mut files = Vec::new();
        let walk = WalkDir::new(root).same_file_system(true).into_iter();
        for step in walk.filter_entry(|entry| enters(entry, self.hidden)) {
            if self.stopped() {
                break;
            }
            let is_named = |name: &str| self.names.as_ref().is_none_or(|re| re.is_match(name));
            let file = step.and_then(|entry| {
                let named = is_named(&entry.file_name().to_string_lossy());
                if !named || !entry.file_type().is_file() {
                    return Ok(None);
                }
                Ok(Some((entry.metadata()?.len(), entry.into_path())))
            });
            match file {
                Ok(None) => {}
                Ok(Some((size, path))) => {
                    self.progress.files.fetch_add(1, Ordering::Relaxed);
                    files.extend((1..=MOST_BYTES).contains(&size).then_some((path, size)));
                }
                Err(_) => {
                    counts.left_out.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        files
    }

    fn look(&self, path: PathBuf, counts: &Counts) -> Option<(Match, (u64, u64))> {
        let left_out = || {
            counts.left_out.fetch_add(1, Ordering::Relaxed);
        };
        if not_downloaded(&path) {
            left_out();
            return None;
        }
        let text = whole_text(&path).inspect_err(|_| left_out()).ok()??;
        if !self.text.is_match(&text) {
            return None;
        }
        drop(text);
        let id = Stamp::of(&path).inspect_err(|_| left_out()).ok()?.id;
        let places = match TextFile::open_exact(&path, MOST_BYTES) {
            Ok((file, text)) => Ok((file.print(), self.places(&text, counts))),
            Err(why) => Err(why),
        };
        if places.as_ref().is_ok_and(|(_, places)| places.is_empty()) {
            return None;
        }
        Some((Match { path, places }, id))
    }

    fn places(&self, text: &str, counts: &Counts) -> Vec<Place> {
        let mut places = Vec::new();
        let (mut line, mut counted) = (1, 0);
        for found in self.text.captures_iter(text) {
            let Some(whole) = found.get(0) else { continue };
            if self.stopped() || !counts.have_room(self.most) {
                break;
            }
            let mut new = String::new();
            match self.expands {
                true => found.expand(&self.replace, &mut new),
                false => new.push_str(&self.replace),
            }
            if new == whole.as_str() {
                continue;
            }
            let at = whole.start();
            let passed = text.as_bytes()[counted..at].iter();
            line += passed.filter(|byte| **byte == b'\n').count();
            counted = at;
            counts.places.fetch_add(1, Ordering::Relaxed);
            let size = whole.len() + new.len();
            counts.matched.fetch_add(size, Ordering::Relaxed);
            let (before, after) = around(text, whole.range());
            places.push(Place {
                swap: Swap {
                    at,
                    len: whole.len(),
                    text: new,
                },
                line,
                before,
                old: text[at..text.floor_char_boundary(whole.end().min(at + AROUND))].into(),
                after,
            });
        }
        places
    }
}

impl Counts {
    fn have_room(&self, most: usize) -> bool {
        let full = self.places.load(Ordering::Relaxed) >= most
            || self.matched.load(Ordering::Relaxed) >= MOST_MATCHED;
        if full {
            self.more.store(true, Ordering::Relaxed);
        }
        !full
    }
}

fn around(text: &str, range: std::ops::Range<usize>) -> (String, String) {
    let from = text.ceil_char_boundary(range.start.saturating_sub(AROUND));
    let to = text.floor_char_boundary((range.end + AROUND).min(text.len()));
    let ends = ['\r', '\n'];
    let before = &text[from..range.start];
    let before = before.rsplit(ends).next().unwrap_or(before);
    let after = &text[range.end..to];
    let after = after.split(ends).next().unwrap_or(after);
    (before.into(), after.into())
}
