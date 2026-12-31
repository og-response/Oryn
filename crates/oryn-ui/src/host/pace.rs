use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct Pause {
    on: AtomicBool,
    told: Mutex<()>,
    changed: Condvar,
}

impl Pause {
    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    pub fn set(&self, on: bool) {
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        self.on.store(on, Ordering::Release);
        drop(told);
        self.changed.notify_all();
    }

    pub fn wait(&self, stop: &AtomicBool) {
        if !self.is_on() {
            return;
        }
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        while self.is_on() && !stop.load(Ordering::Acquire) {
            let waited = self.changed.wait_timeout(told, LOOK);
            told = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

#[derive(Default)]
pub struct Limit {
    rate: AtomicU64,
    free: Mutex<Option<Instant>>,
}

impl Limit {
    pub fn set(&self, bytes: u64) {
        if self.rate.swap(bytes, Ordering::AcqRel) != bytes {
            *self.free.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }

    #[cfg(test)]
    pub fn rate(&self) -> u64 {
        self.rate.load(Ordering::Acquire)
    }

    pub fn spend(&self, bytes: u64, stop: &AtomicBool) {
        let rate = self.rate.load(Ordering::Acquire);
        if rate == 0 || bytes == 0 {
            return;
        }
        let until = self.book(Instant::now(), bytes, rate);
        while self.rate.load(Ordering::Acquire) == rate && !stop.load(Ordering::Acquire) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            thread::sleep(left.min(LOOK));
        }
    }

    fn book(&self, now: Instant, bytes: u64, rate: u64) -> Instant {
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let start = free.map_or(now, |free| free.max(now));
        let until = start + Duration::from_secs_f64(bytes as f64 / rate as f64);
        *free = Some(until);
        until
    }
}

#[derive(Default)]
pub struct Ways {
    pub checks: AtomicBool,
    pub limit: Limit,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_pause_lasts_until_it_ends_or_all_stops() {
        let (pause, stop) = (Arc::new(Pause::default()), Arc::new(AtomicBool::default()));
        pause.wait(&stop);
        for ends in [true, false] {
            pause.set(true);
            let waits = thread::spawn({
                let (pause, stop) = (pause.clone(), stop.clone());
                move || pause.wait(&stop)
            });
            thread::sleep(LOOK / 2);
            assert!(!waits.is_finished());
            if ends {
                pause.set(false);
            } else {
                stop.store(true, Ordering::Release);
            }
            waits.join().expect("it goes on");
        }
    }

    #[test]
    fn copies_share_the_limit_and_wait_for_their_turn() {
        let (limit, now) = (Limit::default(), Instant::now());
        let second = Duration::from_secs(1);
        assert_eq!(limit.book(now, 50, 100), now + second / 2);
        assert_eq!(limit.book(now, 50, 100), now + second);
        let later = now + 9 * second;
        assert_eq!(limit.book(later, 100, 100), later + second);
    }

    #[test]
    fn a_wait_ends_when_the_limit_changes_or_all_stops() {
        let (limit, stop) = (Arc::new(Limit::default()), AtomicBool::default());
        let start = Instant::now();
        limit.spend(u64::MAX, &stop);
        limit.set(1000);
        limit.spend(0, &stop);
        limit.spend(150, &stop);
        assert!(start.elapsed() >= Duration::from_millis(150));
        let waits = thread::spawn({
            let limit = limit.clone();
            move || limit.spend(1_000_000, &AtomicBool::default())
        });
        thread::sleep(LOOK / 2);
        assert!(!waits.is_finished());
        limit.set(0);
        waits.join().expect("it goes on");
        limit.set(1);
        limit.spend(1000, &AtomicBool::new(true));
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
