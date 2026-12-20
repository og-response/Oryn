use serde_json::Value;
use std::path::Path;

use super::sink::ProgressSink;

pub(super) const SMALL: u64 = 1024 * 1024;
pub(super) const BATCH: usize = 1024;
pub(super) const FEW: usize = 16;
#[cfg(windows)]
const LANES: usize = 8;

pub(super) struct Quiet<'a>(pub(super) &'a dyn ProgressSink);

impl ProgressSink for Quiet<'_> {
    fn emit(&self, _: Value) {}

    fn is_aborted(&self) -> bool {
        self.0.is_aborted()
    }

    fn wait_if_paused(&self) {
        self.0.wait_if_paused();
    }

    fn verify_copies(&self) -> bool {
        self.0.verify_copies()
    }

    fn copied(&self, dst: &Path) {
        self.0.copied(dst);
    }

    fn throttle(&self, bytes: u64) {
        self.0.throttle(bytes);
    }
}

#[cfg(windows)]
pub(super) fn lanes_between(src: &Path, dst: &Path) -> usize {
    if seeks_freely(src) == Some(true) && seeks_freely(dst) == Some(true) {
        LANES
    } else {
        1
    }
}

#[cfg(not(windows))]
pub(super) fn lanes_between(_src: &Path, _dst: &Path) -> usize {
    1
}

#[cfg(windows)]
fn seeks_freely(path: &Path) -> Option<bool> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR,
        IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    let full = std::path::absolute(path).ok()?;
    let mut root = vec![0u16; full.as_os_str().len() + 2];
    unsafe { GetVolumePathNameW(&HSTRING::from(full.as_path()), &mut root) }.ok()?;
    let mut volume = [0u16; 64];
    unsafe { GetVolumeNameForVolumeMountPointW(windows::core::PCWSTR(root.as_ptr()), &mut volume) }
        .ok()?;
    let end = volume.iter().position(|unit| *unit == 0)?;
    let name = String::from_utf16(&volume[..end]).ok()?;
    let device = std::fs::OpenOptions::new()
        .access_mode(0)
        .open(name.trim_end_matches('\\'))
        .ok()?;
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut written = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(device.as_raw_handle()),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const _ as *const std::ffi::c_void),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(&mut answer as *mut _ as *mut std::ffi::c_void),
            size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            Some(&mut written),
            None,
        )
    }
    .ok()?;
    (written as usize >= size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>())
        .then_some(!answer.IncursSeekPenalty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_without_a_local_disk_is_copied_in_one_lane() {
        let here = std::env::temp_dir();
        let nowhere = Path::new(r"\\no-such-oryn-host\share\x");
        assert_eq!(lanes_between(&here, nowhere), 1);
        assert_eq!(lanes_between(nowhere, &here), 1);
    }
}
