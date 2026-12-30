use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::locked;

const NAME: &str = "copying-";

pub struct Notes {
    folder: PathBuf,
    page: Mutex<Option<Page>>,
}

struct Page {
    path: PathBuf,
    file: File,
    before: u64,
    last: u64,
    marks: BTreeMap<u64, String>,
}

pub struct Mark {
    notes: Arc<Notes>,
    number: u64,
}

impl Notes {
    pub fn new(folder: PathBuf) -> Arc<Notes> {
        Arc::new(Notes {
            folder,
            page: Mutex::default(),
        })
    }

    pub fn mark(self: &Arc<Self>, to: &[&Path]) -> Option<Mark> {
        let folders = to.iter().map(|folder| folder.to_str());
        let folders = folders.map(|folder| Some(format!("{}\0", folder?)));
        let text: String = folders.collect::<Option<_>>()?;
        let mut page = locked(&self.page);
        if page.is_none() {
            *page = Page::open(&self.folder);
        }
        let number = page.as_mut()?.add(text)?;
        Some(Mark {
            notes: self.clone(),
            number,
        })
    }

    #[cfg(test)]
    pub fn text(&self) -> Option<String> {
        let mut page = locked(&self.page);
        let file = &mut page.as_mut()?.file;
        file.rewind().ok()?;
        let mut text = String::new();
        file.read_to_string(&mut text).ok()?;
        Some(text)
    }
}

impl Page {
    fn open(notes: &Path) -> Option<Page> {
        let path = notes.join(format!("{NAME}{}", std::process::id()));
        fs::create_dir_all(notes).ok()?;
        let mut options = File::options();
        let options = options.read(true).write(true).create(true).truncate(false);
        let mut file = options.open(&path).ok()?;
        file.try_lock().ok()?;
        let before = file.seek(SeekFrom::End(0)).ok()?;
        Some(Page {
            path,
            file,
            before,
            last: 0,
            marks: BTreeMap::new(),
        })
    }

    fn add(&mut self, text: String) -> Option<u64> {
        self.file.seek(SeekFrom::End(0)).ok()?;
        self.file.write_all(text.as_bytes()).ok()?;
        self.last += 1;
        self.marks.insert(self.last, text);
        Some(self.last)
    }

    fn remove(&mut self, number: u64) -> io::Result<()> {
        self.marks.remove(&number);
        let rest: String = self.marks.values().map(String::as_str).collect();
        self.file.seek(SeekFrom::Start(self.before))?;
        self.file.write_all(rest.as_bytes())?;
        self.file.set_len(self.before + rest.len() as u64)
    }

    fn close(self) {
        let _ = match self.before {
            0 => fs::remove_file(&self.path),
            before => self.file.set_len(before),
        };
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        let mut page = locked(&self.notes.page);
        let Some(open) = page.as_mut() else {
            return;
        };
        let _ = open.remove(self.number);
        if open.marks.is_empty()
            && let Some(page) = page.take()
        {
            page.close();
        }
    }
}

pub fn clear(notes: &Path) {
    for file in fs::read_dir(notes).into_iter().flatten().flatten() {
        let name = file.file_name();
        let process = name.to_str().and_then(|name| name.strip_prefix(NAME));
        let Some(process) = process.and_then(|n| n.parse().ok()) else {
            continue;
        };
        let path = file.path();
        let open = File::open(&path).ok();
        let Some(mut locked) = open.filter(|file| file.try_lock().is_ok()) else {
            continue;
        };
        let mut folders = String::new();
        if locked.read_to_string(&mut folders).is_err() {
            continue;
        }
        let folders = folders.split('\0').filter(|folder| !folder.is_empty());
        let stays = |folder: &&str| {
            let folder = Path::new(folder);
            organza_files::clear_unfinished(folder, process).is_err()
        };
        if folders.filter(stays).count() == 0 {
            let _ = fs::remove_file(path);
        }
    }
}
