use std::collections::BTreeSet;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use oryn_words::{later, tr, translated};

use super::archives::{Aside, to_free};
use super::parts::id_or_back;
use super::{Count, Deed, Desk, Id, Progress, Step, facts, name_of, says, selected, why};
use crate::host::Seals;
use crate::names::split;
use crate::seal::{Seal, Unseal, opened};
use crate::{Outcome, archive_stem};

const NO_SEALS: &str = later!("This window does not encrypt files");

#[derive(Clone, Copy)]
pub enum Turn<'a> {
    Encrypt(&'a Seal),
    Decrypt(&'a Unseal),
}

impl Turn<'_> {
    fn deed(self) -> Deed<'static> {
        match self {
            Turn::Encrypt(_) => Deed::Encrypt,
            Turn::Decrypt(_) => Deed::Decrypt,
        }
    }

    pub fn target(self, file: &Path) -> Option<PathBuf> {
        let (stem, ending) = self.name(file);
        Some(file.parent()?.join(stem + &ending))
    }

    fn name(self, file: &Path) -> (String, String) {
        let name = name_of(file);
        if let Turn::Encrypt(_) = self {
            let folder = file.is_dir();
            let (stem, ending) = split(&name, folder);
            let tar = if folder { ".tar" } else { "" };
            return (stem.into(), format!("{ending}{tar}.age"));
        }
        let inner = opened(&name).unwrap_or(&name);
        let stem = archive_stem(inner).unwrap_or(split(inner, false).0);
        match inner.trim_matches('.') {
            "" => (tr!("Decrypted file").into(), String::new()),
            _ => (stem.into(), inner[stem.len()..].into()),
        }
    }
}

impl Desk {
    pub(super) fn turn(&self, files: &[PathBuf], turn: Turn) -> Outcome {
        let Some(seals) = self.seals.clone() else {
            return says(translated(NO_SEALS).into());
        };
        let deed = turn.deed();
        let mut progress = self.progress(deed.doing(files.len()), 0);
        let sizes: Vec<u64> = files.iter().map(|file| progress.size(file)).collect();
        progress.whole = sizes.iter().sum();
        let folders: BTreeSet<&Path> = files.iter().filter_map(|file| file.parent()).collect();
        let _mark = self.mark(&folders.into_iter().collect::<Vec<_>>());
        let (mut count, mut steps, mut made) = (Count::default(), Vec::new(), Vec::new());
        for (file, size) in files.iter().zip(sizes) {
            if !progress.at(0) {
                break;
            }
            match turn_one(&*seals, file, turn, &mut progress) {
                Ok((path, id)) => {
                    count.done += 1;
                    made.push(path.clone());
                    steps.push(Step::Copied { path, id });
                }
                Err(_) if !progress.goes_on() => break,
                Err(why) => count.say(file, &why),
            }
            progress.done += size;
        }
        let folder = made.last().and_then(|path| path.parent());
        let here = made.iter().filter(|path| path.parent() == folder);
        let outcome = Outcome {
            words: count.words(deed, files.len()),
            made: folder.and_then(|folder| selected(folder, here.map(|p| name_of(p)).collect())),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }
}

fn turn_one(
    seals: &dyn Seals,
    file: &Path,
    turn: Turn,
    progress: &mut Progress,
) -> Result<(PathBuf, Id), String> {
    let said = |error: io::Error| why(&error);
    facts(file).map_err(said)?;
    let folder = file.parent().ok_or(ErrorKind::InvalidInput);
    let folder = folder.map_err(|kind| said(kind.into()))?;
    let aside = Aside::new(folder);
    let mut read = 0;
    let step = &mut |bytes| {
        read += bytes;
        progress.at(read)
    };
    match turn {
        Turn::Encrypt(with) => seals.seal(file, &aside.0, with, step)?,
        Turn::Decrypt(with) => seals.unseal(file, &aside.0, with, step)?,
    }
    if !progress.goes_on() {
        return Err(String::new());
    }
    let (stem, ending) = turn.name(file);
    let path = to_free(&aside.0, folder, &stem, &ending).map_err(said)?;
    let id = id_or_back(&path, &aside.0).map_err(said)?;
    Ok((path, id))
}

#[cfg(test)]
#[path = "seal_tests.rs"]
mod tests;
