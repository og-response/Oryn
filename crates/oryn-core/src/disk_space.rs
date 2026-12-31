use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskSpace {
    pub total: u64,
    pub free: u64,
}

impl DiskSpace {
    pub fn used_fraction(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        let used = self.total - self.free.min(self.total);
        used as f32 / self.total as f32
    }
}

#[cfg(unix)]
pub fn mount_of(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let path = path.canonicalize().ok()?;
    let device = |path: &Path| path.metadata().ok().map(|facts| facts.dev());
    let own = device(&path)?;
    let same = |above: &&Path| device(above) == Some(own);
    path.ancestors()
        .take_while(same)
        .last()
        .map(Path::to_path_buf)
}

#[cfg(not(unix))]
pub fn mount_of(_path: &Path) -> Option<PathBuf> {
    None
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
pub fn disk_space(path: &Path) -> Option<DiskSpace> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    let block = stat.f_frsize as u64;
    Some(DiskSpace {
        total: stat.f_blocks as u64 * block,
        free: stat.f_bavail as u64 * block,
    })
}

#[cfg(windows)]
pub fn disk_space(path: &Path) -> Option<DiskSpace> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::Diagnostics::Debug::{
        SetThreadErrorMode, SEM_FAILCRITICALERRORS, THREAD_ERROR_MODE,
    };
    let (mut free, mut total) = (0u64, 0u64);
    let mut mode = THREAD_ERROR_MODE(0);
    let quiet = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut mode)) };
    let asked = unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(path),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    };
    if quiet.is_ok() {
        let _ = unsafe { SetThreadErrorMode(mode, None) };
    }
    asked.ok()?;
    Some(DiskSpace { total, free })
}

#[cfg(not(any(unix, windows)))]
pub fn disk_space(_path: &Path) -> Option<DiskSpace> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_fraction_handles_empty_and_full_disks() {
        let space = |total, free| DiskSpace { total, free };
        assert_eq!(space(0, 0).used_fraction(), 0.0);
        assert_eq!(space(100, 25).used_fraction(), 0.75);
        assert_eq!(space(100, 0).used_fraction(), 1.0);
        assert_eq!(space(100, 500).used_fraction(), 0.0);
    }

    #[test]
    fn reads_the_disk_that_holds_the_temp_dir() {
        let space = disk_space(&std::env::temp_dir()).expect("disk space");
        assert!(space.total > 0);
        assert!(space.free <= space.total);
    }

    #[test]
    fn missing_path_has_no_disk_space() {
        assert_eq!(disk_space(Path::new("/no/such/oryn/path")), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_mount_is_the_folder_that_all_of_the_disk_is_in() {
        let there = tempfile::tempdir().unwrap();
        let mount = mount_of(there.path()).unwrap();
        assert!(there.path().canonicalize().unwrap().starts_with(&mount));
        assert_eq!(mount_of(&mount), Some(mount.clone()));
        assert_eq!(mount_of(&there.path().join("gone")), None);
        assert_eq!(mount_of(Path::new("/")), Some("/".into()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn another_disk_in_a_folder_is_a_mount_of_its_own() {
        assert_eq!(mount_of(Path::new("/proc/self")), Some("/proc".into()));
    }
}
