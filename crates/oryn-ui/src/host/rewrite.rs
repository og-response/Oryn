use std::io;

use super::past::Step;
use super::{Count, Deed, Desk, says};
use crate::{Outcome, Rewrite};

impl Desk {
    pub(super) fn rewrite(&self, all: &[Rewrite]) -> Outcome {
        let deed = Deed::Rewrite;
        if self.utilities.is_none() {
            return says(deed.nothing().into());
        }
        let mut progress = self.progress(deed.doing(all.len()), all.len() as u64);
        let (mut count, mut steps) = (Count::default(), Vec::new());
        for file in all {
            if !progress.at(0) {
                break;
            }
            match self.rewrite_one(file) {
                Ok(back) => {
                    count.done += 1;
                    steps.push(Step::Rewritten(back));
                }
                Err(error) => count.fail(&file.path, None, &error),
            }
            progress.done += 1;
        }
        let outcome = Outcome {
            words: count.words(deed, all.len()),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    pub(super) fn rewrite_one(&self, file: &Rewrite) -> io::Result<Rewrite> {
        let utilities = self.utilities.as_ref();
        let utilities = utilities.ok_or(io::ErrorKind::Unsupported)?;
        utilities.rewrite(file).map_err(io::Error::other)
    }
}
