use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Seek, Write};
use std::path::{Path, PathBuf};

const TRIES: u32 = 16;

pub(super) trait Disk: Send {
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()>;
    fn swap(&self, from: &Path, to: &Path) -> io::Result<()>;
}

pub(super) struct Here;

impl Disk for Here {
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()
    }

    fn swap(&self, from: &Path, to: &Path) -> io::Result<()> {
        system::swap(from, to)
    }
}

#[derive(Debug)]
pub(super) enum WriteError {
    Changed,
    Kept(io::Error),
    Damaged(io::Error),
}

impl From<io::Error> for WriteError {
    fn from(error: io::Error) -> WriteError {
        WriteError::Kept(error)
    }
}

pub(super) fn may_write(path: &Path) -> bool {
    system::may_write(path)
}

pub(super) fn create(disk: &dyn Disk, path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    disk.write(&mut file, bytes).map_err(|error| {
        let _ = fs::remove_file(path);
        error.into()
    })
}

pub(super) fn replace(
    disk: &dyn Disk,
    path: &Path,
    bytes: &[u8],
    same: &dyn Fn() -> bool,
) -> Result<(), WriteError> {
    if path.metadata()?.permissions().readonly() {
        return Err(io::Error::from(ErrorKind::PermissionDenied).into());
    }
    let old = to_change(path)?;
    if !system::has_other_names(&old)? {
        match beside(disk, path, old, bytes, same) {
            Err(WriteError::Kept(error)) if needs_other_way(&error) => {}
            done => return done,
        }
    }
    within(disk, path, bytes, same)
}

fn to_change(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open(path)
}

fn needs_other_way(error: &io::Error) -> bool {
    use ErrorKind::{PermissionDenied, ResourceBusy, Unsupported};
    matches!(error.kind(), PermissionDenied | ResourceBusy | Unsupported)
}

fn beside(
    disk: &dyn Disk,
    path: &Path,
    old: File,
    bytes: &[u8],
    same: &dyn Fn() -> bool,
) -> Result<(), WriteError> {
    let (temporary, mut new) = Temporary::beside(path)?;
    system::keep_facts(&old, path, &new, &temporary.0)?;
    drop(old);
    disk.write(&mut new, bytes)?;
    drop(new);
    if !same() {
        return Err(WriteError::Changed);
    }
    let Err(error) = disk.swap(&temporary.0, path) else {
        return Ok(());
    };
    if path.try_exists().unwrap_or(true) {
        return Err(error.into());
    }
    fs::rename(&temporary.0, path).map_err(|error| {
        std::mem::forget(temporary);
        WriteError::Damaged(error)
    })
}

fn within(
    disk: &dyn Disk,
    path: &Path,
    bytes: &[u8],
    same: &dyn Fn() -> bool,
) -> Result<(), WriteError> {
    let before = fs::read(path)?;
    if !same() {
        return Err(WriteError::Changed);
    }
    let mut file = to_change(path)?;
    let Err(error) = fill(disk, &mut file, bytes) else {
        return Ok(());
    };
    Err(match fill(disk, &mut file, &before) {
        Ok(()) => WriteError::Kept(error),
        Err(_) => WriteError::Damaged(error),
    })
}

fn fill(disk: &dyn Disk, file: &mut File, bytes: &[u8]) -> io::Result<()> {
    file.rewind()?;
    disk.write(file, bytes)?;
    file.set_len(bytes.len() as u64)?;
    file.sync_all()
}

struct Temporary(PathBuf);

impl Temporary {
    fn beside(path: &Path) -> io::Result<(Temporary, File)> {
        let mut last = io::Error::from(ErrorKind::AlreadyExists);
        for number in 0..TRIES {
            let name = format!(".{}-{number}.oryn-save", std::process::id());
            let temporary = path.with_file_name(name);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            system::keep_private(&mut options);
            match options.open(&temporary) {
                Ok(file) => return Ok((Temporary(temporary), file)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => last = error,
                Err(error) => return Err(error),
            }
        }
        Err(last)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(unix)]
mod system {
    use std::ffi::CString;
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{fchown, MetadataExt, OpenOptionsExt};
    use std::path::Path;

    pub fn may_write(path: &Path) -> bool {
        let path = CString::new(path.as_os_str().as_bytes());
        path.is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 })
    }

    pub fn has_other_names(file: &File) -> io::Result<bool> {
        Ok(file.metadata()?.nlink() > 1)
    }

    pub fn keep_private(options: &mut OpenOptions) {
        options.mode(0o600);
    }

    pub fn swap(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    pub fn keep_facts(old: &File, from: &Path, new: &File, to: &Path) -> io::Result<()> {
        let (was, is) = (old.metadata()?, new.metadata()?);
        if (was.uid(), was.gid()) != (is.uid(), is.gid()) {
            fchown(new, Some(was.uid()), Some(was.gid()))?;
        }
        new.set_permissions(was.permissions())?;
        keep_more(old, from, new, to)
    }

    #[cfg(not(target_os = "macos"))]
    fn keep_more(_: &File, from: &Path, _: &File, to: &Path) -> io::Result<()> {
        crate::services::fs_transfer::keep_extra_data(from, to)
    }

    #[cfg(target_os = "macos")]
    fn keep_more(old: &File, _: &Path, new: &File, _: &Path) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let (old, new) = (old.as_raw_fd(), new.as_raw_fd());
        let flags = libc::COPYFILE_METADATA;
        match unsafe { libc::fcopyfile(old, new, std::ptr::null_mut(), flags) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

#[cfg(windows)]
mod system {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, ReplaceFileW, BY_HANDLE_FILE_INFORMATION,
        REPLACEFILE_IGNORE_MERGE_ERRORS,
    };

    pub fn may_write(path: &Path) -> bool {
        let refused = |error: io::Error| error.kind() == io::ErrorKind::PermissionDenied;
        !OpenOptions::new()
            .write(true)
            .open(path)
            .is_err_and(refused)
    }

    pub fn has_other_names(file: &File) -> io::Result<bool> {
        let mut facts = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut facts) }?;
        Ok(facts.nNumberOfLinks > 1)
    }

    pub fn keep_private(_: &mut OpenOptions) {}

    pub fn keep_facts(_: &File, _: &Path, _: &File, _: &Path) -> io::Result<()> {
        Ok(())
    }

    pub fn swap(from: &Path, to: &Path) -> io::Result<()> {
        let wide =
            |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
        let (from, to) = (wide(from), wide(to));
        let (from, to) = (PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()));
        let none = PCWSTR::null();
        let done =
            unsafe { ReplaceFileW(to, from, none, REPLACEFILE_IGNORE_MERGE_ERRORS, None, None) };
        done.map_err(|error| io::Error::from_raw_os_error(error.code().0 & 0xffff))
    }
}
