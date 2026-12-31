use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

struct State<T> {
    waiting: Vec<T>,
    busy: usize,
}

pub struct Queue<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

impl<T> Queue<T> {
    pub fn new(first: T) -> Queue<T> {
        Queue {
            state: Mutex::new(State {
                waiting: vec![first],
                busy: 0,
            }),
            changed: Condvar::new(),
        }
    }

    pub fn next(&self, stopped: &dyn Fn() -> bool) -> Option<Turn<'_, T>> {
        let mut state = self.lock();
        loop {
            if stopped() {
                return None;
            }
            if let Some(work) = state.waiting.pop() {
                state.busy += 1;
                return Some(Turn {
                    queue: self,
                    work: Some(work),
                    more: Vec::new(),
                });
            }
            if state.busy == 0 {
                return None;
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Turn<'a, T> {
    queue: &'a Queue<T>,
    work: Option<T>,
    more: Vec<T>,
}

impl<T> Turn<'_, T> {
    pub fn take(&mut self) -> Option<T> {
        self.work.take()
    }

    pub fn add(&mut self, work: T) {
        self.more.push(work);
    }

    pub fn share(&self, work: T, most: usize) -> Option<T> {
        let mut state = self.queue.lock();
        if state.waiting.len() >= most {
            return Some(work);
        }
        state.waiting.push(work);
        drop(state);
        self.queue.changed.notify_one();
        None
    }
}

impl<T> Drop for Turn<'_, T> {
    fn drop(&mut self) {
        let mut state = self.queue.lock();
        let has_more = !self.more.is_empty();
        state.waiting.append(&mut self.more);
        state.busy -= 1;
        let is_last = state.busy == 0;
        drop(state);
        if has_more || is_last {
            self.queue.changed.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread;

    #[test]
    fn shared_work_waits_before_the_turn_ends_but_no_more_than_fits() {
        let queue = Queue::new(1);
        let turn = queue.next(&|| false).unwrap();
        let left = [2, 3, 4].map(|work| turn.share(work, 2));
        assert_eq!(left, [None, None, Some(4)]);
        let mut other = queue.next(&|| false).unwrap();
        assert_eq!(other.take(), Some(3));
        assert_eq!(turn.share(4, 2), None);
    }

    #[test]
    fn work_that_makes_more_work_is_all_done_once() {
        let (queue, done) = (Queue::new(0u32), AtomicUsize::new(0));
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while let Some(mut turn) = queue.next(&|| false) {
                        let depth = turn.take().unwrap();
                        assert_eq!(turn.take(), None);
                        if depth < 9 {
                            turn.add(depth + 1);
                            turn.add(depth + 1);
                        }
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        assert_eq!(done.into_inner(), 1023);
    }

    #[test]
    fn a_stopped_queue_gives_nothing() {
        let (queue, stop) = (Queue::new(1), AtomicBool::new(false));
        let stopped = || stop.load(Ordering::Relaxed);
        let mut turn = queue.next(&stopped).unwrap();
        turn.add(2);
        stop.store(true, Ordering::Relaxed);
        drop(turn);
        assert!(queue.next(&stopped).is_none());
    }

    #[test]
    fn work_that_panics_does_not_hold_the_others() {
        let queue = Queue::new(1);
        let broken = catch_unwind(AssertUnwindSafe(|| {
            let _turn = queue.next(&|| false);
            panic!("it breaks");
        }));
        assert!(broken.is_err());
        assert!(queue.next(&|| false).is_none());
    }
}
