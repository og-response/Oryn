use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use oryn_words::tr;

use super::{Count, Deed, Desk, Outcome, Step, says};
use crate::Moment;

impl Desk {
    pub(super) fn set_dates(&self, files: &[PathBuf], at: Moment) -> Outcome {
        let deed = Deed::Date;
        let Some(dates) = &self.dates else {
            return says(deed.nothing().into());
        };
        let at = match dates.time_of(at) {
            Ok(at) => at,
            Err(why) => return says(why),
        };
        let mut progress = self.progress(deed.doing(files.len()), files.len() as u64);
        let (mut count, mut steps) = (Count::default(), Vec::new());
        for file in files {
            if !progress.at(0) {
                break;
            }
            match date_of(file).and_then(|before| Ok((before, dates.set(file, at)?))) {
                Ok((before, after)) => {
                    count.done += 1;
                    if before != after {
                        steps.push(Step::Dated {
                            path: file.clone(),
                            before,
                            after,
                        });
                    }
                }
                Err(error) => count.fail(file, None, &error),
            }
            progress.done += 1;
        }
        let outcome = Outcome {
            words: count.words(deed, files.len()),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    pub(super) fn date_back(
        &self,
        path: &Path,
        before: SystemTime,
        after: SystemTime,
    ) -> io::Result<SystemTime> {
        if date_of(path)? != after {
            return Err(io::Error::other(tr!("it changed since")));
        }
        let dates = self.dates.as_ref().ok_or(ErrorKind::Unsupported)?;
        dates.set(path, before)
    }
}

pub(super) fn date_of(path: &Path) -> io::Result<SystemTime> {
    path.symlink_metadata()?.modified()
}

#[cfg(test)]
#[path = "date_tests.rs"]
mod tests;
