use std::time::{Duration, Instant};

use oryn_words::later;

use crate::location::Location;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spring {
    Never,
    Short,
    #[default]
    Normal,
    Long,
}

impl Spring {
    pub(crate) const ALL: [(&'static str, Spring); 4] = [
        (later!("After 0.4 seconds"), Spring::Short),
        (later!("After 0.7 seconds"), Spring::Normal),
        (later!("After 1.2 seconds"), Spring::Long),
        (later!("Never"), Spring::Never),
    ];

    fn delay(self) -> Option<Duration> {
        let delay = match self {
            Spring::Never => return None,
            Spring::Short => 400,
            Spring::Normal => 700,
            Spring::Long => 1200,
        };
        Some(Duration::from_millis(delay))
    }
}

#[derive(Default)]
pub(crate) struct Hover(Option<(Location, Option<Instant>)>);

impl Hover {
    pub fn is_due(&mut self, path: Option<Location>, spring: Spring, now: Instant) -> bool {
        let (Some(path), Some(delay)) = (path, spring.delay()) else {
            self.0 = None;
            return false;
        };
        match &mut self.0 {
            Some((over, due)) if *over == path => due.take_if(|due| *due <= now).is_some(),
            hover => {
                *hover = Some((path, Some(now + delay)));
                false
            }
        }
    }

    pub fn next(&self) -> Option<Instant> {
        self.0.as_ref()?.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_due_once_and_another_one_starts_again() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut hover = Hover::default();
        let mut due = |path: &str, spring, ms| {
            let path = (!path.is_empty()).then(|| Location::from(path));
            (hover.is_due(path, spring, at(ms)), hover.next())
        };
        for (spring, delay) in [
            (Spring::Short, 400),
            (Spring::Normal, 700),
            (Spring::Long, 1200),
        ] {
            assert_eq!(due("/a", spring, 0), (false, Some(at(delay))));
            assert_eq!(due("/a", spring, delay - 1), (false, Some(at(delay))));
            assert_eq!(due("/b", spring, delay), (false, Some(at(2 * delay))));
            assert_eq!(due("/b", spring, 2 * delay), (true, None));
            assert_eq!(due("/b", spring, 9 * delay), (false, None));
            assert_eq!(due("", spring, 9 * delay), (false, None));
            assert_eq!(due("/b", Spring::Never, 0), (false, None));
        }
    }
}
