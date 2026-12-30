use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::ui::rename::{numbered_name, split_name};

const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;

pub const PRIVILEGE_MESSAGE: &str = "Windows only lets administrators or Developer Mode create links. Turn on Developer Mode in Settings, or run Oryn as administrator.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkState {
    #[default]
    None,
    Ok,
    Broken,
}

pub fn link_name(name: &str, is_dir: bool, exists: impl Fn(&str) -> bool) -> String {
    let (stem, ext) = if is_dir { (name, "") } else { split_name(name) };
    let first = format!("{stem} link{ext}");
    if !exists(&first) {
        return first;
    }
    numbered_name(&first, is_dir, exists)
}

pub fn make_link(target: &Path, link: &Path) -> Result<(), String> {
    symlink(target, link).map_err(|e| link_error(&e))
}

pub fn remove_link(link: &Path) -> io::Result<()> {
    fs::remove_file(link).or_else(|_| fs::remove_dir(link))
}

pub fn link_error(e: &io::Error) -> String {
    if e.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) {
        PRIVILEGE_MESSAGE.into()
    } else {
        format!("Could not make the link: {e}.")
    }
}

pub fn link_target(path: &Path) -> Option<(PathBuf, bool)> {
    let raw = fs::read_link(path).ok()?;
    let full = match (raw.is_absolute(), path.parent()) {
        (false, Some(dir)) => without_dots(&dir.join(raw)),
        _ => raw,
    };
    Some((full, fs::metadata(path).is_ok()))
}

pub fn link_state(path: &Path) -> LinkState {
    match link_target(path) {
        None => LinkState::None,
        Some((_, true)) => LinkState::Ok,
        Some((_, false)) => LinkState::Broken,
    }
}

/// `path` without `.` and `..`. After a link on Unix, `..` is the folder around what it leads to.
fn without_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if cfg!(unix) && out.is_symlink() {
                    let Ok(real) = fs::canonicalize(&out) else {
                        return path.into();
                    };
                    out = real;
                }
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn none(_: &str) -> bool {
        false
    }

    fn linkable() -> Option<tempfile::TempDir> {
        let tmp = tempdir().unwrap();
        let target = tmp.path().join("probe-target");
        fs::write(&target, "x").unwrap();
        make_link(&target, &tmp.path().join("probe-link")).ok()?;
        Some(tmp)
    }

    #[test]
    fn a_file_name_keeps_its_extension() {
        assert_eq!(link_name("a.txt", false, none), "a link.txt");
        assert_eq!(
            link_name("archive.tar.gz", false, none),
            "archive.tar link.gz"
        );
        assert_eq!(link_name("README", false, none), "README link");
        assert_eq!(link_name(".bashrc", false, none), ".bashrc link");
    }

    #[test]
    fn a_folder_name_takes_link_at_the_end() {
        assert_eq!(link_name("photos.2024", true, none), "photos.2024 link");
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let taken = ["a link.txt", "a link (2).txt"];
        let exists = |n: &str| taken.contains(&n);
        assert_eq!(link_name("a.txt", false, exists), "a link (3).txt");
        assert_eq!(link_name("d", true, |n| n == "d link"), "d link (2)");
    }

    #[test]
    fn a_privilege_error_is_explained_in_plain_words() {
        let denied = io::Error::from_raw_os_error(ERROR_PRIVILEGE_NOT_HELD);
        assert_eq!(link_error(&denied), PRIVILEGE_MESSAGE);
        let other = io::Error::new(io::ErrorKind::NotFound, "gone");
        assert_eq!(link_error(&other), "Could not make the link: gone.");
    }

    #[test]
    fn dots_are_folded_and_climb_past_the_start() {
        for (path, folded) in [("a/b/../c/./d", "a/c/d"), ("../x", "../x"), ("./x", "x")] {
            assert_eq!(without_dots(Path::new(path)), PathBuf::from(folded));
        }
    }

    #[cfg(unix)]
    #[test]
    fn dots_after_a_link_count_from_where_it_leads() {
        let tmp = tempdir().unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let (base, far) = (root.join("base"), root.join("far"));
        fs::create_dir(&base).unwrap();
        fs::create_dir_all(far.join("child")).unwrap();
        for folder in [&base, &far] {
            fs::write(folder.join("f"), "x").unwrap();
        }
        let target = |to: &str, name: &str| {
            let link = base.join(name);
            make_link(Path::new(to), &link).unwrap();
            link_target(&link)
        };
        target("../far/child", "alias");
        let right = Some((far.join("f"), true));
        assert_eq!(target("alias/../f", "through"), right);
        assert_eq!(target("../f", "alias/inside"), right);
        target("nowhere", "gone");
        let lost = Some((base.join("gone/../f"), false));
        assert_eq!(target("gone/../f", "lost"), lost);
    }

    #[test]
    fn a_file_and_a_folder_link_point_at_their_originals() {
        let Some(tmp) = linkable() else { return };
        let file = tmp.path().join("f.txt");
        let dir = tmp.path().join("d");
        fs::write(&file, "x").unwrap();
        fs::create_dir(&dir).unwrap();
        let (lf, ld) = (tmp.path().join("f link.txt"), tmp.path().join("d link"));
        make_link(&file, &lf).unwrap();
        make_link(&dir, &ld).unwrap();
        assert_eq!(link_target(&lf), Some((file.clone(), true)));
        assert_eq!(link_target(&ld), Some((dir.clone(), true)));
        assert_eq!(link_state(&lf), LinkState::Ok);
        assert_eq!(fs::read_to_string(&lf).unwrap(), "x");
        assert!(ld.is_dir());
        assert_eq!(link_target(&file), None);
        assert_eq!(link_state(&dir), LinkState::None);
        assert_eq!(link_state(&tmp.path().join("missing")), LinkState::None);
    }

    #[test]
    fn a_link_to_a_deleted_target_is_broken() {
        let Some(tmp) = linkable() else { return };
        let file = tmp.path().join("f.txt");
        fs::write(&file, "x").unwrap();
        let link = tmp.path().join("l");
        make_link(&file, &link).unwrap();
        fs::remove_file(&file).unwrap();
        assert_eq!(link_target(&link), Some((file, false)));
        assert_eq!(link_state(&link), LinkState::Broken);
    }

    #[test]
    fn a_relative_target_is_read_from_the_folder_of_the_link() {
        let Some(tmp) = linkable() else { return };
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("f.txt"), "x").unwrap();
        let link = b.join("rel");
        make_link(&Path::new("..").join("a").join("f.txt"), &link).unwrap();
        assert_eq!(link_target(&link), Some((a.join("f.txt"), true)));
    }

    #[test]
    fn removing_a_link_keeps_the_target() {
        let Some(tmp) = linkable() else { return };
        let dir = tmp.path().join("d");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("keep"), "x").unwrap();
        let file = tmp.path().join("f");
        fs::write(&file, "x").unwrap();
        let (ld, lf) = (tmp.path().join("ld"), tmp.path().join("lf"));
        make_link(&dir, &ld).unwrap();
        make_link(&file, &lf).unwrap();
        remove_link(&ld).unwrap();
        remove_link(&lf).unwrap();
        assert!(ld.symlink_metadata().is_err());
        assert!(lf.symlink_metadata().is_err());
        assert!(dir.join("keep").exists());
        assert!(file.exists());
    }
}
