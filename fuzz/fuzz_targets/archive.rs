//! Extracting an archive that anyone may have made. The first byte picks the kind.
#![no_main]

use libfuzzer_sys::fuzz_target;
use oryn_core::services::fs_archive::extract_stepwise;

const NAMES: [&str; 7] = [
    "a.zip",
    "a.7z",
    "a.tar",
    "a.tar.gz",
    "a.tar.bz2",
    "a.tar.xz",
    "a.tar.zst",
];

/// A small input can unpack to any size. Stop before it fills the disk.
const MOST: u64 = 32 * 1024 * 1024;

fuzz_target!(|data: &[u8]| {
    let Some((&kind, bytes)) = data.split_first() else {
        return;
    };
    let Ok(folder) = tempfile::tempdir() else {
        return;
    };
    let archive = folder.path().join(NAMES[usize::from(kind) % NAMES.len()]);
    if std::fs::write(&archive, bytes).is_err() {
        return;
    }
    let into = folder.path().join("out");
    if std::fs::create_dir(&into).is_err() {
        return;
    }
    let _ = extract_stepwise(&archive, &into, &|done| done < MOST);
});
