//! Opening a PDF and drawing its first page.
#![no_main]

use libfuzzer_sys::fuzz_target;
use oryn_core::pdf::{HayroEngine, PdfEngine};

fuzz_target!(|data: &[u8]| {
    let Ok(file) = tempfile::NamedTempFile::new() else {
        return;
    };
    if std::fs::write(file.path(), data).is_err() {
        return;
    }
    if let Ok(document) = HayroEngine.open(file.path()) {
        let _ = document.render(0, 200);
    }
});
