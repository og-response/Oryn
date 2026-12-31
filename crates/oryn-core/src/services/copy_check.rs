use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

const PART: usize = 1 << 20;
const SECTOR: usize = 4096;

pub fn is_same(file: &Path, copy: &Path, step: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
    let mut original = File::open(file)?;
    let mut copied = open_on_disk(copy)?;
    let (mut left, mut right) = (vec![0; PART], vec![0; PART + SECTOR]);
    let start = right.as_ptr().align_offset(SECTOR).min(SECTOR);
    let right = &mut right[start..start + PART];
    let mut done = 0;
    loop {
        let read = fill(&mut original, &mut left)?;
        if fill(&mut copied, right)? != read || left[..read] != right[..read] {
            return Ok(false);
        }
        done += read as u64;
        if !step(done) {
            return Err(ErrorKind::Interrupted.into());
        }
        if read < PART {
            return Ok(true);
        }
    }
}

fn fill(file: &mut File, part: &mut [u8]) -> io::Result<usize> {
    let mut read = 0;
    while read < part.len() {
        match file.read(&mut part[read..]) {
            Ok(0) => break,
            Ok(more) => read += more,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
        if cfg!(windows) && read % SECTOR != 0 {
            break;
        }
    }
    Ok(read)
}

#[cfg(windows)]
fn open_on_disk(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING;

    let mut options = File::options();
    options.read(true);
    let straight = options
        .clone()
        .custom_flags(FILE_FLAG_NO_BUFFERING.0)
        .open(path);
    straight.or_else(|_| options.open(path))
}

#[cfg(unix)]
fn open_on_disk(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    file.sync_all()?;
    forget_what_is_in_memory(&file);
    Ok(file)
}

#[cfg(target_os = "macos")]
fn forget_what_is_in_memory(file: &File) {
    use std::os::fd::AsRawFd;
    unsafe { libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1) };
}

#[cfg(all(unix, not(target_os = "macos")))]
fn forget_what_is_in_memory(file: &File) {
    use std::os::fd::AsRawFd;
    unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_copy_is_the_same_only_with_each_byte_of_the_original() {
        let room = tempfile::tempdir().unwrap();
        let (file, copy) = (room.path().join("file"), room.path().join("copy"));
        for size in [0, 1, SECTOR, PART - 1, PART, PART + 1, 2 * PART + 77] {
            let mut bytes: Vec<u8> = (0..size).map(|n| (n % 251) as u8).collect();
            fs::write(&file, &bytes).unwrap();
            fs::write(&copy, &bytes).unwrap();
            let mut told = 0;
            let same = is_same(&file, &copy, &mut |read| {
                told = read;
                true
            });
            assert!(same.unwrap(), "{size}");
            assert_eq!(told, size as u64);
            if let Some(last) = bytes.last_mut() {
                *last ^= 1;
                fs::write(&copy, &bytes).unwrap();
                assert!(!is_same(&file, &copy, &mut |_| true).unwrap(), "{size}");
            }
            bytes.push(0);
            fs::write(&copy, &bytes).unwrap();
            assert!(!is_same(&file, &copy, &mut |_| true).unwrap(), "{size}");
        }
    }

    #[test]
    fn a_check_can_be_stopped_and_says_what_is_missing() {
        let room = tempfile::tempdir().unwrap();
        let file = room.path().join("file");
        fs::write(&file, "text").unwrap();
        let stopped = is_same(&file, &file, &mut |_| false).unwrap_err();
        assert_eq!(stopped.kind(), ErrorKind::Interrupted);
        let gone = is_same(&file, &room.path().join("no"), &mut |_| true);
        assert_eq!(gone.unwrap_err().kind(), ErrorKind::NotFound);
    }
}
