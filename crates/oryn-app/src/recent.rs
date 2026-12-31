use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use oryn_core::frecency::Frecency;
use oryn_core::plain_error::plain_error;
use oryn_core::recent::{Reason, Recent, RecentKind, now_ms};
use oryn_ui::host::KeepFiles;
use oryn_ui::{Finding, Used};

const MOST_FOLDERS: usize = 30;
const MOST_AT_ONCE: usize = 20;

pub struct SavedFiles {
    file: PathBuf,
    saves: Mutex<()>,
}

impl SavedFiles {
    pub fn here() -> Option<SavedFiles> {
        Recent::path().map(SavedFiles::new)
    }

    fn new(file: PathBuf) -> SavedFiles {
        SavedFiles {
            file,
            saves: Mutex::default(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Recent)) -> Result<(), String> {
        let _saves = self.saves.lock().unwrap_or_else(PoisonError::into_inner);
        let mut recent = Recent::load_from(&self.file);
        change(&mut recent);
        let saved = recent.save_to(&self.file);
        saved.map_err(|error| plain_error(&error.to_string()))
    }
}

impl KeepFiles for SavedFiles {
    fn used(&self, files: &[PathBuf], changed: bool) {
        let files = files
            .iter()
            .take(MOST_AT_ONCE)
            .filter(|file| file.is_file());
        let files: Vec<&PathBuf> = files.collect();
        if files.is_empty() {
            return;
        }
        let reason = match changed {
            true => Reason::Changed,
            false => Reason::Opened,
        };
        let now = now_ms();
        let _ = self.change(|recent| {
            for file in files {
                recent.push(file, RecentKind::File, reason, now);
            }
        });
    }

    fn forget(&self) -> Result<(), String> {
        self.change(Recent::clear)
    }
}

pub fn list(tell: &mut dyn FnMut(Finding)) -> io::Result<usize> {
    tell(found(Recent::path(), Frecency::path()));
    Ok(0)
}

fn found(files: Option<PathBuf>, folders: Option<PathBuf>) -> Finding {
    let load = |file: PathBuf| Recent::load_from(&file).files();
    let used = files.map(load).unwrap_or_default().into_iter();
    let often = |file: PathBuf| Frecency::load_from(&file).query("", now_ms(), MOST_FOLDERS);
    Finding::Recent {
        files: used
            .map(|entry| Used {
                path: entry.path,
                at: entry.at.div_euclid(1000),
            })
            .collect(),
        folders: folders.map(often).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::start::tests::Room;

    fn files(finding: &Finding) -> Vec<&Path> {
        match finding {
            Finding::Recent { files, .. } => files.iter().map(|used| used.path.as_path()).collect(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn files_are_listed_from_the_last_used_and_can_be_forgotten() {
        let room = Room::new("recent");
        let (recent, often) = (room.0.join("recent.json"), room.0.join("often.json"));
        let kept = SavedFiles::new(recent.clone());
        let paths = ["a.txt", "b.txt", "c.txt"].map(|name| room.0.join(name));
        for path in &paths {
            std::fs::write(path, "x").expect("a file");
        }
        kept.used(&paths[..1], false);
        kept.used(&paths[1..], true);
        kept.used(&[room.0.clone(), room.0.join("gone")], true);
        let mut folders = Frecency::default();
        folders.visit(&room.0, now_ms());
        folders.save_to(&often).expect("it is kept");
        let list = || found(Some(recent.clone()), Some(often.clone()));
        assert_eq!(files(&list()).len(), 3);
        kept.used(&paths[..1], false);
        std::fs::remove_file(&paths[1]).expect("it goes");
        let now = list();
        assert_eq!(files(&now).len(), 2, "one is gone");
        let Finding::Recent {
            files: used,
            folders,
        } = &now
        else {
            panic!("{now:?}");
        };
        assert!((now_ms() / 1000 - used[0].at).abs() < 100);
        assert!(folders.iter().eq([&room.0]));
        assert_eq!(kept.forget(), Ok(()));
        assert!(files(&list()).is_empty());
        assert!(files(&found(None, None)).is_empty());
        assert!(SavedFiles::new(recent.join("in.json")).forget().is_err());
    }

    #[test]
    fn the_list_is_told_to_the_window() {
        let mut told = Vec::new();
        assert!(list(&mut |finding| told.push(finding)).is_ok());
        assert!(matches!(told[..], [Finding::Recent { .. }]));
        assert!(SavedFiles::here().is_some());
    }
}
