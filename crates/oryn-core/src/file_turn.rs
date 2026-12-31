use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::Path;

pub(crate) fn wait(file: &Path) -> io::Result<File> {
    file.parent().map(fs::create_dir_all).transpose()?;
    let turn = file.with_extension("json.lock");
    let turn = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(turn)?;
    match turn.lock() {
        Err(error) if !has_no_locks(&error) => Err(error),
        _ => Ok(turn),
    }
}

#[cfg(windows)]
const NO_LOCKS: [i32; 2] = [
    windows::Win32::Foundation::ERROR_INVALID_FUNCTION.0 as i32,
    windows::Win32::Foundation::ERROR_NOT_SUPPORTED.0 as i32,
];
#[cfg(unix)]
const NO_LOCKS: [i32; 2] = [libc::ENOTSUP, libc::ENOLCK];

fn has_no_locks(error: &io::Error) -> bool {
    let code = error.raw_os_error();
    error.kind() == ErrorKind::Unsupported || code.is_some_and(|code| NO_LOCKS.contains(&code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_disk_without_locks_goes_on_without_one() {
        for code in NO_LOCKS {
            assert!(has_no_locks(&io::Error::from_raw_os_error(code)));
        }
        assert!(has_no_locks(&ErrorKind::Unsupported.into()));
        assert!(!has_no_locks(&ErrorKind::PermissionDenied.into()));
        assert!(!has_no_locks(&ErrorKind::Interrupted.into()));
    }
}
