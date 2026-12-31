use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use oryn_words::tr;

use super::archives::{Aside, to_free};
use super::{Desk, Id, Step, facts, name_of, says, selected, why};
use crate::Outcome;
use crate::parts::joined;

impl Desk {
    pub(super) fn split(&self, file: &Path, size: u64) -> Outcome {
        let nothing = tr!("Nothing was split");
        let (Some(parts), Some(folder)) = (&self.parts, file.parent()) else {
            return says(nothing.into());
        };
        let name = name_of(file);
        let mut progress = self.progress(tr!("Splitting {name}", name = name), 0);
        progress.whole = facts(file).map_or(0, |facts| facts.size);
        let _mark = self.mark(&[folder]);
        let aside = Aside::new(folder);
        let mut read = 0;
        let made = fs::create_dir(&aside.0)
            .map_err(|error| why(&error))
            .and_then(|()| {
                parts.split(file, size, &aside.0, &mut |bytes| {
                    read += bytes;
                    progress.at(read)
                })
            });
        if !progress.goes_on() {
            return says(nothing.into());
        }
        let placed =
            made.and_then(|names| place(&aside.0, folder, &names).map_err(|error| why(&error)));
        let steps = match placed {
            Ok(steps) => steps,
            Err(why) => return says(tr!("Nothing was split. {why}", why = why)),
        };
        let paths = steps.iter().filter_map(|step| match step {
            Step::Copied { path, .. } => Some(name_of(path)),
            _ => None,
        });
        let outcome = Outcome {
            words: tr!(
                "Split {name} into {count} part",
                "Split {name} into {count} parts",
                count = steps.len().saturating_sub(1),
                name = name,
            ),
            made: selected(folder, paths.collect()),
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    pub(super) fn join(&self, first: &Path) -> Outcome {
        let nothing = tr!("Nothing was joined");
        let (Some(parts), Some(whole)) = (&self.parts, joined(first)) else {
            return says(nothing.into());
        };
        let Some(folder) = whole.parent() else {
            return says(nothing.into());
        };
        let name = name_of(&whole);
        let mut progress = self.progress(tr!("Joining {name}", name = name), 0);
        progress.whole = parts.weigh(first);
        let _mark = self.mark(&[folder]);
        let aside = Aside::new(folder);
        let mut read = 0;
        let done = parts.join(first, &aside.0, &mut |bytes| {
            read += bytes;
            progress.at(read)
        });
        if !progress.goes_on() {
            return says(nothing.into());
        }
        let placed = done.and_then(|joined| {
            let ending = whole.extension().map(|ending| ending.len() + 1);
            let (stem, ending) = name.split_at(name.len() - ending.unwrap_or(0));
            let path = to_free(&aside.0, folder, stem, ending);
            let placed = path.and_then(|path| Ok((id_or_back(&path, &aside.0)?, path)));
            Ok((joined, placed.map_err(|error| why(&error))?))
        });
        let (joined, (id, path)) = match placed {
            Ok(placed) => placed,
            Err(why) => return says(tr!("Nothing was joined. {why}", why = why)),
        };
        let name = name_of(&path);
        let words = tr!(
            "Joined {count} part to {name}",
            "Joined {count} parts to {name}",
            count = joined.parts,
            name = name,
        );
        let outcome = Outcome {
            words: match joined.checked {
                true => tr!("{words}. The checksum is right", words = words),
                false => tr!(
                    "{words}. There was no checksum to check it with",
                    words = words,
                ),
            },
            made: selected(folder, vec![name]),
            ..Outcome::default()
        };
        self.keep(vec![Step::Copied { path, id }], false, outcome)
    }
}

pub(super) fn id_or_back(path: &Path, from: &Path) -> io::Result<Id> {
    Id::of(path).inspect_err(|_| drop(organza_files::rename(path, from)))
}

fn place(from: &Path, folder: &Path, names: &[PathBuf]) -> io::Result<Vec<Step>> {
    let mut steps = Vec::with_capacity(names.len());
    for (done, name) in names.iter().enumerate() {
        let path = folder.join(name);
        let made = from.join(name);
        let placed = organza_files::rename(&made, &path);
        match placed.and_then(|()| id_or_back(&path, &made)) {
            Ok(id) => steps.push(Step::Copied { path, id }),
            Err(error) => {
                for name in &names[..done] {
                    let _ = organza_files::rename(&folder.join(name), &from.join(name));
                }
                return Err(error);
            }
        }
    }
    Ok(steps)
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
