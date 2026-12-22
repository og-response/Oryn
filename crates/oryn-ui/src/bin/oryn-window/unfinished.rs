//! Copies that were not whole when the program ended: it was killed, the power
//! went, or the user closed the window and did not wait. Their names are hidden,
//! so the program notes where it copies to, and clears up when it runs again.

use std::fs::{self, File};
use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

const NAME: &str = "copying-";

/// The note, for as long as a copy runs.
pub struct Mark {
    path: PathBuf,
    /// Nobody else has the lock while this program runs.
    file: File,
    /// The length of what another process with this number left in the note.
    /// The disk of its copy may still come again.
    before: u64,
}

impl Mark {
    /// Notes in `notes` that this process copies to the folders. Without a note
    /// the copy runs too.
    pub fn new(notes: &Path, to: &[&Path]) -> Option<Mark> {
        let path = notes.join(format!("{NAME}{}", std::process::id()));
        fs::create_dir_all(notes).ok()?;
        let mut options = File::options();
        let options = options.read(true).append(true).create(true);
        let mut file = options.open(&path).ok()?;
        file.try_lock().ok()?;
        let before = file.metadata().ok()?.len();
        // No path has a 0 in it, so each ends with one.
        let folders = to.iter().map(|folder| folder.as_os_str().as_bytes());
        let text: Vec<u8> = folders.flat_map(|folder| [folder, &[0]].concat()).collect();
        file.write_all(&text).ok()?;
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

/// Removes what the processes left that are noted in `notes` and run no more.
pub fn clear(notes: &Path) {
    for file in fs::read_dir(notes).into_iter().flatten().flatten() {
        let name = file.file_name();
        let process = name.to_str().and_then(|name| name.strip_prefix(NAME));
        let Some(process) = process.and_then(|n| n.parse().ok()) else {
            continue;
        };
        let path = file.path();
        // The lock holds until the note is gone.
        let open = File::open(&path).ok();
        let Some(_lock) = open.filter(|file| file.try_lock().is_ok()) else {
            continue;
        };
        let Ok(folders) = fs::read(&path) else {
            continue;
        };
        let folders = folders
            .split(|&byte| byte == 0)
            .filter(|folder| !folder.is_empty());
        let folders = folders.map(<[u8]>::to_vec);
        let folders = folders.map(|folder| PathBuf::from(std::ffi::OsString::from_vec(folder)));
        // A disk that is not there now may come again, and the note waits for it.
        let stays = |folder: &PathBuf| organza_files::clear_unfinished(folder, process).is_err();
        if folders.filter(stays).count() == 0 {
            let _ = fs::remove_file(path);
        }
    }
}
