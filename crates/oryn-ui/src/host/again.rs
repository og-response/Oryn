use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::system::folded;
use crate::{FoundHit, Hit, LookAgain, Went};

pub fn look_again(asked: LookAgain) -> Vec<FoundHit> {
    let LookAgain {
        folder,
        here,
        found,
        went,
        ..
    } = asked;
    let ways = Ways::new(&went);
    let root = PathBuf::from(folded(folder.here().unwrap_or_default()));
    let mut seen = HashSet::new();
    let look = |found: FoundHit| {
        let was_there = found.there;
        let (mut now, moved) = ways.follow(found);
        let parent = PathBuf::from(folded(now.hit.parent.here().unwrap_or_default()));
        let is_below = if here {
            parent == root
        } else {
            parent.starts_with(&root)
        };
        now.there = !now.thrown && (is_below || was_there && !moved) && read(&mut now.hit);
        now.there = now.there && seen.insert(parent.join(folded(&now.hit.name)));
        now
    };
    found.into_iter().map(look).collect()
}

struct Ways<'a> {
    went: &'a [Went],
    from: HashMap<&'a Path, Vec<usize>>,
}

impl<'a> Ways<'a> {
    fn new(went: &'a [Went]) -> Ways<'a> {
        let mut from: HashMap<&Path, Vec<usize>> = HashMap::new();
        for (index, way) in went.iter().enumerate() {
            from.entry(&way.from).or_default().push(index);
        }
        Ways { went, from }
    }

    fn next(&self, path: &Path, after: usize) -> Option<usize> {
        let ways = path.ancestors().filter_map(|above| self.from.get(above));
        let next = ways.filter_map(|ways| ways.get(ways.partition_point(|&way| way < after)));
        next.min().copied()
    }

    fn follow(&self, mut found: FoundHit) -> (FoundHit, bool) {
        if self.went.is_empty() {
            return (found, false);
        }
        let Some(start) = path_of(&found.hit) else {
            return (found, false);
        };
        let (mut path, mut after) = (start.clone(), 0);
        while let Some(index) = self.next(&path, after) {
            let way = &self.went[index];
            path = match path.strip_prefix(&way.from) {
                Ok(rest) if !rest.as_os_str().is_empty() => way.to.join(rest),
                _ => way.to.clone(),
            };
            found.thrown = way.thrown;
            after = index + 1;
        }
        let moved = path != start;
        if moved && let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            let name = name.to_string_lossy().into_owned();
            found.hit.parent = parent.into();
            let was_dotted = found.hit.name.starts_with('.');
            found.hit.hidden = name.starts_with('.') || found.hit.hidden && !was_dotted;
            found.hit.name = name;
        }
        (found, moved)
    }
}

fn path_of(hit: &Hit) -> Option<PathBuf> {
    Some(hit.parent.local()?.join(&hit.name))
}

fn read(hit: &mut Hit) -> bool {
    let Some(path) = path_of(hit) else {
        return false;
    };
    let facts = match fs::symlink_metadata(&path) {
        Ok(facts) => facts,
        Err(error) => {
            let gone = [ErrorKind::NotFound, ErrorKind::NotADirectory];
            return !gone.contains(&error.kind());
        }
    };
    hit.link = facts.is_symlink();
    hit.folder = facts.is_dir() || hit.link && path.is_dir();
    hit.size = if facts.is_dir() {
        hit.size
    } else {
        facts.len()
    };
    if let Ok(modified) = facts.modified() {
        hit.modified = match modified.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_secs() as i64,
            Err(before) => -(before.duration().as_secs() as i64),
        };
    }
    true
}
