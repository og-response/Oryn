mod disk;
mod form;
#[cfg(test)]
mod shed;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use oryn_words::tr;

use crate::plain_error::plain_error;
use crate::preview::{is_text, HEAD};
use disk::{Disk, Here, WriteError};
use form::Form;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Kept,
    Changed,
    Gone,
}

pub struct TextFile {
    path: PathBuf,
    form: Form,
    print: Print,
    disk: Box<dyn Disk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Print {
    pub len: u64,
    pub hash: [u8; 32],
}

impl Print {
    fn of(bytes: &[u8]) -> Print {
        Print {
            len: bytes.len() as u64,
            hash: blake3::hash(bytes).into(),
        }
    }
}

impl TextFile {
    pub fn open(path: &Path, max: u64) -> Result<(TextFile, String), String> {
        let (file, text, _) = TextFile::open_on(Box::new(Here), path, max)?;
        Ok((file, text))
    }

    pub fn open_exact(path: &Path, max: u64) -> Result<(TextFile, String), String> {
        let (file, _, bytes) = TextFile::open_on(Box::new(Here), path, max)?;
        let text = file.form.read(&bytes).ok_or(no_text())?.into_owned();
        Ok((file, text))
    }

    pub fn print(&self) -> Print {
        self.print
    }

    fn open_on(
        disk: Box<dyn Disk>,
        path: &Path,
        max: u64,
    ) -> Result<(TextFile, String, Vec<u8>), String> {
        let facts = path.metadata().map_err(|error| words(&error))?;
        if !facts.is_file() {
            return Err(tr!("This is not a file that can be changed here").into());
        }
        if facts.permissions().readonly() || !disk::may_write(path) {
            return Err(read_only());
        }
        let bytes = read(path, max).map_err(|error| words(&error))?;
        let bytes = bytes.ok_or(tr!("This file is too long to be changed here"))?;
        let head = &bytes[..bytes.len().min(HEAD as usize)];
        let (form, text) = is_text(head)
            .then(|| Form::of(&bytes))
            .flatten()
            .ok_or(no_text())?;
        let file = TextFile {
            path: path.into(),
            form,
            print: Print::of(&bytes),
            disk,
        };
        Ok((file, text, bytes))
    }

    pub fn save(&mut self, text: &str, over: bool) -> Result<Saved, String> {
        self.put(over, |form, now| form.write(text, now))
    }

    pub fn save_exact(&mut self, text: &str) -> Result<Saved, String> {
        self.put(false, |form, _| form.encode(text))
    }

    fn put(
        &mut self,
        over: bool,
        bytes: impl Fn(&Form, Option<&[u8]>) -> Result<Vec<u8>, char>,
    ) -> Result<Saved, String> {
        let real = match self.path.canonicalize() {
            Ok(real) => Some(real),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(words(&error)),
        };
        let now = match &real {
            Some(real) => self.unchanged(real).map_err(|error| words(&error))?,
            None => None,
        };
        if now.is_none() && !over {
            return Ok(real.map_or(Saved::Gone, |_| Saved::Changed));
        }
        let bytes = bytes(&self.form, now.as_deref()).map_err(|letter| {
            tr!(
                "“{letter}” cannot be written in {encoding}, the encoding of this file",
                letter = letter,
                encoding = self.form.encoding(),
            )
        })?;
        let print = Print::of(&bytes);
        let written = match &real {
            Some(real) => {
                let same = || self.unchanged(real).is_ok_and(|now| now.is_some());
                disk::replace(&*self.disk, real, &bytes, &|| over || same())
            }
            None => disk::create(&*self.disk, &self.path, &bytes),
        };
        match written {
            Ok(()) => self.print = print,
            Err(WriteError::Changed) => return Ok(Saved::Changed),
            Err(WriteError::Kept(error)) => return Err(words(&error)),
            Err(WriteError::Damaged(error)) => {
                return Err(tr!(
                    "Writing stopped halfway, and the file is damaged now. The text here is whole. {why}",
                    why = words(&error),
                ))
            }
        }
        Ok(Saved::Kept)
    }

    fn unchanged(&self, real: &Path) -> io::Result<Option<Vec<u8>>> {
        if real.metadata()?.len() != self.print.len {
            return Ok(None);
        }
        let bytes = read(real, self.print.len)?;
        Ok(bytes.filter(|bytes| Print::of(bytes) == self.print))
    }
}

fn read(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

fn no_text() -> &'static str {
    tr!("This file has bytes that are no text, so it cannot be changed here")
}

fn read_only() -> String {
    tr!("This file is read-only").into()
}

fn words(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => read_only(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            tr!("There is no room left on the disk").into()
        }
        _ => plain_error(&error.to_string()),
    }
}
