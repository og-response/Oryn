use std::io;
use std::path::Path;

use oryn_core::services::copy_check::is_same;
use oryn_ui::host::{CheckCopies, Step};

pub struct DiskChecks;

impl CheckCopies for DiskChecks {
    fn is_same(&self, file: &Path, copy: &Path, step: &mut Step) -> io::Result<bool> {
        is_same(file, copy, step)
    }
}
