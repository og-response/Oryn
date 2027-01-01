//! A search that goes on, on a thread of its own.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use organza::Ui;

use super::Hunt;
use crate::{Hit, Searched};

/// The least time from one batch of results to the next. Each is put in order
/// with all that came before it.
const BATCH: Duration = Duration::from_millis(100);
const MANY: usize = 10_000;

/// It stops when this goes.
pub struct Running {
    pub ticket: u32,
    stop: Arc<AtomicBool>,
    /// What it has found and the window has not got.
    found: Arc<Mutex<Vec<Hit>>>,
    /// When the window got something last.
    taken: Option<Instant>,
    passed: usize,
}

impl Running {
    /// The search with this ticket, and what is to be done for it on a thread. That
    /// calls `wake` when there is something to take after there was nothing. It
    /// returns nothing if the search broke.
    pub fn new(
        ticket: u32,
        hunt: Hunt,
        wake: fn(),
    ) -> (Running, impl FnOnce() -> Option<Searched>) {
        let running = Running {
            ticket,
            stop: Arc::default(),
            found: Arc::default(),
            taken: None,
            passed: 0,
        };
        let (stop, found) = (running.stop.clone(), running.found.clone());
        let work = move || {
            let mut pass_on = |hit| {
                let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
                found.push(hit);
                if found.len() == 1 {
                    wake();
                }
            };
            catch_unwind(AssertUnwindSafe(|| hunt(&stop, &mut pass_on))).ok()
        };
        (running, work)
    }

    /// What it has found since the last time.
    pub fn take(&self) -> Vec<Hit> {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *found)
    }

    /// The same, but nothing if it is too soon for more. A frame comes when it is not.
    pub fn take_when_due(&mut self, ui: &mut Ui, now: Instant) -> Vec<Hit> {
        let wait = BATCH * (1 + self.passed / MANY) as u32;
        if let Some(due) = self
            .taken
            .map(|taken| taken + wait)
            .filter(|&due| now < due)
        {
            ui.wake_at(due);
            return Vec::new();
        }
        let found = self.take();
        if !found.is_empty() {
            self.taken = Some(now);
            self.passed += found.len();
        }
        found
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;

    #[test]
    fn results_come_in_batches() {
        let hunt = |_: &AtomicBool, on_hit: &mut dyn FnMut(Hit)| {
            (0..3).for_each(|_| on_hit(Hit::default()));
            Searched::default()
        };
        let (mut running, work) = Running::new(1, Box::new(hunt), || {});
        work();
        let text = Box::new(FakeText::default());
        let mut ui = Ui::new(text, size(100., 100.), 1., div());
        let start = Instant::now();
        assert_eq!(running.take_when_due(&mut ui, start).len(), 3);
        running.found.lock().unwrap().push(Hit::default());
        let soon = start + BATCH / 2;
        assert!(running.take_when_due(&mut ui, soon).is_empty());
        assert_eq!(running.take_when_due(&mut ui, start + BATCH).len(), 1);
    }

    #[test]
    fn batches_come_less_often_when_there_are_many_results() {
        let hunt = |_: &AtomicBool, on_hit: &mut dyn FnMut(Hit)| {
            (0..MANY).for_each(|_| on_hit(Hit::default()));
            Searched::default()
        };
        let (mut running, work) = Running::new(1, Box::new(hunt), || {});
        work();
        let text = Box::new(FakeText::default());
        let mut ui = Ui::new(text, size(100., 100.), 1., div());
        let start = Instant::now();
        assert_eq!(running.take_when_due(&mut ui, start).len(), MANY);
        running.found.lock().unwrap().push(Hit::default());
        assert!(running.take_when_due(&mut ui, start + BATCH).is_empty());
        let late = start + BATCH * 2;
        assert_eq!(running.take_when_due(&mut ui, late).len(), 1);
    }
}
