use oryn_words::tr;
use std::collections::HashMap;
use std::fmt::Display;
use std::fs;
use std::io::Read;
use std::path::Path;

pub const READ_CHUNK: usize = 1024 * 1024;
pub const MAX_JS_DIFF: u64 = 8 * 1024 * 1024;

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEnt {
    pub rel: String,
    pub full: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: f64,
    pub dev: u64,
    pub ino: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
}

pub fn filetime_ms(meta: &fs::Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub fn build_dir_map(root: &Path) -> Result<HashMap<String, DirEnt>, String> {
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let mut map = HashMap::new();
    for e in walkdir::WalkDir::new(&root)
        .min_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !e.file_type().is_file() && !e.file_type().is_dir() {
            continue;
        }
        let full = e.path().to_path_buf();
        let rel_s = full
            .strip_prefix(&root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| {
                full.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
        if rel_s.is_empty() {
            continue;
        }
        let meta = match fs::metadata(&full) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let (dev, ino) = file_ids(&meta);
        map.insert(
            rel_s.clone(),
            DirEnt {
                rel: rel_s,
                full: full.to_string_lossy().to_string(),
                is_dir,
                size: if is_dir { 0 } else { meta.len() },
                mtime: filetime_ms(&meta),
                dev,
                ino,
                side: None,
            },
        );
    }
    Ok(map)
}

#[cfg(unix)]
fn file_ids(meta: &fs::Metadata) -> (u64, String) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino().to_string())
}

#[cfg(not(unix))]
fn file_ids(_meta: &fs::Metadata) -> (u64, String) {
    (0, "0".into())
}

pub fn same_inode(a: &DirEnt, b: &DirEnt) -> bool {
    a.dev == b.dev && a.ino != "0" && a.ino == b.ino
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
    fn test_build_dir_map_and_binary_differ() {
        let tmp = tempdir().unwrap();
        let sub = tmp.path().join("nested");
        std::fs::create_dir(&sub).unwrap();
        let f1 = sub.join("one.txt");
        let f2 = sub.join("two.txt");
        std::fs::write(&f1, b"identical content").unwrap();
        std::fs::write(&f2, b"identical content").unwrap();

        let map = build_dir_map(tmp.path()).unwrap();
        assert!(map.contains_key("nested"));
        assert!(map.contains_key("nested/one.txt"));

        let diff = binary_differ(&f1, &f2).unwrap();
        assert!(!diff);

        std::fs::write(&f2, b"modified content").unwrap();
        let diff2 = binary_differ(&f1, &f2).unwrap();
        assert!(diff2);
    }
}
