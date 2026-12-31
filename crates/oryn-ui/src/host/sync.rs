use std::collections::BTreeSet;
use std::io::{self, ErrorKind};
use std::path::Path;

use super::past::Step;
use super::{Count, Deed, Desk, Progress, says};
use crate::host::Utilities;
use crate::{Bring, Choice, Outcome, Shape};

impl Desk {
    pub(super) fn sync(&self, all: &[Bring]) -> Outcome {
        let Some(utilities) = &self.utilities else {
            return says(Deed::Sync.nothing().into());
        };
        let mut progress = self.progress(Deed::Sync.doing(all.len()), 0);
        let times = 1 + u64::from(self.checker().is_some());
        let mut size = |sync: &Bring| match &sync.from {
            Some(from) if from.seen.shape == Shape::Folder => times * progress.size(&from.path),
            Some(from) => times * from.seen.size,
            None => 0,
        };
        let sizes: Vec<u64> = all.iter().map(&mut size).collect();
        progress.whole = sizes.iter().sum();
        let written = all.iter().filter(|sync| sync.from.is_some());
        let written: BTreeSet<&Path> = written.filter_map(|sync| sync.to.parent()).collect();
        let _mark = self.mark(&Vec::from_iter(written));
        let (mut count, mut steps) = (Count::default(), Vec::new());
        for (sync, size) in all.iter().zip(sizes) {
            if !progress.at(0) {
                break;
            }
            match may_sync(&**utilities, sync) {
                Ok(()) => match self.sync_one(sync, &mut progress) {
                    Ok(new) => {
                        count.done += 1;
                        steps.extend(new);
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => break,
                    Err(error) => {
                        let path = sync.from.as_ref().map_or(&sync.to, |from| &from.path);
                        count.fail(path, sync.to.parent(), &error);
                    }
                },
                Err((path, why)) => count.say(path, &why),
            }
            progress.done += size;
        }
        let outcome = Outcome {
            words: count.words(Deed::Sync, all.len()),
            troubles: count.troubles,
            ..Outcome::default()
        };
        self.keep(steps, false, outcome)
    }

    fn sync_one(&self, sync: &Bring, progress: &mut Progress) -> io::Result<Vec<Step>> {
        let Some(from) = &sync.from else {
            let now = self.throw_away(&sync.to)?;
            let before = sync.to.clone();
            return Ok(vec![Step::Thrown { before, now }]);
        };
        let place = sync.to.parent().zip(sync.to.file_name());
        let place = place.ok_or(ErrorKind::InvalidInput)?;
        let put = self.put_as(&from.path, place, false, Choice::Replace, progress)?;
        Ok(put.steps)
    }
}

fn may_sync<'a>(utilities: &dyn Utilities, sync: &'a Bring) -> Result<(), (&'a Path, String)> {
    let from = sync.from.as_ref();
    let from = from.map(|from| (from.path.as_path(), Some(from.seen)));
    let missing = sync.missing.iter().map(|path| (path.as_path(), None));
    let there = [(sync.to.as_path(), sync.there)];
    let mut sides = from.into_iter().chain(there).chain(missing);
    sides.try_for_each(|(path, seen)| {
        let seen = utilities.is_as_seen(path, seen);
        seen.map_err(|why| (path, why))
    })
}
