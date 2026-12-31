use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use super::packed::{Shelf, make_private};
use super::work::{locked, why};
use super::{Archives, Inside, Packed, Refusal, Step, Weight};
use crate::{Locked, Packing, Secret, Troubles};

const DEN: &str = "unlocked";
const OPEN: &str = "open";

type Ask = dyn Fn(Locked, Sender<Secret>) + Send + Sync;

pub struct Locks {
    archives: Arc<dyn Archives>,
    ask: Box<Ask>,
    turn: Mutex<()>,
    solved: AtomicU64,
    root: PathBuf,
    book: Arc<Book>,
}

struct Book {
    page: Mutex<Page>,
    wake: fn(),
}

#[derive(Default)]
struct Page {
    held: Vec<PathBuf>,
    unlocked: Vec<PathBuf>,
    copies: Vec<(PathBuf, PathBuf)>,
    den: Option<Den>,
}

struct Den {
    folder: PathBuf,
    open: File,
}

pub struct Hold {
    archive: PathBuf,
    book: Arc<Book>,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut page = locked(&self.book.page);
        if let Some(at) = page.held.iter().position(|held| *held == self.archive) {
            page.held.swap_remove(at);
        }
        let wakes = page.unlocked.contains(&self.archive);
        drop(page);
        if wakes {
            (self.book.wake)();
        }
    }
}

impl Locks {
    pub fn new(
        archives: Arc<dyn Archives>,
        notes: Option<&Path>,
        wake: fn(),
        ask: impl Fn(Locked, Sender<Secret>) + Send + Sync + 'static,
    ) -> Locks {
        let own = || std::env::temp_dir().join(format!("oryn-{}", std::process::id()));
        Locks {
            archives,
            ask: Box::new(ask),
            turn: Mutex::default(),
            solved: AtomicU64::new(0),
            root: notes.map_or_else(own, Path::to_path_buf).join(DEN),
            book: Arc::new(Book {
                page: Mutex::default(),
                wake,
            }),
        }
    }

    pub fn hold(&self, archive: &Path) -> Hold {
        locked(&self.book.page).held.push(archive.into());
        Hold {
            archive: archive.into(),
            book: self.book.clone(),
        }
    }

    pub fn shelf(&self, archive: &Path, usual: Shelf) -> Result<Shelf, String> {
        let mut page = locked(&self.book.page);
        if !page.unlocked.iter().any(|unlocked| unlocked == archive) {
            return Ok(usual);
        }
        if page.den.is_none() {
            page.den = Some(Den::new(&self.root).map_err(|error| why(&error))?);
        }
        let folder = page.den.as_ref().map(|den| den.folder.clone());
        Ok(folder.map_or(usual, Shelf::at))
    }

    pub fn keep(&self, archive: &Path, place: &Path) {
        let mut page = locked(&self.book.page);
        if page.unlocked.iter().any(|unlocked| unlocked == archive) {
            page.copies.push((archive.into(), place.into()));
        }
    }

    pub fn sweep(&self, is_open: impl Fn(&Path) -> bool) {
        let page = &mut *locked(&self.book.page);
        let held = &page.held;
        let stays = |archive: &PathBuf| held.contains(archive) || is_open(archive);
        page.unlocked.retain(|archive| {
            let stays = stays(archive);
            if !stays {
                self.archives.forget(archive);
            }
            stays
        });
        let unlocked = &page.unlocked;
        page.copies
            .retain(|(archive, place)| unlocked.contains(archive) || !is_gone(place));
    }

    pub fn close(&self) {
        let page = std::mem::take(&mut *locked(&self.book.page));
        page.unlocked
            .iter()
            .for_each(|archive| self.archives.forget(archive));
        page.copies.iter().for_each(|(_, place)| {
            is_gone(place);
        });
        if let Some(Den { folder, open }) = page.den {
            drop(open);
            is_gone(&folder);
        }
    }

