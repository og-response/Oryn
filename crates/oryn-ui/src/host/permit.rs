use std::path::PathBuf;

use super::{Count, Desk, says};
use crate::format::number;
use crate::system::WINDOWS;
use crate::{Change, Outcome, items};

const WHAT: &str = if WINDOWS { "attributes" } else { "permissions" };

impl Desk {
    /// Changes what may be done with the files. What cannot be changed does not keep the rest.
    pub(super) fn permit(&self, files: &[PathBuf], change: Change) -> Outcome {
        let Some(permit) = &self.permit else {
            return says(format!("This window does not change {WHAT}"));
        };
        let words = format!("Changing the {WHAT} of {}", items(files.len()));
        let mut progress = self.progress(words, 0);
        let whole = if change.contents {
            files.iter().map(|file| progress.count(file, false)).sum()
        } else {
            files.len() as u64
        };
        progress.whole = whole;
        let (mut count, mut last) = (Count::default(), None);
        for file in files {
            if !progress.at(0) {
                break;
            }
            permit(file, change, &mut |path, changed| {
                let Some(changed) = changed else {
                    return progress.at(0);
                };
                if last.as_deref() != Some(path) {
                    last = Some(path.to_path_buf());
                    progress.done += 1;
                }
                match changed {
                    Ok(()) => count.done += 1,
                    Err(error) => count.fail(path, None, &error),
                }
                progress.at(0)
            });
        }
        let left = if progress.goes_on() { 0 } else { whole };
        let all = progress.done.max(left) as usize;
        let words = match count.done {
            0 => "Nothing changed".into(),
            done if done == all => format!("Changed the {WHAT} of {}", items(all)),
            done => format!("Changed the {WHAT} of {} of {}", number(done), items(all)),
        };
        Outcome {
            words: count.with_reason(words),
            troubles: count.troubles,
            ..Outcome::default()
        }
    }
}
