use oryn_words::tr;
use std::path::PathBuf;

use super::{Count, Desk, says};
use crate::format::number;
use crate::system::WINDOWS;
use crate::{Change, Outcome};

impl Desk {
    /// Changes what may be done with the files. What cannot be changed does not keep the rest.
    pub(super) fn permit(&self, files: &[PathBuf], change: Change) -> Outcome {
        let Some(permit) = &self.permit else {
            return says(if WINDOWS {
                tr!("This window does not change attributes").into()
            } else {
                tr!("This window does not change permissions").into()
            });
        };
        let words = changing(files.len());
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
            0 => tr!("Nothing changed").into(),
            done if done == all => changed_all(all),
            done => changed_some(done, all),
        };
        Outcome {
            words: count.with_reason(words),
            troubles: count.troubles,
            ..Outcome::default()
        }
    }
}

fn changing(count: usize) -> String {
    if WINDOWS {
        tr!(
            "Changing the attributes of {count} item",
            "Changing the attributes of {count} items",
            count = count,
        )
    } else {
        tr!(
            "Changing the permissions of {count} item",
            "Changing the permissions of {count} items",
            count = count,
        )
    }
}

fn changed_all(count: usize) -> String {
    if WINDOWS {
        tr!(
            "Changed the attributes of {count} item",
            "Changed the attributes of {count} items",
            count = count,
        )
    } else {
        tr!(
            "Changed the permissions of {count} item",
            "Changed the permissions of {count} items",
            count = count,
        )
    }
}

fn changed_some(done: usize, all: usize) -> String {
    let done = number(done);
    if WINDOWS {
        tr!(
            "Changed the attributes of {done} of {count} item",
            "Changed the attributes of {done} of {count} items",
            count = all,
            done = done,
        )
    } else {
        tr!(
            "Changed the permissions of {done} of {count} item",
            "Changed the permissions of {done} of {count} items",
            count = all,
            done = done,
        )
    }
}