    fn unlock(&self, wanted: Locked, before: u64) -> bool {
        let _turn = locked(&self.turn);
        if self.solved.load(Ordering::Acquire) != before {
            return true;
        }
        let archive = wanted.archive.clone();
        let (sender, answer) = channel();
        (self.ask)(wanted, sender);
        let Ok(password) = answer.recv() else {
            return false;
        };
        let mut page = locked(&self.book.page);
        self.archives.remember(&archive, &password);
        if !page.unlocked.contains(&archive) {
            page.unlocked.push(archive);
        }
        self.solved.fetch_add(1, Ordering::Release);
        true
    }

    fn unlocked<T>(
        &self,
        archive: &Path,
        mut work: impl FnMut() -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let _hold = self.hold(archive);
        loop {
            let before = self.solved.load(Ordering::Acquire);
            let whole = || Locked {
                archive: archive.into(),
                entry: None,
            };
            let done = match self.archives.is_locked(archive) {
                true => Err(Refusal::Locked(whole())),
                false => work(),
            };
            match done {
                Err(Refusal::Locked(wanted)) if self.unlock(wanted.clone(), before) => {}
                done => return done,
            }
        }
    }
}

impl Archives for Locks {
    fn extract(&self, archive: &Path, to: &Path, step: &mut Step) -> Result<Troubles, Refusal> {
        self.unlocked(archive, || {
            empty(to)?;
            self.archives.extract(archive, to, step)
        })
    }

    fn compress(
        &self,
        files: &[PathBuf],
        to: &Path,
        packing: Packing,
        password: Option<&Secret>,
        step: &mut Step,
    ) -> Result<(), String> {
        self.archives.compress(files, to, packing, password, step)
    }

    fn split(&self, path: &Path) -> Option<(PathBuf, String)> {
        self.archives.split(path)
    }

    fn list(&self, archive: &Path, folder: &str) -> Result<Vec<Packed>, String> {
        let list = || Ok(self.archives.list(archive, folder)?);
        Ok(self.unlocked(archive, list)?)
    }

    fn weigh(&self, files: &Inside) -> Result<Weight, String> {
        self.archives.weigh(files)
    }

    fn take_out(&self, files: &Inside, to: &Path, step: &mut Step) -> Result<Troubles, Refusal> {
        self.unlocked(&files.archive, || {
            empty(to)?;
            self.archives.take_out(files, to, step)
        })
    }

    fn is_locked(&self, archive: &Path) -> bool {
        self.archives.is_locked(archive)
    }

    fn remember(&self, archive: &Path, password: &Secret) {
        self.archives.remember(archive, password);
    }

    fn forget(&self, archive: &Path) {
        self.archives.forget(archive);
    }
}

impl Den {
    fn new(root: &Path) -> io::Result<Den> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(root)?;
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = root.join(format!("{}-{number}", std::process::id()));
        if folder.symlink_metadata().is_ok() {
            fs::remove_dir_all(&folder)?;
        }
        make_private(&folder)?;
        let open = File::create_new(folder.join(OPEN))?;
        open.try_lock()?;
        Ok(Den { folder, open })
    }
}

pub fn clear(notes: &Path) {
    for den in fs::read_dir(notes.join(DEN)).into_iter().flatten() {
        let Ok(den) = den.map(|den| den.path()) else {
            continue;
        };
        let used = File::open(den.join(OPEN)).is_ok_and(|open| open.try_lock().is_err());
        if !used {
            is_gone(&den);
        }
    }
}

fn is_gone(folder: &Path) -> bool {
    match fs::remove_dir_all(folder) {
        Ok(()) => true,
        Err(error) => error.kind() == ErrorKind::NotFound,
    }
}

fn empty(folder: &Path) -> Result<(), String> {
    let clear = || -> io::Result<()> {
        for file in fs::read_dir(folder)? {
            let file = file?;
            match file.file_type()?.is_dir() {
                true => fs::remove_dir_all(file.path())?,
                false => fs::remove_file(file.path())?,
            }
        }
        Ok(())
    };
    clear().map_err(|error| why(&error))
}

#[cfg(test)]
#[path = "locks_tests.rs"]
mod tests;
