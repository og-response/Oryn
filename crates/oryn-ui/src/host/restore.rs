use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use oryn_words::tr;

use super::past::Step;
use super::{Count, Deed, Desk, Id, Progress, facts, name_of, says, selected};
use crate::{Choice, Clash, Outcome, Thrown};

impl Desk {
    pub(super) fn restore(&self, items: &[Thrown]) -> Outcome {
        let mut folders = HashSet::new();
        let (mut asked, mut clashes) = (vec![false; items.len()], Vec::new());
        let mut wanted = HashSet::new();
        for (item, asked) in items.iter().zip(&mut asked) {
            let place = item.place.as_deref().filter(|place| wanted.insert(*place));
            if let Some(place) = place
                && let (Ok(coming), Ok(there)) = (facts(&item.path), facts(place))
            {
                *asked = true;
                folders.extend(place.parent());
                clashes.push(Clash {
                    name: name_of(place),
                    coming,
                    there,
                });
            }
        }
        let to = match folders.len() {
            1 => folders.into_iter().next().map(name_of).unwrap_or_default(),
            _ => tr!("old places").into(),
        };
        let from = crate::system::trash().into();
        let Some(choices) = self.ask(clashes, (from, to), items.len(), true) else {
            return says(Deed::Restore.nothing().into());
        };
        let mut choices = choices.into_iter();
        let choices = asked
            .into_iter()
            .map(|asked| match asked {
                true => choices.next().unwrap_or(Choice::Skip),
                false => Choice::KeepBoth,
            })
            .collect::<Vec<_>>();
        let chosen = items.iter().zip(choices);
        let chosen: Vec<_> = chosen.filter(|(_, c)| *c != Choice::Skip).collect();
        self.put_back(&chosen)
    }

    fn put_back(&self, items: &[(&Thrown, Choice)]) -> Outcome {
        let mut progress = self.progress(Deed::Restore.doing(items.len()), 0);
        let (mut count, mut steps) = (Count::default(), Vec::new());
        let (mut made, mut filled) = (Vec::new(), HashSet::new());
        for (item, choice) in items {
            if !progress.at(0) {
                break;
            }
            let there = item.place.as_deref().and_then(|place| Id::of(place).ok());
            let choice = match there.is_some_and(|there| filled.contains(&there)) {
                true => Choice::KeepBoth,
                false => *choice,
            };
            match self.put_back_one(item, choice, &mut steps, &mut progress) {
                Ok((path, left)) => {
                    count.done += 1;
                    filled.extend(Id::of(&path));
                    if let Some(why) = left {
                        count.left(&item.path, &why);
                    }
                    made.push(path);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => break,
                Err(error) => {
                    count.fail(item.place.as_deref().unwrap_or(&item.path), None, &error);
                }
            }
        }
        let folder = made.first().and_then(|path| path.parent());
        let here = made.iter().filter(|path| path.parent() == folder);
        let names = here.map(|path| name_of(path)).collect();
        let outcome = Outcome {
            words: count.words(Deed::Restore, items.len()),
            made: folder.and_then(|folder| selected(folder, names)),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep_restored(steps, outcome)
    }

    fn put_back_one(
        &self,
        item: &Thrown,
        choice: Choice,
        steps: &mut Vec<Step>,
        progress: &mut Progress,
    ) -> io::Result<(PathBuf, Option<String>)> {
        let place = item.place.as_deref().ok_or(ErrorKind::InvalidInput)?;
        let to = place.parent().zip(place.file_name());
        let to = to.ok_or(ErrorKind::InvalidInput)?;
        self.is_as_listed(item).map_err(io::Error::other)?;
        make_folders(to.0, steps)?;
        progress.whole = match super::is_same_disk(&item.path, to.0) {
            true => 0,
            false => progress.size(&item.path),
        };
        let put = self.put_as(&item.path, to, true, choice, progress)?;
        let id = Id::of(&put.path)?;
        steps.extend(put.steps.into_iter().map(|step| match step {
            Step::Moved { now, .. } => Step::Copied {
                path: now,
                id: id.clone(),
            },
            step => step,
        }));
        Ok((put.path, put.left))
    }

    pub(super) fn is_as_listed(&self, item: &Thrown) -> Result<(), String> {
        match &self.can {
            Some(can) => can.is_as_listed(item),
            None => Err(tr!("there is nothing that can check it").into()),
        }
    }

    pub(super) fn throw_away(&self, path: &Path) -> io::Result<PathBuf> {
        let now = (self.trash)(path)?;
        if let Some(can) = &self.can {
            can.note(path, &now);
        }
        Ok(now)
    }
}

fn make_folders(folder: &Path, steps: &mut Vec<Step>) -> io::Result<()> {
    let missing = folder.ancestors().take_while(|above| facts(above).is_err());
    let missing: Vec<_> = missing.collect();
    for folder in missing.into_iter().rev() {
        fs::create_dir(folder)?;
        steps.push(Step::Folder(folder.into()));
    }
    Ok(())
}
