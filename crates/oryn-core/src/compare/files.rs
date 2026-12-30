use serde_json::{json, Value};
use std::fs;
use std::path::Path;

use super::shared::{binary_differ, buffer_looks_binary, cannot_read, filetime_ms, MAX_JS_DIFF};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareFilesIn {
    pub left_path: String,
    pub right_path: String,
}

pub fn compare_files(input: CompareFilesIn) -> Result<Value, String> {
    let l = Path::new(&input.left_path);
    let r = Path::new(&input.right_path);
    let ls = fs::metadata(l).map_err(|e| e.to_string())?;
    let rs = fs::metadata(r).map_err(|e| e.to_string())?;
    if !ls.is_file() || !rs.is_file() {
        return Err("Both paths must be regular files.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if ls.dev() == rs.dev() && ls.ino() == rs.ino() && ls.ino() != 0 {
            return Ok(json!({"ok": true, "diff": "", "same": true, "reason": "same-inode"}));
        }
    }
    if ls.len() == rs.len() && (filetime_ms(&ls) - filetime_ms(&rs)).abs() < 2000.0 {
        return Ok(json!({"ok": true, "diff": "", "same": true, "reason": "metadata"}));
    }
    let maxb = ls.len().max(rs.len());
    if maxb <= MAX_JS_DIFF {
        let buf_l = fs::read(l).map_err(|e| e.to_string())?;
        let buf_r = fs::read(r).map_err(|e| e.to_string())?;
        if buf_l == buf_r {
            return Ok(json!({"ok": true, "diff": "", "same": true, "reason": "byte-identical"}));
        }
        if buffer_looks_binary(&buf_l) || buffer_looks_binary(&buf_r) {
            return Ok(json!({
                "ok": true,
                "diff": format!("Binary files differ ({} vs {} bytes).\n", ls.len(), rs.len()),
                "same": false,
                "engine": "binary"
            }));
        }
        let a = String::from_utf8_lossy(&buf_l);
        let b = String::from_utf8_lossy(&buf_r);
        let patch = diffy::create_patch(a.as_ref(), b.as_ref());
        let mut out = format!("--- {}\n+++ {}\n", input.left_path, input.right_path);
        out.push_str(&format!("{}", patch));
        return Ok(json!({"ok": true, "diff": out, "same": false, "engine": "diffy"}));
    }
    if ls.len() != rs.len() {
        return Ok(json!({
            "ok": true,
            "diff": format!("Files differ in size ({} vs {} bytes).\n", ls.len(), rs.len()),
            "same": false,
            "engine": "size-only"
        }));
    }
    match binary_differ(l, r) {
        Ok(false) => Ok(json!({"ok": true, "diff": "", "same": true, "reason": "stream-compare"})),
        _ => Ok(json!({
            "ok": true,
            "diff": "Large files differ; open externally for full diff.\n",
            "same": false,
            "engine": "fallback"
        })),
    }
}

