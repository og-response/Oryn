use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::hidden::is_hidden;
use crate::sealed::is_sealed;
use crate::services::fs_delete::delete_path;
use crate::undo::Change;

const SYSTEM_FILES: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub empty: Vec<PathBuf>,
    pub left_out: usize,
}

#[derive(Debug, Default)]
pub struct Trashed {
    pub done: Vec<PathBuf>,
    pub changes: Vec<Change>,
    pub kept: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

pub(crate) fn is_system_file(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    SYSTEM_FILES.iter().any(|s| s.eq_ignore_ascii_case(&name))
}

fn deepest_first(paths: &mut [PathBuf]) {
    paths.sort_by(|a, b| {
        b.components()
            .count()
            .cmp(&a.components().count())
            .then_with(|| a.cmp(b))
    });
}

pub struct Finder<'a> {
    pub hidden: bool,
    pub stop: &'a AtomicBool,
    pub count: &'a AtomicUsize,
}

impl Finder<'_> {
    pub fn find(&self, root: &Path) -> io::Result<Option<Scan>> {
        let disk = disk(&root.metadata()?);
        root.read_dir()?;
        let mut scan = Scan::default();
        let below = self.hollow(root, disk, &mut scan);
        scan.empty.extend(below.into_iter().flatten());
        scan.empty.sort();
        Ok((!self.stopped()).then_some(scan))
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn hollow(&self, folder: &Path, on: u64, scan: &mut Scan) -> Option<Vec<PathBuf>> {
        self.count.fetch_add(1, Ordering::Relaxed);
        let Ok(entries) = folder.read_dir() else {
            scan.left_out += 1;
            return None;
        };
        let (mut empty, mut below) = (true, Vec::new());
        for entry in entries {
            if self.stopped() {
                return None;
            }
            let Ok(entry) = entry else {
                scan.left_out += 1;
                empty = false;
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                scan.left_out += 1;
                empty = false;
                continue;
            };
            if kind.is_dir() {
                let path = entry.path();
                let enters = self.enters(&entry, on).unwrap_or_else(|_| {
                    scan.left_out += 1;
                    false
                });
                match enters.then(|| self.hollow(&path, on, scan)).flatten() {
                    Some(_) => below.push(path),
                    None => empty = false,
                }
            } else {
                empty &= kind.is_file() && is_system_file(&entry.file_name());
            }
        }
        if empty {
            return Some(below);
        }
        scan.empty.append(&mut below);
        None
    }

    fn enters(&self, entry: &DirEntry, on: u64) -> io::Result<bool> {
        let (name, facts) = (entry.file_name(), entry.metadata()?);
        let shown = self.hidden || !is_hidden(&name.to_string_lossy(), Some(&facts));
        Ok(shown && disk(&facts) == on && !is_sealed(&name))
    }
}

#[cfg(unix)]
fn disk(facts: &fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::dev(facts)
}

#[cfg(not(unix))]
fn disk(_: &fs::Metadata) -> u64 {
    0
}

pub fn is_empty(folder: &Path) -> io::Result<bool> {
    if !folder.symlink_metadata()?.is_dir() {
        return Ok(false);
    }
    for entry in folder.read_dir()? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let nothing = match kind.is_dir() {
            true => is_empty(&entry.path())?,
            false => kind.is_file() && is_system_file(&entry.file_name()),
        };
        if !nothing {
            return Ok(false);
        }
    }
    Ok(true)
}

