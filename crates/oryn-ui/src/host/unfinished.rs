use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const NAME: &str = "copying-";

pub struct Mark {
    path: PathBuf,
    file: File,
    before: u64,
}

impl Mark {
    pub fn new(notes: &Path, to: &[&Path]) -> Option<Mark> {
        let path = notes.join(format!("{NAME}{}", std::process::id()));
        fs::create_dir_all(notes).ok()?;
        let folders = to.iter().map(|folder| folder.to_str());
        let text: String = folders
            .map(|folder| Some(format!("{}\0", folder?)))
            .collect::<Option<_>>()?;
        let mut options = File::options();
        let options = options.read(true).write(true).create(true).truncate(false);
        let mut file = options.open(&path).ok()?;
        file.try_lock().ok()?;
        let before = file.seek(SeekFrom::End(0)).ok()?;
        file.write_all(text.as_bytes()).ok()?;
        Some(Mark { path, file, before })
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        let _ = match self.before {
            0 => fs::remove_file(&self.path),
            before => self.file.set_len(before),
        };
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
