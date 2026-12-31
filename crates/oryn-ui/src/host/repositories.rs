use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::Repositories;
use super::browser::{Answer, Outbox, Watching};
use crate::git::GitState;

const REST: u32 = 9;
const PAUSE: Duration = Duration::from_millis(100);
const TOO_SLOW: Duration = Duration::from_secs(5);

type Watches = Vec<(PathBuf, Watching)>;

pub(super) struct Seen {
    path: String,
    stop: Arc<AtomicBool>,
    places: Vec<PathBuf>,
    watches: Watches,
    state: Option<GitState>,
    took: Duration,
}

struct Look {
    path: String,
    stop: Arc<AtomicBool>,
    watches: Watches,
    busy: bool,
    again: bool,
    given_up: bool,
    ended: Option<Instant>,
    took: Duration,
}

impl Drop for Look {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Looks {
    all: Vec<Look>,
}

impl Looks {
    pub fn want(&mut self, path: &str, git: &Arc<dyn Repositories>, outbox: &Outbox) {
        let index = self.all.iter().position(|look| look.path == path);
        let index = index.unwrap_or_else(|| {
            self.all.push(Look {
                path: path.into(),
                stop: Arc::default(),
                watches: Vec::new(),
                busy: false,
                again: false,
                given_up: false,
                ended: None,
                took: Duration::ZERO,
            });
            self.all.len() - 1
        });
        self.all[index].begin(git, outbox);
    }

    pub fn take(
        &mut self,
        seen: Seen,
        git: &Arc<dyn Repositories>,
        outbox: &Outbox,
    ) -> Option<(String, Option<GitState>)> {
        let mut looks = self.all.iter_mut();
        let look = looks.find(|look| Arc::ptr_eq(&look.stop, &seen.stop))?;
        look.busy = false;
        (look.ended, look.took) = (Some(Instant::now()), seen.took);
        look.given_up = seen.took > TOO_SLOW;
        look.watches
            .retain(|(place, _)| seen.places.contains(place));
        look.watches.extend(seen.watches);
        if std::mem::take(&mut look.again) {
            look.begin(git, outbox);
        }
        Some((seen.path, seen.state))
    }

    pub fn look_at_changed(&mut self, git: &Arc<dyn Repositories>, outbox: &Outbox) {
        for look in &mut self.all {
            let changes = look.watches.iter().filter(|(_, watch)| watch.take());
            if changes.count() > 0 {
                look.begin(git, outbox);
            }
        }
    }

    #[cfg(test)]
    pub fn is_at_rest(&self, path: &str) -> bool {
        let mut looks = self.all.iter();
        looks.any(|look| look.path == path && !look.busy)
    }

    pub fn keep(&mut self, mut open: impl FnMut(&str) -> bool) {
        self.all.retain(|look| open(&look.path));
    }
}

impl Look {
    fn begin(&mut self, git: &Arc<dyn Repositories>, outbox: &Outbox) {
        if self.given_up {
            return;
        }
        if self.busy {
            self.again = true;
            return;
        }
        self.busy = true;
        let rest = self.ended.map_or(Duration::ZERO, |ended| {
            (self.took * REST)
                .max(PAUSE)
                .saturating_sub(ended.elapsed())
        });
        let (path, stop, git) = (self.path.clone(), self.stop.clone(), git.clone());
        let watched: Vec<_> = self
            .watches
            .iter()
            .map(|(place, _)| place.clone())
            .collect();
        outbox.start(move |outbox| {
            pause(rest, &stop);
            let folder = Path::new(&path);
            let places = match stop.load(Ordering::Relaxed) {
                true => Vec::new(),
                false => git.find(folder),
            };
            let new = places.iter().filter(|place| !watched.contains(place));
            let watches = new.filter_map(|place| {
                let watch = Watching::new(place, outbox.wake)?;
                Some((place.clone(), watch))
            });
            let watches = watches.collect();
            let begun = Instant::now();
            let state = match places.is_empty() {
                true => None,
                false => git.look(folder, &stop),
            };
            Answer::Git(Seen {
                places,
                watches,
                state,
                took: begun.elapsed(),
                path,
                stop,
            })
        });
    }
}

fn pause(rest: Duration, stop: &AtomicBool) {
    let end = Instant::now() + rest;
    while !stop.load(Ordering::Relaxed) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        thread::sleep(left.min(PAUSE));
    }
}
