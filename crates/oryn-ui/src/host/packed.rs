use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use organza_files::{Entry, ListingBuilder};
use oryn_words::tr;

use super::browser::{now, trail};
use super::{Archives, Inside};
use crate::format;
use crate::{Folder, FoundPath};

const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
const MOST_TO_LOOK_AT: u64 = 256 << 20;

pub fn inside(archives: &dyn Archives, files: &[PathBuf]) -> Option<Inside> {
    let mut all: Option<Inside> = None;
    for file in files {
        let (archive, path) = archives.split(file)?;
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        if name.is_empty() {
            return None;
        }
        let all = all.get_or_insert_with(|| Inside {
            archive: archive.clone(),
            folder: folder.into(),
            names: Vec::new(),
        });
        if all.archive != archive || all.folder != folder {
            return None;
        }
        all.names.push(name.into());
    }
    all
}

pub fn list(archives: &dyn Archives, path: &Path) -> Option<Result<Folder, String>> {
    let (archive, inner) = archives.split(path)?;
    let folder = archives.list(&archive, &inner).map(|members| {
        let mut entries = ListingBuilder::default();
        for member in &members {
            entries.push(Entry {
                name: &member.name,
                folder: member.folder,
                size: member.size,
                modified: member.modified,
                hidden: member.name.starts_with('.'),
                ..Entry::default()
            });
        }
        Folder {
            trail: trail(path),
            entries: entries.build(),
            parents: Vec::new(),
            now: now(),
            archive: Some(archive.to_string_lossy().into()),
            left_out: 0,
        }
    });
    Some(folder.map_err(|why| {
        tr!(
            "Cannot open {what}: {why}",
            what = path.display(),
            why = why
        )
    }))
}

pub fn find(archives: &dyn Archives, path: &Path) -> Option<Result<FoundPath, String>> {
    let (archive, inner) = archives.split(path)?;
    let whole = |inner: &str| {
        let parts = inner.split('/').filter(|part| !part.is_empty());
        parts.fold(archive.clone(), |path, part| path.join(part))
    };
    let failed = match archives.list(&archive, &inner) {
        Ok(_) => return Some(Ok(whole(&inner).into())),
        Err(why) => why,
    };
    let (folder, name) = inner.rsplit_once('/').unwrap_or(("", &inner));
    let beside = archives.list(&archive, folder).unwrap_or_default();
    let is_there = !name.is_empty() && beside.iter().any(|member| member.name == name);
    Some(match is_there {
        true => Ok(FoundPath {
            folder: whole(folder),
            file: Some(name.into()),
        }),
        false => Err(failed),
    })
}

pub struct Shelf(PathBuf);

impl Shelf {
    pub fn new(notes: Option<&Path>) -> Shelf {
        Shelf(match notes {
            Some(notes) => notes.join("opened"),
            None => std::env::temp_dir().join(format!("oryn-opened-{}", std::process::id())),
        })
    }

    pub fn at(folder: PathBuf) -> Shelf {
        Shelf(folder)
    }

    pub fn clear(&self) {
        let old = SystemTime::now() - KEPT;
        for folder in fs::read_dir(&self.0).into_iter().flatten().flatten() {
            let changed = folder.metadata().and_then(|facts| facts.modified());
            if changed.is_ok_and(|changed| changed < old) {
                let _ = fs::remove_dir_all(folder.path());
            }
        }
    }

    fn place(&self) -> io::Result<PathBuf> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let place = self.0.join(format!(
            "{}-{}-{}",
            std::process::id(),
            started.map_or(0, |since| since.as_nanos()),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&self.0)?;
        make_private(&place)?;
        Ok(place)
    }

    pub fn take(&self, archives: &dyn Archives, files: &Inside) -> Result<Taken, String> {
        let place = self.place().map_err(|error| super::work::why(&error))?;
        let taken = Taken {
            files: files.names.iter().map(|name| place.join(name)).collect(),
            place,
            stays: false,
        };
        let troubles = archives.take_out(files, &taken.place, &mut |_| true)?;
        match (troubles.list.into_iter().next(), taken.missing()) {
            (Some(trouble), _) => Err(trouble.why),
            (None, true) => Err(tr!("it is not in the archive any more").into()),
            (None, false) => Ok(taken),
        }
    }

    pub fn take_to_look_at(
        &self,
        archives: &dyn Archives,
        files: &Inside,
    ) -> Result<Taken, String> {
        let size = archives.weigh(files)?.written;
        if size > MOST_TO_LOOK_AT {
            return Err(tr!(
                "This file has {size}, which is too much to show from an archive. Copy it out first.",
                size = format::size(size),
            ));
        }
        self.take(archives, files)
    }
}

#[cfg(unix)]
pub fn make_private(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;

    fs::DirBuilder::new().mode(0o700).create(folder)
}

#[cfg(not(unix))]
pub fn make_private(folder: &Path) -> io::Result<()> {
    fs::create_dir(folder)
}

pub struct Taken {
    pub files: Vec<PathBuf>,
    place: PathBuf,
    stays: bool,
}

impl Taken {
    fn missing(&self) -> bool {
        self.files.iter().any(|file| !file.exists())
    }

    pub fn place(&self) -> &Path {
        &self.place
    }

    pub fn keep(mut self) -> Vec<PathBuf> {
        self.stays = true;
        for file in &self.files {
            if let Some(facts) = file.metadata().ok().filter(Metadata::is_file) {
                let mut rights = facts.permissions();
                rights.set_readonly(true);
                let _ = fs::set_permissions(file, rights);
            }
        }
        std::mem::take(&mut self.files)
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        if !self.stays {
            let _ = fs::remove_dir_all(&self.place);
        }
    }
}

#[cfg(test)]
#[path = "packed_tests.rs"]
mod tests;
