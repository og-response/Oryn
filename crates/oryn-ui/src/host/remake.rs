use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::archives::Aside;
use super::{Count, Deed, Desk, Id, LISTED, Progress, Step, name_of, says, selected, why};
use crate::remake::new_name;
use crate::{Choice, Outcome, Remake};

impl Desk {
    pub(super) fn remake(&self, files: &[PathBuf], how: Remake) -> Outcome {
        let deed = Deed::Remake;
        let folder = files.first().and_then(|file| file.parent());
        let (Some(pictures), Some(folder)) = (&self.remakes, folder) else {
            return says(deed.nothing().into());
        };
        let mut progress = self.progress(deed.doing(files.len()), files.len() as u64);
        let _mark = self.mark(&[folder]);
        let aside = Aside::new(folder);
        if let Err(error) = fs::create_dir(&aside.0) {
            return says(format!("{}. {}", deed.nothing(), why(&error)));
        }
        let (mut count, mut steps, mut made) = (Count::default(), Vec::new(), Vec::new());
        pictures.remake(files, how, &aside.0, &self.stop, &mut |index, done| {
            let file = &files[index];
            let new = aside.0.join(index.to_string());
            let placed = done
                .map_err(io::Error::other)
                .and_then(|()| self.bring_in(&new, file, how, &mut progress, &mut count));
            match placed {
                Ok(done) => {
                    count.done += 1;
                    made.extend(done.iter().filter_map(|step| match step {
                        Step::Copied { path, .. } => Some(name_of(path)),
                        _ => None,
                    }));
                    steps.extend(done);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => count.fail(file, None, &error),
            }
            progress.done += 1;
            progress.at(0);
        });
        count.troubles.list.truncate(LISTED);
        let outcome = Outcome {
            words: count.words(deed, files.len()),
            made: selected(folder, made),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    fn bring_in(
        &self,
        new: &Path,
        file: &Path,
        how: Remake,
        progress: &mut Progress,
        count: &mut Count,
    ) -> io::Result<Vec<Step>> {
        let folder = file.parent().ok_or(ErrorKind::InvalidInput)?;
        let name = new_name(file, how.format);
        let same = file.file_name() == Some(&name);
        let choice = match how.replace && same {
            true => Choice::Replace,
            false => Choice::KeepBoth,
        };
        let put = self.put_as(new, (folder, &name), true, choice, progress)?;
        let thrown = put.steps.into_iter();
        let mut steps: Vec<_> = thrown
            .filter(|step| matches!(step, Step::Thrown { .. }))
            .collect();
        steps.extend(Id::of(&put.path).map(|id| Step::Copied { id, path: put.path }));
        if how.replace && !same {
            match self.throw_away(file) {
                Ok(now) => steps.push(Step::Thrown {
                    before: file.into(),
                    now,
                }),
                Err(error) => count.left(file, &why(&error)),
            }
        }
        Ok(steps)
    }
}

#[cfg(test)]
#[path = "remake_tests.rs"]
pub mod tests;