/// Whether two files have the same bytes. It reads them only when they have one size, and never
/// what is no file, as a pipe may give nothing for ever.
pub fn same_content(l: &Path, r: &Path) -> Result<bool, String> {
    let facts = |path| {
        let facts = fs::metadata(path).map_err(|e| cannot_read(path, e))?;
        if facts.is_file() {
            Ok(facts)
        } else {
            Err(cannot_read(path, "It is not a file"))
        }
    };
    let (ls, rs) = (facts(l)?, facts(r)?);
    #[cfg(unix)]
    let one_file = {
        use std::os::unix::fs::MetadataExt;
        (ls.dev(), ls.ino()) == (rs.dev(), rs.ino())
    };
    #[cfg(not(unix))]
    let one_file = l == r;
    if one_file || ls.len() != rs.len() {
        return Ok(one_file);
    }
    Ok(!binary_differ(l, r)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_compare_files_errors() {
        let tmp = tempdir().unwrap();
        let f1 = tmp.path().join("f1.txt");
        let d1 = tmp.path().join("dir");
        std::fs::create_dir(&d1).unwrap();
        std::fs::write(&f1, b"hello").unwrap();

        assert!(compare_files(CompareFilesIn {
            left_path: "missing.txt".into(),
            right_path: f1.to_str().unwrap().into(),
        })
        .is_err());

        assert!(compare_files(CompareFilesIn {
            left_path: d1.to_str().unwrap().into(),
            right_path: f1.to_str().unwrap().into(),
        })
        .is_err());
    }

    #[test]
    fn test_compare_files_identical_and_diffy() {
        let tmp = tempdir().unwrap();
        let f1 = tmp.path().join("left.txt");
        let f2 = tmp.path().join("right.txt");
        let f3 = tmp.path().join("different.txt");

        std::fs::write(&f1, "line 1\nline 2\n").unwrap();
        std::fs::write(&f2, "line 1\nline 2\n").unwrap();
        std::fs::write(&f3, "line 1\nline changed\n").unwrap();

        let same_res = compare_files(CompareFilesIn {
            left_path: f1.to_str().unwrap().into(),
            right_path: f2.to_str().unwrap().into(),
        })
        .unwrap();
        assert_eq!(same_res["ok"], true);
        assert_eq!(same_res["same"], true);

        let diff_res = compare_files(CompareFilesIn {
            left_path: f1.to_str().unwrap().into(),
            right_path: f3.to_str().unwrap().into(),
        })
        .unwrap();
        assert_eq!(diff_res["ok"], true);
        assert_eq!(diff_res["same"], false);
        assert_eq!(diff_res["engine"], "diffy");
        assert!(diff_res["diff"].as_str().unwrap().contains("line changed"));
    }

    #[test]
    fn test_compare_files_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let b1 = tmp.path().join("bin1.dat");
        let b2 = tmp.path().join("bin2.dat");

        std::fs::write(&b1, [0u8, 1, 2, 3, 0, 5]).unwrap();
        std::fs::write(&b2, [0u8, 1, 9, 9, 0, 5, 8]).unwrap();

        let res = compare_files(CompareFilesIn {
            left_path: b1.to_str().unwrap().into(),
            right_path: b2.to_str().unwrap().into(),
        })
        .unwrap();
        assert_eq!(res["ok"], true);
        assert_eq!(res["same"], false);
        assert_eq!(res["engine"], "binary");
    }

    #[test]
    fn the_content_counts_and_not_the_size_or_the_date() {
        let tmp = tempdir().unwrap();
        let at = |name: &str| tmp.path().join(name);
        let long = vec![7; super::super::shared::READ_CHUNK + 5];
        let mut other = long.clone();
        *other.last_mut().unwrap() = 8;
        for (name, bytes) in [
            ("a", &long[..]),
            ("b", &long),
            ("other", &other),
            ("short", b"x"),
            ("empty", b""),
            ("nothing", b""),
        ] {
            std::fs::write(at(name), bytes).unwrap();
        }
        for (l, r, same) in [
            ("a", "a", true),
            ("a", "b", true),
            // Written in the same second, with the same size.
            ("a", "other", false),
            ("a", "short", false),
            ("empty", "short", false),
            ("empty", "nothing", true),
        ] {
            assert_eq!(same_content(&at(l), &at(r)), Ok(same), "{l} {r}");
        }
    }

    #[test]
    fn what_cannot_be_compared_is_named() {
        let tmp = tempdir().unwrap();
        let (file, gone) = (tmp.path().join("a.txt"), tmp.path().join("gone.txt"));
        std::fs::write(&file, "a").unwrap();
        for (l, r) in [(&file, &gone), (&gone, &file), (&gone, &gone)] {
            let why = same_content(l, r).unwrap_err();
            assert!(why.starts_with("Cannot read gone.txt: "), "{why}");
        }
        let why = same_content(tmp.path(), &file).unwrap_err();
        assert!(why.ends_with("It is not a file"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn links_lead_to_their_file_and_a_pipe_is_not_read() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let tmp = tempdir().unwrap();
        let at = |name: &str| tmp.path().join(name);
        std::fs::write(at("a"), "a").unwrap();
        std::fs::hard_link(at("a"), at("hard")).unwrap();
        symlink(at("a"), at("soft")).unwrap();
        symlink(at("gone"), at("broken")).unwrap();
        for link in ["hard", "soft"] {
            assert_eq!(same_content(&at("a"), &at(link)), Ok(true));
        }
        assert!(same_content(&at("a"), &at("broken")).is_err());
        let made = std::process::Command::new("mkfifo")
            .arg(at("pipe"))
            .status();
        assert!(made.unwrap().success());
        for (l, r) in [("a", "pipe"), ("pipe", "pipe")] {
            assert!(same_content(&at(l), &at(r)).is_err());
        }
        assert!(same_content(&at("a"), "/dev/zero".as_ref()).is_err());
        std::fs::write(at("locked"), "b").unwrap();
        let none = std::fs::Permissions::from_mode(0o000);
        std::fs::set_permissions(at("locked"), none).unwrap();
        // Root reads it all the same.
        if std::fs::read(at("locked")).is_err() {
            let why = same_content(&at("a"), &at("locked")).unwrap_err();
            assert!(why.starts_with("Cannot read locked: "), "{why}");
        }
    }
}
