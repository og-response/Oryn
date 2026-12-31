use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use organza_files::{Listing, Sort, SortKey};

use crate::folder::Moves;
use crate::format;
use crate::utility::{Job, JobRequest, Weight};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Due,
    Counting,
    Done,
}

#[derive(Clone, Copy, Debug, Default)]
struct Size {
    known: Option<Weight>,
    state: State,
}

struct Count {
    ticket: u32,
    asked: Vec<Option<u32>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Count {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct Sizes {
    folders: Vec<Size>,
    count: Option<Count>,
    wanted: bool,
    halted: bool,
    looked: bool,
}

impl Sizes {
    pub fn is_counting(&self) -> bool {
        self.count.is_some()
    }

    pub fn want(&mut self) {
        (self.wanted, self.halted, self.looked) = (true, false, false);
        for size in &mut self.folders {
            size.state = State::Due;
        }
    }

    pub fn halt(&mut self) {
        (self.wanted, self.halted) = (false, true);
        self.pause();
    }

    pub fn pause(&mut self) {
        self.looked &= self.count.take().is_none();
        for size in &mut self.folders {
            if size.state == State::Counting {
                size.state = State::Due;
            }
        }
    }

    pub fn look_again(&mut self) {
        self.looked = false;
    }

    pub fn begin(
        &mut self,
        ticket: &mut u32,
        always: bool,
        (folder, entries, hidden): (&str, &Listing, bool),
    ) -> Option<JobRequest> {
        let wanted = self.wanted || (always && !self.halted);
        if !wanted || self.looked || self.is_counting() {
            return None;
        }
        self.looked = true;
        self.folders.resize(entries.folders(), Size::default());
        let (mut asked, mut paths) = (Vec::new(), Vec::new());
        for (i, size) in self.folders.iter_mut().enumerate() {
            let entry = entries.get(i);
            if size.state == State::Due && (hidden || !entry.hidden) {
                size.state = State::Counting;
                asked.push(Some(i as u32));
                paths.push(Path::new(folder).join(entry.name));
            }
        }
        if paths.is_empty() {
            return None;
        }
        *ticket += 1;
        let stop = Arc::<AtomicBool>::default();
        self.count = Some(Count {
            ticket: *ticket,
            asked,
            stop: stop.clone(),
        });
        Some(JobRequest {
            ticket: *ticket,
            job: Job::WeighEach(paths),
            stop,
        })
    }

    pub fn is_for(&self, ticket: u32) -> bool {
        self.count.as_ref().is_some_and(|c| c.ticket == ticket)
    }

    pub fn take(&mut self, weights: Vec<(usize, Option<Weight>)>) {
        let Some(count) = &self.count else { return };
        for (i, known) in weights {
            let entry = count.asked.get(i).copied().flatten();
            let size = entry.and_then(|entry| self.folders.get_mut(entry as usize));
            if let Some(size) = size {
                let state = match size.state {
                    State::Counting => State::Done,
                    other => other,
                };
                *size = Size { known, state };
            }
        }
    }

    pub fn end(&mut self) {
        self.count = None;
        for size in &mut self.folders {
            if size.state == State::Counting {
                size.state = State::Done;
            }
        }
    }

    pub fn carry(&mut self, moves: &Moves, entries: &Listing) {
        let old = std::mem::take(&mut self.folders);
        if old.is_empty() {
            return;
        }
        self.folders = vec![Size::default(); entries.folders()];
        for (i, size) in (0..).zip(old) {
            let Some(to) = moves.to(i) else { continue };
            let same = moves.to_same(i, entries).is_some();
            let state = if same { size.state } else { State::Due };
            self.folders[to as usize] = Size { state, ..size };
        }
        if let Some(count) = &mut self.count {
            for asked in &mut count.asked {
                *asked = asked.and_then(|entry| moves.to(entry));
            }
        }
        self.looked = false;
    }

    pub fn bytes(&self, entry: u32) -> u64 {
        let known = self.folders.get(entry as usize).and_then(|s| s.known);
        known.map_or(0, |known| known.bytes)
    }

    pub fn words(&self, entry: u32) -> String {
        match self.folders.get(entry as usize) {
            Some(Size {
                known: Some(known), ..
            }) => known.words(),
            Some(Size {
                state: State::Counting,
                ..
            }) => "…".into(),
            _ => format::size(0),
        }
    }

    pub fn arrange(&self, order: &mut [u32], sort: Sort) {
        if sort.key != SortKey::Size || self.folders.iter().all(|size| size.known.is_none()) {
            return;
        }
        let folders = order.partition_point(|&entry| (entry as usize) < self.folders.len());
        let folders = &mut order[..folders];
        match sort.descending {
            true => folders.sort_by_key(|&entry| std::cmp::Reverse(self.bytes(entry))),
            false => folders.sort_by_key(|&entry| self.bytes(entry)),
        }
    }
}
