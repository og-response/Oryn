//! Reading an office document. The first byte picks the kind.
#![no_main]

use libfuzzer_sys::fuzz_target;
use oryn_core::office::read_office;

const EXTENSIONS: [&str; 9] = [
    "docx", "pptx", "xlsx", "odt", "odp", "ods", "doc", "ppt", "rtf",
];

fuzz_target!(|data: &[u8]| {
    let Some((&kind, bytes)) = data.split_first() else {
        return;
    };
    let extension = EXTENSIONS[usize::from(kind) % EXTENSIONS.len()];
    let Ok(file) = tempfile::Builder::new()
        .suffix(&format!(".{extension}"))
        .tempfile()
    else {
        return;
    };
    if std::fs::write(file.path(), bytes).is_ok() {
        let _ = read_office(file.path());
    }
});
