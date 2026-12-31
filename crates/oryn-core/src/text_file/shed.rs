use std::cell::Cell;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::disk::{Disk, Here};

pub struct Full {
    pub writes: Cell<usize>,
}

impl Disk for Full {
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        if self.writes.get() == 0 {
            return Here.write(file, bytes);
        }
        self.writes.set(self.writes.get() - 1);
        file.write_all(&bytes[..bytes.len() / 2])?;
        Err(ErrorKind::StorageFull.into())
    }

    fn swap(&self, from: &Path, to: &Path) -> io::Result<()> {
        Here.swap(from, to)
    }
}

pub struct Unmovable;

impl Disk for Unmovable {
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        Here.write(file, bytes)
    }

    fn swap(&self, _: &Path, _: &Path) -> io::Result<()> {
        Err(ErrorKind::ResourceBusy.into())
    }
}

pub struct Raced(pub PathBuf);

impl Disk for Raced {
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(&self.0, "raced")?;
        Here.write(file, bytes)
    }

    fn swap(&self, from: &Path, to: &Path) -> io::Result<()> {
        Here.swap(from, to)
    }
}

pub struct Halfway;

impl Disk for Halfway {
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        Here.write(file, bytes)
    }

    fn swap(&self, _: &Path, to: &Path) -> io::Result<()> {
        std::fs::remove_file(to)?;
        Err(io::Error::other("only half of it is done"))
    }
}