fn holds_only_system_files(path: &Path, ignore_system: bool) -> std::io::Result<bool> {
    for entry in fs::read_dir(path)? {
        if !(ignore_system && is_system_file(&entry?.file_name())) {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn trash(paths: &[PathBuf], ignore_system: bool) -> Trashed {
    let mut ordered = paths.to_vec();
    deepest_first(&mut ordered);
    let mut out = Trashed::default();
    for path in ordered {
        let moved = match holds_only_system_files(&path, ignore_system) {
            Ok(true) => delete_path(&path.to_string_lossy(), true, None).map_err(|e| e.to_string()),
            Ok(false) => {
                out.kept.push(path);
                continue;
            }
            Err(e) => Err(e.to_string()),
        };
        match moved {
            Ok(()) => {
                out.changes.push(Change::emptied(&path));
                out.done.push(path);
            }
            Err(e) => out.failed.push((path, e)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::Ordering;

    fn run(root: &Path, hidden: bool) -> Scan {
        let finder = Finder {
            hidden,
            stop: &AtomicBool::new(false),
            count: &AtomicUsize::new(0),
        };
        finder.find(root).unwrap().unwrap()
    }

    fn names(root: &Path, scan: &Scan) -> Vec<String> {
        let name = |path: &PathBuf| {
            let name = path.strip_prefix(root).unwrap();
            name.to_str().unwrap().replace('\\', "/")
        };
        scan.empty.iter().map(name).collect()
    }

    fn tree() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        fs::create_dir_all(r.join("nested/inner/deep")).unwrap();
        fs::create_dir_all(r.join("full")).unwrap();
        fs::write(r.join("full/photo.jpg"), "x").unwrap();
        fs::create_dir_all(r.join("junk")).unwrap();
        fs::write(r.join("junk/.DS_Store"), "x").unwrap();
        fs::create_dir_all(r.join("lone")).unwrap();
        t
    }

    #[test]
    fn only_the_topmost_of_nested_empty_folders_is_told() {
        let t = tree();
        let found = run(t.path(), false);
        assert_eq!(names(t.path(), &found), ["junk", "lone", "nested"]);
        assert_eq!(found.left_out, 0);
        fs::write(t.path().join("nested/file"), "x").unwrap();
        let found = run(t.path(), false);
        assert_eq!(names(t.path(), &found), ["junk", "lone", "nested/inner"]);
    }

    #[test]
    fn a_folder_is_empty_when_it_has_only_what_the_system_puts_there() {
        let t = tree();
        let r = t.path();
        for (name, right) in [
            ("nested", true),
            ("junk", true),
            ("full", false),
            ("full/photo.jpg", false),
            ("", false),
        ] {
            assert_eq!(is_empty(&r.join(name)).unwrap(), right, "{name}");
        }
        assert!(is_empty(&r.join("gone")).is_err());
        fs::write(r.join("nested/inner/deep/.late"), "x").unwrap();
        assert!(!is_empty(&r.join("nested")).unwrap());
    }

    #[test]
    fn thumbs_db_and_desktop_ini_count_as_system_files() {
        let t = tempfile::tempdir().unwrap();
        for (dir, file) in [("a", "Thumbs.db"), ("b", "desktop.ini"), ("d", "notes.ini")] {
            fs::create_dir(t.path().join(dir)).unwrap();
            fs::write(t.path().join(dir).join(file), "x").unwrap();
        }
        assert_eq!(names(t.path(), &run(t.path(), true)), ["a", "b"]);
    }

    #[test]
    fn the_root_is_never_listed_even_when_empty() {
        let t = tempfile::tempdir().unwrap();
        assert!(run(t.path(), true).empty.is_empty());
        fs::create_dir(t.path().join("one")).unwrap();
        assert_eq!(names(t.path(), &run(t.path(), true)), ["one"]);
    }

    #[test]
    fn hidden_folders_come_when_they_are_wanted_and_those_of_git_never() {
        let t = tempfile::tempdir().unwrap();
        for name in [".cache", "with/.hidden", "code/.git/refs"] {
            fs::create_dir_all(t.path().join(name)).unwrap();
        }
        assert!(run(t.path(), false).empty.is_empty());
        assert_eq!(names(t.path(), &run(t.path(), true)), [".cache", "with"]);
    }

    #[test]
    fn the_count_follows_every_folder_and_a_stop_ends_it() {
        let t = tree();
        let (stop, count) = (AtomicBool::new(false), AtomicUsize::new(0));
        let finder = Finder {
            hidden: false,
            stop: &stop,
            count: &count,
        };
        assert!(finder.find(t.path()).unwrap().is_some());
        assert_eq!(count.load(Ordering::Relaxed), 7);
        assert!(finder.find(&t.path().join("gone")).is_err());
        assert!(finder.find(&t.path().join("full/photo.jpg")).is_err());
        stop.store(true, Ordering::Relaxed);
        assert!(finder.find(t.path()).unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_not_followed_and_keeps_its_parent() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        fs::create_dir_all(r.join("elsewhere/hollow")).unwrap();
        fs::create_dir(r.join("holder")).unwrap();
        std::os::unix::fs::symlink(r.join("elsewhere"), r.join("holder/link")).unwrap();
        assert_eq!(names(r, &run(r, true)), ["elsewhere"]);
        assert!(!is_empty(&r.join("holder")).unwrap());
        assert!(!is_empty(&r.join("holder/link")).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_folder_is_left_out_and_keeps_its_parents() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        fs::create_dir_all(r.join("outer/locked")).unwrap();
        fs::create_dir(r.join("free")).unwrap();
        let locked = r.join("outer/locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let readable = fs::read_dir(&locked).is_ok();
        let (found, empty) = (run(r, true), is_empty(&r.join("outer")));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        if !readable {
            assert_eq!(names(r, &found), ["free"]);
            assert_eq!(found.left_out, 1);
            assert!(empty.is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_names_what_it_has_but_tells_no_more_is_counted() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        fs::create_dir_all(r.join("shut/inner")).unwrap();
        let shut = r.join("shut");
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o444)).unwrap();
        let told = shut.join("inner").metadata().is_ok();
        let found = run(r, true);
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
        if !told {
            assert_eq!((found.empty.len(), found.left_out), (0, 1));
        }
    }

    #[test]
    fn trash_keeps_a_folder_that_gained_a_file_and_one_that_holds_a_kept_folder() {
        #[cfg(target_os = "macos")]
        let _trash = crate::trash_view::tests::lock();
        let t = tree();
        let r = t.path();
        fs::write(r.join("lone/late.txt"), "x").unwrap();
        let out = trash(
            &[
                r.join("lone"),
                r.join("nested"),
                r.join("nested/inner/deep"),
            ],
            true,
        );
        assert_eq!(out.kept, [r.join("lone"), r.join("nested")]);
        assert!(r.join("lone/late.txt").is_file());
        assert!(r.join("nested/inner").is_dir() && !r.join("nested/inner/deep").exists());
        assert_eq!(out.done, [r.join("nested/inner/deep")]);
        assert_eq!(out.changes.len(), 1);
        assert!(out.failed.is_empty());
    }

    #[test]
    fn trash_refuses_a_folder_with_system_files_when_the_option_is_off() {
        #[cfg(target_os = "macos")]
        let _trash = crate::trash_view::tests::lock();
        let t = tree();
        let out = trash(&[t.path().join("junk")], false);
        assert_eq!(out.kept, [t.path().join("junk")]);
        assert!(t.path().join("junk/.DS_Store").is_file());
    }

    #[test]
    fn trash_reports_a_folder_that_is_gone() {
        #[cfg(target_os = "macos")]
        let _trash = crate::trash_view::tests::lock();
        let t = tempfile::tempdir().unwrap();
        let out = trash(&[t.path().join("missing")], true);
        assert_eq!(out.failed.len(), 1);
        assert!(out.changes.is_empty() && out.kept.is_empty());
    }
}
