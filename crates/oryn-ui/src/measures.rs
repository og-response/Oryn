use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use organza_files::Listing;
use oryn_words::{later, translated};

use crate::folder::Moves;
use crate::format::clock;
use crate::group::Group;
use crate::utility::{Job, JobRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    Modified,
    Pixels,
    Length,
    Size,
}

impl Fact {
    pub(crate) const ALL: [Fact; 4] = [Fact::Modified, Fact::Pixels, Fact::Length, Fact::Size];

    pub(crate) fn label(self) -> &'static str {
        translated(match self {
            Fact::Modified => later!("Modified"),
            Fact::Pixels => later!("Dimensions"),
            Fact::Length => later!("Length"),
            Fact::Size => later!("Size"),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactSet(u8);

impl Default for FactSet {
    fn default() -> FactSet {
        let none = FactSet(0);
        none.turned(Fact::Modified).turned(Fact::Size)
    }
}

impl FactSet {
    pub fn has(self, fact: Fact) -> bool {
        self.0 & (1 << fact as u8) != 0
    }

    #[must_use]
    pub fn turned(self, fact: Fact) -> FactSet {
        FactSet(self.0 ^ (1 << fact as u8))
    }

    pub(crate) fn none() -> FactSet {
        FactSet(0)
    }

    pub(crate) fn fitting(self, room: f32, width: impl Fn(Fact) -> f32) -> FactSet {
        let mut shown = self;
        for fact in [Fact::Pixels, Fact::Length, Fact::Modified, Fact::Size] {
            let all = Fact::ALL.into_iter().filter(|&fact| shown.has(fact));
            if all.map(&width).sum::<f32>() <= room {
                break;
            }
            if shown.has(fact) {
                shown = shown.turned(fact);
            }
        }
        shown
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measure {
    pub pixels: Option<(u32, u32)>,
    pub length: Option<Duration>,
}

struct Ask {
    ticket: u32,
    entries: Vec<Option<u32>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Ask {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct Measures {
    known: HashMap<u32, Measure>,
    ask: Option<Ask>,
}

impl Measures {
    pub fn words(&self, entry: u32, fact: Fact) -> String {
        let measure = self.known.get(&entry).copied().unwrap_or_default();
        match fact {
            Fact::Pixels => measure
                .pixels
                .map(|(width, height)| format!("{width} × {height}")),
            Fact::Length => measure.length.map(clock),
            Fact::Modified | Fact::Size => None,
        }
        .unwrap_or_default()
    }

    pub fn due(&self, wanted: FactSet, near: &[u32], entries: &Listing) -> Vec<u32> {
        let (pixels, length) = (wanted.has(Fact::Pixels), wanted.has(Fact::Length));
        if self.ask.is_some() || !(pixels || length) {
            return Vec::new();
        }
        let new = near.iter().filter(|entry| !self.known.contains_key(entry));
        let measured = new.filter(|&&entry| {
            let entry = entries.get(entry as usize);
            match Group::of(entry.name, entry.folder) {
                Some(Group::Pictures) => pixels,
                Some(Group::Videos) => true,
                Some(Group::Sound) => length,
                _ => false,
            }
        });
        measured.copied().collect()
    }

    pub fn begin(&mut self, ticket: &mut u32, due: Vec<u32>, paths: Vec<PathBuf>) -> JobRequest {
        *ticket += 1;
        let stop = Arc::<AtomicBool>::default();
        self.ask = Some(Ask {
            ticket: *ticket,
            entries: due.into_iter().map(Some).collect(),
            stop: stop.clone(),
        });
        JobRequest {
            ticket: *ticket,
            job: Job::MeasureEach(paths),
            stop,
        }
    }

    pub fn is_for(&self, ticket: u32) -> bool {
        self.ask.as_ref().is_some_and(|ask| ask.ticket == ticket)
    }

    pub fn take(&mut self, measured: Vec<(usize, Measure)>) {
        let Some(ask) = &self.ask else { return };
        for (i, measure) in measured {
            if let Some(entry) = ask.entries.get(i).copied().flatten() {
                self.known.insert(entry, measure);
            }
        }
    }

    pub fn end(&mut self) {
        let asked = self
            .ask
            .take()
            .map(|mut ask| std::mem::take(&mut ask.entries));
        for entry in asked.into_iter().flatten().flatten() {
            self.known.entry(entry).or_default();
        }
    }

    pub fn carry(&mut self, moves: &Moves, entries: &Listing) {
        let known = std::mem::take(&mut self.known).into_iter();
        let same = known.filter_map(|(entry, measure)| {
            let to = moves.to_same(entry, entries)?;
            Some((to, measure))
        });
        self.known = same.collect();
        for entry in self.ask.iter_mut().flat_map(|ask| &mut ask.entries) {
            *entry = entry.and_then(|entry| moves.to_same(entry, entries));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_matters_least_goes_first_when_the_room_is_short() {
        let all = FactSet::default().turned(Fact::Pixels).turned(Fact::Length);
        let fits = |room| {
            let shown = all.fitting(room, |_| 100.);
            Fact::ALL.map(|fact| shown.has(fact))
        };
        assert_eq!(fits(400.), [true; 4]);
        assert_eq!(fits(399.), [true, false, true, true]);
        assert_eq!(fits(200.), [true, false, false, true]);
        assert_eq!(fits(100.), [false, false, false, true]);
        assert_eq!(fits(50.), [false; 4]);
    }
}
