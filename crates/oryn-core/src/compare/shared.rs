use oryn_words::tr;
use std::fmt::Display;
use std::fs;
use std::io::Read;
use std::path::Path;

pub const READ_CHUNK: usize = 1024 * 1024;
pub const MAX_JS_DIFF: u64 = 8 * 1024 * 1024;

pub fn filetime_ms(meta: &fs::Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Whether two files have different bytes. It holds only a piece of each at a time.
pub fn binary_differ(l: &Path, r: &Path) -> Result<bool, String> {
    let open = |path| fs::File::open(path).map_err(|e| cannot_read(path, e));
    let (mut f1, mut f2) = (open(l)?, open(r)?);
    let (mut b1, mut b2) = (Vec::new(), Vec::new());
    loop {
        // One read may give less than there is, as from a network drive.
        let next = |file: &mut fs::File, bytes: &mut Vec<u8>, path| {
            bytes.clear();
            let read = file.take(READ_CHUNK as u64).read_to_end(bytes);
            read.map_err(|e| cannot_read(path, e))
        };
        next(&mut f1, &mut b1, l)?;
        next(&mut f2, &mut b2, r)?;
        if b1 != b2 {
            return Ok(true);
        }
        if b1.is_empty() {
            return Ok(false);
        }
    }
}

pub fn cannot_read(path: &Path, why: impl Display) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    tr!(
        "Cannot read {file}: {why}",
        file = name.to_string_lossy(),
        why = why
    )
}

pub fn buffer_looks_binary(buf: &[u8]) -> bool {
    buf.iter()
        .take(8192)
        .any(|&c| c == 0 || (c < 8 && c != 9 && c != 10 && c != 13))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_buffer_looks_binary() {
        assert!(!buffer_looks_binary(b"Hello world\nThis is plain text"));
        assert!(buffer_looks_binary(b"Hello\x00World"));
        assert!(buffer_looks_binary(&[1, 2, 3, 4]));
    }

    #[test]
    fn files_differ_when_their_bytes_do() {
        let tmp = tempdir().unwrap();
        let [one, two] = ["one", "two"].map(|name| tmp.path().join(name));
        std::fs::write(&one, b"identical content").unwrap();
        std::fs::write(&two, b"identical content").unwrap();
        assert!(!binary_differ(&one, &two).unwrap());
        std::fs::write(&two, b"modified content").unwrap();
        assert!(binary_differ(&one, &two).unwrap());
    }
}
