use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;

use unicode_normalization::UnicodeNormalization;

use super::ask::{records, Look};

const GIT: &str = ".git";
const LONGEST_LINK: u64 = 16 * 1024;
const MOST_REMOTES: usize = 4;
const HAS_ONE_SPELLING: bool = cfg!(target_os = "macos");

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
pub struct Head {
    pub branch: String,
    pub detached: bool,
    pub first: bool,
    pub upstream: bool,
    pub ahead: u32,
    pub behind: u32,
}

impl Head {
    pub(super) fn take(&mut self, head: &str) {
        const SHORT: usize = 7;
        let Some((name, value)) = head.split_once(' ') else {
            return;
        };
        match name {
            "branch.oid" => {
                self.first = value == "(initial)";
                self.branch = value.chars().take(SHORT).collect();
            }
            "branch.head" if value == "(detached)" => self.detached = true,
            "branch.head" => self.branch = value.into(),
            "branch.ab" => {
                self.upstream = true;
                let mut counts = value.split(' ').map(|count| {
                    let count = count.trim_start_matches(['+', '-']);
                    count.parse().unwrap_or(0)
                });
                self.ahead = counts.next().unwrap_or(0);
                self.behind = counts.next().unwrap_or(0);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderState {
    pub head: Head,
    pub marks: HashMap<String, Mark>,
    pub all_new: bool,
    pub ignored: HashSet<String>,
}

impl FolderState {
    pub fn with_both_spellings(mut self) -> FolderState {
        if HAS_ONE_SPELLING {
            let other = |name: &str| name.nfd().collect::<String>();
            let marks = self.marks.iter().filter(|(name, _)| !name.is_ascii());
            let marks: Vec<_> = marks.map(|(name, mark)| (other(name), *mark)).collect();
            self.marks.extend(marks);
            let ignored = self.ignored.iter().filter(|name| !name.is_ascii());
            let ignored: Vec<_> = ignored.map(|name| other(name)).collect();
            self.ignored.extend(ignored);
        }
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

    pub fn places(&self) -> Vec<PathBuf> {
        let common = short(&self.git.join("commondir"));
        let common = common.map(|link| self.git.join(link.trim()));
        let common = common.unwrap_or_else(|| self.git.clone());
        let head = short(&self.git.join("HEAD")).unwrap_or_default();
        let branch = head.trim().strip_prefix("ref: refs/heads/");
        let group = branch.and_then(|branch| Path::new(branch).parent());
        let group = group.unwrap_or(Path::new(""));
        let refs = common.join("refs");
        let remotes = refs.join("remotes");
        let mut names: Vec<_> = std::fs::read_dir(&remotes)
            .into_iter()
            .flatten()
            .filter_map(|remote| Some(remote.ok()?.path()))
            .take(MOST_REMOTES)
            .collect();
        if names.is_empty() {
            names.push(remotes);
        }
        let near = names.into_iter().filter_map(|remote| {
            let place = remote.join(group);
            let mut near = place.ancestors().take_while(|near| near.starts_with(&refs));
            near.find(|near| near.is_dir()).map(Path::to_path_buf)
        });
        let mut places = vec![self.git.clone()];
        for place in near {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        places
    }

    pub fn state(&self, folder: &Path, stop: &AtomicBool) -> Option<FolderState> {
        let folder = folder.canonicalize().ok()?;
        let below = folder.strip_prefix(&self.top).ok()?;
        let mut reader = Reader::new(below)?;
        let look = Look::new(&folder, stop)?;
        let mut ask = |ignored: &str| {
            let mut command = look.command();
            command.args([
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=normal",
                "--ignore-submodules=dirty",
                "--no-renames",
                ignored,
                "--",
                ".",
            ]);
            let code = look.read(command, |out| {
                records(out, &mut |record| reader.take(record))
            })?;
            (code == 0).then_some(reader.state.all_new)
        };
        if ask("--ignored=no")? {
            ask("--ignored=traditional")?;
        }
        Some(reader.state)
    }
}

fn git_folder(top: &Path) -> Option<PathBuf> {
    let git = top.join(GIT);
    let facts = git.metadata().ok()?;
    if facts.is_dir() {
        return git.join("HEAD").exists().then_some(git);
    }
    let link = short(&git)?;
    let there = top.join(link.strip_prefix("gitdir:")?.trim());
    there.join("HEAD").exists().then_some(there)
}

fn short(file: &Path) -> Option<String> {
    let facts = file.metadata().ok()?;
    let is_short = facts.is_file() && facts.len() <= LONGEST_LINK;
    is_short.then(|| std::fs::read_to_string(file).ok())?
}

fn in_one_spelling(path: &str) -> String {
    match HAS_ONE_SPELLING {
        true => path.nfc().collect(),
        false => path.into(),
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
            below: in_one_spelling(&path),
            state: FolderState::default(),
        })
    }

    fn take(&mut self, record: &str) {
        let Some((kind, rest)) = record.split_once(' ') else {
            return;
        };
        let after = |count: usize| rest.splitn(count + 1, ' ').nth(count);
        match kind {
            "#" => self.state.head.take(rest),
            "?" => self.mark(rest, Mark::New),
            "!" => self.ignore(rest),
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

    fn ignore(&mut self, path: &str) {
        let path = in_one_spelling(path);
        let name = path.strip_prefix(&self.below).unwrap_or_default();
        let name = name.strip_suffix('/').unwrap_or(name);
        if !name.is_empty() && !name.contains('/') {
            self.state.ignored.insert(name.into());
        }
    }

    fn mark(&mut self, path: &str, mark: Mark) {
        let path = in_one_spelling(path);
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

pub(super) fn mark_of(states: &str) -> Mark {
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
