use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStep {
    Connecting,
    Downloading,
    Checking,
    Installing,
    Restarting,
}

impl UpdateStep {
    const ALL: [Self; 5] = [
        Self::Connecting,
        Self::Downloading,
        Self::Checking,
        Self::Installing,
        Self::Restarting,
    ];
}

#[derive(Debug, Default)]
pub struct UpdateProgress {
    step: AtomicU8,
    done: AtomicU64,
    total: AtomicU64,
}

impl UpdateProgress {
    pub fn enter(&self, step: UpdateStep) {
        self.step.store(step as u8, Ordering::Relaxed);
    }

    pub fn step(&self) -> UpdateStep {
        UpdateStep::ALL[self.step.load(Ordering::Relaxed) as usize]
    }

    pub fn expect_bytes(&self, total: Option<u64>) {
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total.unwrap_or(0), Ordering::Relaxed);
        self.enter(UpdateStep::Downloading);
    }

    pub fn add_bytes(&self, count: u64) {
        self.done.fetch_add(count, Ordering::Relaxed);
    }

    pub fn bytes_done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    pub fn bytes_total(&self) -> Option<u64> {
        Some(self.total.load(Ordering::Relaxed)).filter(|total| *total > 0)
    }

    pub fn fraction(&self) -> Option<f32> {
        match self.step() {
            UpdateStep::Connecting => Some(0.0),
            UpdateStep::Downloading => self
                .bytes_total()
                .map(|total| (self.bytes_done() as f64 / total as f64).min(1.0) as f32),
            UpdateStep::Checking | UpdateStep::Installing | UpdateStep::Restarting => Some(1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_update_is_connecting() {
        let progress = UpdateProgress::default();
        assert_eq!(progress.step(), UpdateStep::Connecting);
        assert_eq!(progress.fraction(), Some(0.0));
    }

    #[test]
    fn every_step_reads_back() {
        let progress = UpdateProgress::default();
        for step in UpdateStep::ALL {
            progress.enter(step);
            assert_eq!(progress.step(), step);
        }
        assert_eq!(progress.fraction(), Some(1.0));
    }

    #[test]
    fn a_download_counts_its_bytes() {
        let progress = UpdateProgress::default();
        progress.expect_bytes(Some(200));
        progress.add_bytes(20);
        progress.add_bytes(30);
        assert_eq!(progress.step(), UpdateStep::Downloading);
        assert_eq!(
            (progress.bytes_done(), progress.bytes_total()),
            (50, Some(200))
        );
        assert_eq!(progress.fraction(), Some(0.25));
        progress.add_bytes(900);
        assert_eq!(progress.fraction(), Some(1.0));
    }

    #[test]
    fn a_download_of_unknown_size_has_no_fraction() {
        let progress = UpdateProgress::default();
        progress.expect_bytes(None);
        progress.add_bytes(5);
        assert_eq!((progress.bytes_done(), progress.bytes_total()), (5, None));
        assert_eq!(progress.fraction(), None);
    }
}
