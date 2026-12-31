use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::pace::Pause;
use super::reach::{Disks, Reach};

pub const GRACE: Duration = Duration::from_secs(2);

struct Ticket {
    number: u64,
    undoable: bool,
    reach: Option<Arc<Reach>>,
    disks: Option<Arc<Disks>>,
    asked: Instant,
    waits: bool,
    ended: bool,
    stop: Arc<AtomicBool>,
    pause: Arc<Pause>,
}

impl Ticket {
    fn is_unknown(&self) -> bool {
        self.disks.is_none() && self.asked.elapsed() < GRACE
    }

    fn is_large(&self) -> bool {
        self.disks.as_ref().is_some_and(|disks| !disks.is_empty())
    }
}

#[derive(Default)]
struct Line {
    last: u64,
    closed: bool,
    tickets: Vec<Ticket>,
}

impl Line {
    fn find(&mut self, number: u64) -> Option<&mut Ticket> {
        let mut tickets = self.tickets.iter_mut();
        tickets.find(|ticket| ticket.number == number)
    }

    fn before(&self, number: u64) -> impl Iterator<Item = &Ticket> {
        let tickets = self.tickets.iter();
        tickets.take_while(move |ticket| ticket.number < number)
    }
}

#[derive(Default)]
pub struct Queue {
    line: Mutex<Line>,
    moved: Condvar,
}

pub struct Turn<'a> {
    queue: &'a Queue,
    pub number: u64,
    pub stop: Arc<AtomicBool>,
}

impl Queue {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn join(&self, undoable: bool) -> (u64, Arc<AtomicBool>) {
        let mut line = self.line();
        line.last += 1;
        let (number, stop) = (line.last, Arc::<AtomicBool>::default());
        line.tickets.push(Ticket {
            number,
            undoable,
            reach: None,
            disks: None,
            asked: Instant::now(),
            waits: true,
            ended: false,
            stop: stop.clone(),
            pause: Arc::default(),
        });
        (number, stop)
    }

    pub fn turn(&self, number: u64, stop: Arc<AtomicBool>) -> Turn<'_> {
        Turn {
            queue: self,
            number,
            stop,
        }
    }

    pub fn stop(&self, number: u64) {
        if let Some(ticket) = self.line().find(number) {
            ticket.stop.store(true, Ordering::SeqCst);
        }
        self.moved.notify_all();
    }

    pub fn pause(&self, number: u64, on: bool) {
        if let Some(ticket) = self.line().find(number) {
            ticket.pause.set(on);
        }
        self.moved.notify_all();
    }

    pub fn is_busy(&self) -> bool {
        self.line().tickets.iter().any(|ticket| !ticket.ended)
    }

    pub fn waiting(&self) -> usize {
        let line = self.line();
        line.tickets.iter().filter(|ticket| ticket.waits).count()
    }

    pub fn close(&self) {
        let mut line = self.line();
        line.closed = true;
        for ticket in &line.tickets {
            ticket.stop.store(true, Ordering::SeqCst);
        }
        drop(line);
        self.moved.notify_all();
    }

    pub fn wait_until_empty(&self, end: Instant) {
        let mut line = self.line();
        while !line.tickets.is_empty() {
            let Some(left) = end.checked_duration_since(Instant::now()) else {
                return;
            };
            let waited = self.moved.wait_timeout(line, left);
            line = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn wait(&self, holds: impl Fn(&Line) -> bool) -> bool {
        let mut line = self.line();
        loop {
            if line.closed {
                return false;
            }
            if !holds(&line) {
                return true;
            }
            let waited = if line.tickets.iter().any(Ticket::is_unknown) {
                let waited = self.moved.wait_timeout(line, GRACE / 20);
                waited.unwrap_or_else(PoisonError::into_inner).0
            } else {
                let waited = self.moved.wait(line);
                waited.unwrap_or_else(PoisonError::into_inner)
            };
            line = waited;
        }
    }
}

impl Turn<'_> {
    pub fn pause(&self) -> Arc<Pause> {
        let mut line = self.queue.line();
        let own = line.find(self.number).map(|own| own.pause.clone());
        own.unwrap_or_default()
    }

    pub fn wait_for_small_ones(&self) -> bool {
        self.queue.wait(|line| {
            let mut before = line.before(self.number);
            before.any(|t| t.undoable && (t.reach.is_none() || t.is_unknown() || !t.is_large()))
        })
    }

    pub fn follows_later_than(&self, job: u64) -> bool {
        let line = self.queue.line();
        let mut before = line.before(self.number);
        before.any(|ticket| ticket.undoable && !ticket.ended && ticket.number > job)
    }

    pub fn claim(&self, reach: Reach) {
        if let Some(ticket) = self.queue.line().find(self.number) {
            ticket.reach = Some(Arc::new(reach));
        }
        self.queue.moved.notify_all();
    }

    pub fn begin(&self, disks: Disks) -> bool {
        let (queue, number, disks) = (self.queue, self.number, Arc::new(disks));
        if let Some(ticket) = queue.line().find(number) {
            ticket.disks = Some(disks.clone());
        }
        queue.moved.notify_all();
        let stopped = || self.stop.load(Ordering::SeqCst);
        let unknown = |line: &Line| line.before(number).any(|ticket| ticket.reach.is_none());
        if !queue.wait(|line| !stopped() && unknown(line)) {
            return false;
        }
        let met = self.met();
        let goes = queue.wait(|line| {
            !stopped()
                && line.before(number).any(|ticket| {
                    let same_disk = || match &ticket.disks {
                        Some(other) => disks.meets(other),
                        None => !disks.is_empty() && ticket.is_unknown(),
                    };
                    met.contains(&ticket.number) || !ticket.pause.is_on() && same_disk()
                })
        });
        if let Some(ticket) = queue.line().find(number) {
            ticket.waits = false;
        }
        goes && !stopped()
    }

    pub fn end(&self) {
        if let Some(ticket) = self.queue.line().find(self.number) {
            ticket.ended = true;
        }
    }

    fn met(&self) -> Vec<u64> {
        let mut line = self.queue.line();
        let own = line.find(self.number).and_then(|own| own.reach.clone());
        let before = line.before(self.number);
        let before: Vec<_> = before.map(|t| (t.number, t.reach.clone())).collect();
        drop(line);
        let own = own.unwrap_or_default();
        let met = |reach: Option<Arc<Reach>>| reach.is_some_and(|reach| own.meets(&reach));
        let met = before
            .into_iter()
            .filter_map(|(n, reach)| met(reach).then_some(n));
        met.collect()
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut line = self.queue.line();
        line.tickets.retain(|ticket| ticket.number != self.number);
        drop(line);
        self.queue.moved.notify_all();
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
