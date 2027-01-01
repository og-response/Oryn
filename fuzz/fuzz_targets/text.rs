//! The parsers that Quick View runs on a text.
#![no_main]

use libfuzzer_sys::fuzz_target;
use oryn_core::preview::{inline, markdown};

fuzz_target!(|text: &str| {
    let _ = markdown(text);
    for line in text.lines() {
        let _ = inline(line);
    }
});
