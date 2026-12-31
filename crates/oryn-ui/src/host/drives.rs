use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::browser::{Answer, Outbox};
use crate::Disk;

const REST: Duration = Duration::from_secs(10);

pub trait Drives: Send + Sync {
    fn list(&self) -> Vec<(String, PathBuf)>;

    fn room(&self, drive: &Path) -> Option<Disk>;
}

pub fn drives() -> Vec<(String, PathBuf)> {
    let disks = organza_files::disks().into_iter();
    disks.map(|disk| (disk.name, disk.path)).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Drive {
    pub name: String,
    pub path: PathBuf,
    pub room: Option<Disk>,
}

pub(super) struct Board {
    source: Option<Arc<dyn Drives>>,
    pub known: Vec<Drive>,
    asked: BTreeSet<PathBuf>,
    listing: bool,
    looked: Option<Instant>,
    stale: bool,
}

impl Board {
    pub fn new(name: String, path: PathBuf) -> Board {
        let room = None;
        Board {
            source: None,
            known: vec![Drive { name, path, room }],
            asked: BTreeSet::new(),
            listing: false,
            looked: None,
            stale: false,
        }
    }

    pub fn begin(&mut self, source: Option<Arc<dyn Drives>>) {
        self.source = source;
    }

    pub fn expire(&mut self) {
        self.stale = true;
    }

    pub fn look_at_once(&mut self) {
        self.looked = None;
    }

    pub fn look(&mut self, outbox: &Outbox, now: Instant) -> Option<Instant> {
        let source = self.source.clone()?;
        let next = self.looked.map(|looked| looked + REST);
        if let Some(next) = next.filter(|next| now < *next) {
            return self.stale.then_some(next);
        }
        self.looked = Some(now);
        self.stale = false;
        for drive in 0..self.known.len() {
            self.ask(outbox, drive);
        }
        if !self.listing {
            self.listing = true;
            outbox.start(move |_| Answer::Drives(source.list()));
        }
        None
    }

    fn ask(&mut self, outbox: &Outbox, drive: usize) {
        let path = &self.known[drive].path;
        if let Some(source) = self.source.clone()
            && self.asked.insert(path.clone())
        {
            let path = path.clone();
            outbox.start(move |_| {
                let room = source.room(&path);
                Answer::Room(path, room)
            });
        }
    }

    pub fn listed(&mut self, outbox: &Outbox, drives: Vec<(String, PathBuf)>) -> bool {
        self.listing = false;
        let old = std::mem::take(&mut self.known);
        let known = drives.into_iter().map(|(name, path)| {
            let mut same = old.iter().filter(|old| old.name == name);
            let same = same.find(|old| old.path == path);
            let room = same.and_then(|old| old.room);
            Drive { name, path, room }
        });
        self.known = known.collect();
        for drive in 0..self.known.len() {
            let Drive { name, path, .. } = &self.known[drive];
            if !old.iter().any(|old| old.path == *path && old.name == *name) {
                self.ask(outbox, drive);
            }
        }
        self.known != old
    }

    pub fn measured(&mut self, path: &Path, room: Option<Disk>) -> bool {
        self.asked.remove(path);
        let drive = self.known.iter_mut().find(|drive| drive.path == path);
        drive.is_some_and(|drive| std::mem::replace(&mut drive.room, room) != room)
    }
}

#[cfg(test)]
#[path = "drives_tests.rs"]
mod tests;
