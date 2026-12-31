/// Setuid, setgid and sticky, which stay as they are.
pub const SPECIAL: u32 = 0o7000;
/// Read, write and execute for the owner, the group and others.
pub const BITS: u32 = 0o777;

/// The mode of what is in a folder that gets the `chosen` bits. A file never gains execute.
#[cfg(any(unix, test))]
fn tree_mode(chosen: u32, old: u32, is_dir: bool) -> u32 {
    let kept = old & SPECIAL;
    if is_dir {
        kept | chosen & BITS
    } else {
        kept | chosen & 0o666 | old & chosen & 0o111
    }
}

#[cfg(unix)]
pub use unix::{apply, mode_of, Told};

#[cfg(unix)]
mod unix {
    use std::ffi::{CStr, CString, OsStr};
    use std::fs::{File, Metadata};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    use cap_std::fs::{Dir, MetadataExt as _};
    use oryn_words::tr;

    use super::{tree_mode, BITS, SPECIAL};

    const MAX_DEPTH: usize = 256;

    /// Hears of each file and folder whether it was changed, and says whether to go on. A link in
    /// a folder is passed over, with None. A folder that is changed, but whose contents cannot be
    /// read, is told of twice in a row.
    pub type Told<'a> = dyn FnMut(&Path, Option<io::Result<()>>) -> bool + 'a;

    pub fn mode_of(meta: &Metadata) -> u32 {
        meta.mode() & (SPECIAL | BITS)
    }

    fn c_name(name: &OsStr) -> io::Result<CString> {
        CString::new(name.as_bytes()).map_err(io::Error::other)
    }

    fn chmod_at(dir: RawFd, name: &CStr, mode: u32) -> io::Result<()> {
        let done = unsafe {
            libc::fchmodat(
                dir,
                name.as_ptr(),
                mode as libc::mode_t,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if done == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn chmod_fd(fd: RawFd, mode: u32) -> io::Result<()> {
        if unsafe { libc::fchmod(fd, mode as libc::mode_t) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn open_folder(parent: RawFd, name: &CStr) -> io::Result<(Dir, u32)> {
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let fd = unsafe { libc::openat(parent, name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        let dir = Dir::from_std_file(File::from(owned));
        let mode = dir.dir_metadata()?.mode() & (SPECIAL | BITS);
        Ok((dir, mode))
    }

    struct Walk<'a, 'b> {
        told: &'a mut Told<'b>,
        chosen: u32,
        stopped: bool,
    }

    impl Walk<'_, '_> {
        fn tell(&mut self, path: &Path, changed: io::Result<()>) {
            self.stopped |= !(self.told)(path, Some(changed));
        }

        /// Returns whether it has the new mode.
        fn change(&mut self, dir: RawFd, name: &CStr, old: u32, new: u32, path: &Path) -> bool {
            let changed = if old == new {
                Ok(())
            } else {
                chmod_at(dir, name, new)
            };
            let done = changed.is_ok();
            self.tell(path, changed);
            done
        }

        fn change_open(&mut self, dir: &Dir, old: u32, new: u32, path: &Path) {
            let changed = if old == new {
                Ok(())
            } else {
                chmod_fd(dir.as_raw_fd(), new)
            };
            self.tell(path, changed);
        }

        fn folder(&mut self, parent: RawFd, name: &CStr, seen: u32, path: &Path, depth: usize) {
            if depth > MAX_DEPTH {
                return self.tell(
                    path,
                    Err(io::Error::other(tr!("the folders are nested too deeply"))),
                );
            }
            let (dir, old) = match open_folder(parent, name) {
                Ok(opened) => opened,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                    let new = tree_mode(self.chosen, seen, true);
                    if !self.change(parent, name, seen, new, path) || self.stopped {
                        return;
                    }
                    return match open_folder(parent, name) {
                        Ok((dir, _)) => self.entries(&dir, path, depth),
                        Err(e) => self.tell(path, Err(e)),
                    };
                }
                Err(e) => return self.tell(path, Err(e)),
            };
            let new = tree_mode(self.chosen, old, true);
            // One that takes away the access to itself comes after what is in it.
            let first = new & 0o500 == 0o500;
            if first {
                self.change_open(&dir, old, new, path);
            }
            if !self.stopped {
                self.entries(&dir, path, depth);
            }
            if !first && !self.stopped {
                self.change_open(&dir, old, new, path);
            }
        }

        fn entries(&mut self, dir: &Dir, path: &Path, depth: usize) {
            let list = match dir.entries() {
                Ok(list) => list,
                Err(e) => return self.tell(path, Err(e)),
            };
            for entry in list {
                if self.stopped {
                    return;
                }
                let mut inner = path.to_path_buf();
                let found = entry.and_then(|entry| {
                    let name = entry.file_name();
                    inner.push(&name);
                    Ok((c_name(&name)?, dir.symlink_metadata(&name)?))
                });
                let (name, meta) = match found {
                    Ok(found) => found,
                    Err(e) => {
                        self.tell(&inner, Err(e));
                        continue;
                    }
                };
                let old = meta.mode() & (SPECIAL | BITS);
                if meta.is_dir() {
                    self.folder(dir.as_raw_fd(), &name, old, &inner, depth + 1);
                } else if meta.file_type().is_symlink() {
                    self.stopped |= !(self.told)(&inner, None);
                } else {
                    let new = tree_mode(self.chosen, old, false);
                    self.change(dir.as_raw_fd(), &name, old, new, &inner);
                }
            }
        }
    }

    /// Gives `path` the permissions in `mode`, and what is in it too if `contents`. What a link
    /// leads to stays as it is, and so do setuid, setgid and sticky.
    pub fn apply(path: &Path, mode: u32, contents: bool, told: &mut Told) {
        let mut walk = Walk {
            told,
            chosen: mode & BITS,
            stopped: false,
        };
        let top = path
            .symlink_metadata()
            .and_then(|meta| Ok((meta, c_name(path.as_os_str())?)));
        match top {
            Ok((meta, _)) if meta.is_symlink() => {
                let why = io::Error::other(tr!("a link has no permissions of its own"));
                walk.tell(path, Err(why));
            }
            Ok((meta, name)) => {
                let old = mode_of(&meta);
                if contents && meta.is_dir() {
                    walk.folder(libc::AT_FDCWD, &name, old, path, 0);
                } else {
                    let new = old & SPECIAL | mode & BITS;
                    walk.change(libc::AT_FDCWD, &name, old, new, path);
                }
            }
            Err(e) => walk.tell(path, Err(e)),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::fs;

        #[test]
        fn what_takes_the_place_of_a_folder_is_reported_and_left_alone() {
            let tmp = tempfile::tempdir().unwrap();
            let (outside, file, link) = (
                tmp.path().join("outside"),
                tmp.path().join("file"),
                tmp.path().join("link"),
            );
            fs::create_dir(&outside).unwrap();
            for inner in [&outside.join("inner"), &file] {
                fs::write(inner, "i").unwrap();
            }
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            let kept = [&outside, &outside.join("inner"), &file]
                .map(|path| (path.clone(), mode_of(&path.symlink_metadata().unwrap())));
            for swapped in [&file, &link] {
                let mut heard = Vec::new();
                let mut walk = Walk {
                    told: &mut |path, changed| {
                        let changed = changed.is_some_and(|changed| changed.is_ok());
                        heard.push((path.to_path_buf(), changed));
                        true
                    },
                    chosen: 0o711,
                    stopped: false,
                };
                let name = c_name(swapped.as_os_str()).unwrap();
                walk.folder(libc::AT_FDCWD, &name, 0o755, swapped, 0);
                assert_eq!(heard, [(swapped.clone(), false)]);
            }
            for (path, mode) in kept {
                assert_eq!(mode_of(&path.symlink_metadata().unwrap()), mode, "{path:?}");
            }
        }
    }
}

#[cfg(windows)]
pub use windows_attrs::{attributes, set_attributes};

#[cfg(windows)]
mod windows_attrs {
    use std::fs::Metadata;
    use std::io;
    use std::os::windows::fs::MetadataExt;
    use std::path::Path;

    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_FLAGS_AND_ATTRIBUTES};

    const READONLY: u32 = 0x1;
    const HIDDEN: u32 = 0x2;
    const NORMAL: u32 = 0x80;
    /// What a program can set: also the marks of a file that OneDrive keeps on this device
    /// (0x80000) or only in the cloud (0x100000).
    const SETTABLE: u32 =
        0x1 | 0x2 | 0x4 | 0x20 | 0x100 | 0x1000 | 0x2000 | 0x20000 | 0x80000 | 0x100000;

    /// Whether a file is read-only, and whether it is hidden.
    pub fn attributes(meta: &Metadata) -> (bool, bool) {
        let attrs = meta.file_attributes();
        (attrs & READONLY != 0, attrs & HIDDEN != 0)
    }

    pub fn set_attributes(path: &Path, readonly: bool, hidden: bool) -> io::Result<()> {
        let old = path.symlink_metadata()?.file_attributes();
        let mut new = old & SETTABLE & !(READONLY | HIDDEN);
        if readonly {
            new |= READONLY;
        }
        if hidden {
            new |= HIDDEN;
        }
        if new == 0 {
            new = NORMAL;
        }
        unsafe { SetFileAttributesW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(new)) }
            .map_err(|e| io::Error::from_raw_os_error((e.code().0 as u32 & 0xFFFF) as i32))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn read_only_and_hidden_change_and_all_other_marks_stay() {
            const SYSTEM: u32 = 0x4;
            const ARCHIVE: u32 = 0x20;
            const PINNED: u32 = 0x80000;
            const UNPINNED: u32 = 0x100000;
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join("a.txt");
            std::fs::write(&file, "a").unwrap();
            let facts = || file.symlink_metadata().unwrap();
            let now = || facts().file_attributes();
            for others in [ARCHIVE, SYSTEM | ARCHIVE, PINNED, ARCHIVE | UNPINNED] {
                unsafe {
                    SetFileAttributesW(&HSTRING::from(&*file), FILE_FLAGS_AND_ATTRIBUTES(others))
                }
                .unwrap();
                assert_eq!(now(), others);
                for (readonly, hidden) in [(true, false), (true, true), (false, true)] {
                    set_attributes(&file, readonly, hidden).unwrap();
                    assert_eq!(attributes(&facts()), (readonly, hidden));
                    assert_eq!(now() & !(READONLY | HIDDEN), others);
                }
                set_attributes(&file, false, false).unwrap();
                assert_eq!(now(), others);
            }
        }

        #[test]
        fn a_file_that_cannot_be_changed_says_why_in_a_way_that_can_be_told_apart() {
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join("a.txt");
            std::fs::write(&file, "a").unwrap();
            let access = |how: &[&str]| {
                let mut icacls = std::process::Command::new("icacls");
                let done = icacls.arg(&file).args(how).output().unwrap();
                assert!(done.status.success(), "{done:?}");
            };
            // This is everyone, in every language of Windows.
            let everyone = "*S-1-1-0";
            access(&["/deny", &format!("{everyone}:(WA)")]);
            let refused = set_attributes(&file, true, false);
            access(&["/remove:d", everyone]);
            assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents_give_folders_the_bits_and_files_never_gain_execute() {
        assert_eq!(tree_mode(0o755, 0o700, true), 0o755);
        assert_eq!(tree_mode(0o755, 0o600, false), 0o644);
        assert_eq!(tree_mode(0o755, 0o700, false), 0o744);
        assert_eq!(tree_mode(0o644, 0o755, false), 0o644);
        assert_eq!(tree_mode(0o750, 0o1700, true), 0o1750);
    }

    #[cfg(unix)]
    mod on_disk {
        use super::super::*;
        use std::fs;
        use std::os::unix::fs::{symlink, PermissionsExt};
        use std::path::Path;

        fn set(path: &Path, mode: u32) {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }

        fn mode(path: &Path) -> u32 {
            mode_of(&path.symlink_metadata().unwrap())
        }

        /// How many were changed, which were not and why, and how many links were passed over.
        #[derive(Default)]
        struct Report {
            done: usize,
            failed: Vec<(String, String)>,
            links: usize,
        }

        /// Applies it, and has `also` look on after each file and say whether to go on.
        fn apply_and(
            path: &Path,
            mode: u32,
            contents: bool,
            mut also: impl FnMut(&Path) -> bool,
        ) -> Report {
            let mut report = Report::default();
            let above = path.parent().unwrap();
            apply(path, mode, contents, &mut |file, changed| {
                let name = file.strip_prefix(above).unwrap().to_string_lossy();
                match changed {
                    Some(Ok(())) => report.done += 1,
                    Some(Err(e)) => report.failed.push((name.into_owned(), e.to_string())),
                    None => report.links += 1,
                }
                also(file)
            });
            report
        }

        fn change(path: &Path, mode: u32, contents: bool) -> Report {
            apply_and(path, mode, contents, |_| true)
        }

        #[test]
        fn one_file_gets_the_exact_mode_and_a_link_is_refused() {
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join("run.sh");
            fs::write(&file, "x").unwrap();
            set(&file, 0o644);
            let report = change(&file, 0o750, true);
            assert_eq!(mode(&file), 0o750);
            assert_eq!(report.done, 1);
            assert!(report.failed.is_empty());

            set(&file, 0o4755);
            change(&file, 0o700, false);
            assert_eq!(mode(&file), 0o4700);
            set(&file, 0o644);
            change(&file, 0o4600, false);
            assert_eq!(mode(&file), 0o600);

            let link = tmp.path().join("link");
            symlink(&file, &link).unwrap();
            let report = change(&link, 0o777, false);
            assert_eq!(mode(&file), 0o600);
            assert_eq!(report.failed.len(), 1);
            assert_eq!(report.done, 0);

            let gone = change(&tmp.path().join("gone"), 0o600, false);
            assert_eq!(gone.failed.len(), 1);
        }

        #[test]
        fn contents_change_but_links_and_their_targets_do_not() {
            let tmp = tempfile::tempdir().unwrap();
            let outside = tmp.path().join("outside");
            fs::create_dir(&outside).unwrap();
            fs::write(outside.join("secret"), "s").unwrap();
            set(&outside.join("secret"), 0o640);
            set(&outside, 0o750);
            let top = tmp.path().join("top");
            fs::create_dir_all(top.join("sub")).unwrap();
            fs::write(top.join("plain.txt"), "p").unwrap();
            fs::write(top.join("ready.txt"), "r").unwrap();
            set(&top.join("ready.txt"), 0o644);
            fs::write(top.join("sub/tool"), "t").unwrap();
            set(&top.join("plain.txt"), 0o600);
            set(&top.join("sub/tool"), 0o700);
            symlink(outside.join("secret"), top.join("to-file")).unwrap();
            symlink(&outside, top.join("to-dir")).unwrap();

            let report = change(&top, 0o755, true);
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            assert_eq!((report.done, report.links), (5, 2));
            assert_eq!(mode(&top), 0o755);
            assert_eq!(mode(&top.join("sub")), 0o755);
            assert_eq!(mode(&top.join("plain.txt")), 0o644);
            assert_eq!(mode(&top.join("sub/tool")), 0o744);
            assert_eq!(mode(&outside), 0o750);
            assert_eq!(mode(&outside.join("secret")), 0o640);
        }

        #[test]
        fn a_folder_that_takes_away_access_is_changed_after_its_contents() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(top.join("sub")).unwrap();
            fs::write(top.join("sub/f"), "f").unwrap();
            let report = change(&top, 0o000, true);
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            assert_eq!(report.done, 3);
            assert_eq!(mode(&top), 0o000);
            let report = change(&top, 0o700, true);
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            assert_eq!(mode(&top.join("sub")), 0o700);
            assert_eq!(mode(&top.join("sub/f")), 0o600);
        }

        #[test]
        fn a_failure_in_the_middle_is_named_and_the_rest_still_change() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(top.join("locked")).unwrap();
            fs::write(top.join("locked/inner"), "i").unwrap();
            fs::write(top.join("after"), "a").unwrap();
            set(&top.join("locked"), 0o600);

            let report = change(&top, 0o600, true);
            set(&top, 0o700);
            set(&top.join("locked"), 0o700);
            assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
            assert!(report.failed[0].0.starts_with("top/locked"));
            assert_eq!(mode(&top.join("after")), 0o600);
            assert_eq!(report.done, 3);
        }

        #[test]
        fn a_stop_in_the_middle_leaves_the_waiting_folders_as_they_were() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(top.join("sub")).unwrap();
            for name in ["f1", "f2"] {
                fs::write(top.join("sub").join(name), "f").unwrap();
                set(&top.join("sub").join(name), 0o644);
            }
            set(&top.join("sub"), 0o755);
            set(&top, 0o755);
            let report = apply_and(&top, 0o600, true, |_| false);
            assert_eq!(report.done, 1);
            assert_eq!(mode(&top), 0o755);
            assert_eq!(mode(&top.join("sub")), 0o755);
        }

        #[test]
        fn a_stop_at_a_link_leaves_the_waiting_folder_as_it_was() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(&top).unwrap();
            for name in ["one", "two"] {
                symlink("nowhere", top.join(name)).unwrap();
            }
            set(&top, 0o755);
            let report = apply_and(&top, 0o000, true, |_| false);
            assert_eq!((report.done, report.links), (0, 1));
            assert_eq!(mode(&top), 0o755);
        }

        #[test]
        fn a_tree_nested_too_deeply_is_reported() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            let mut deep = top.clone();
            for _ in 0..260 {
                deep.push("d");
            }
            fs::create_dir_all(&deep).unwrap();
            let report = change(&top, 0o755, true);
            assert_eq!(report.failed.len(), 1);
            assert_eq!(report.failed[0].1, "the folders are nested too deeply");
        }

        #[test]
        fn an_item_that_vanishes_during_the_walk_is_reported() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(&top).unwrap();
            for name in ["a", "b"] {
                fs::write(top.join(name), "x").unwrap();
            }
            let report = apply_and(&top, 0o600, true, |_| {
                for entry in fs::read_dir(&top).unwrap().flatten() {
                    let _ = fs::remove_file(entry.path());
                }
                true
            });
            assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
            assert!(["top/a", "top/b"].contains(&&report.failed[0].0[..]));
        }

        #[test]
        fn a_folder_that_stays_unreadable_is_changed_and_reported() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(top.join("shut")).unwrap();
            fs::create_dir_all(top.join("same")).unwrap();
            set(&top.join("same"), 0o700);
            set(&top.join("shut"), 0o000);
            let report = change(&top, 0o700, true);
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            assert_eq!(mode(&top.join("shut")), 0o700);
            assert_eq!(mode(&top.join("same")), 0o700);

            set(&top.join("shut"), 0o000);
            let mut told = Vec::new();
            let report = apply_and(&top.join("shut"), 0o300, true, |path| {
                told.push(path.to_path_buf());
                true
            });
            assert_eq!((report.done, report.failed.len()), (1, 1));
            assert_eq!(told, [top.join("shut"), top.join("shut")]);

            set(&top.join("shut"), 0o000);
            let report = change(&top, 0o300, true);
            set(&top, 0o700);
            set(&top.join("shut"), 0o700);
            assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
            assert_eq!(report.failed[0].0, "top/shut");
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn a_locked_file_and_folder_are_listed_and_left_alone() {
            use std::process::Command;
            let flags = |flag: &str, path: &Path| {
                assert!(Command::new("chflags")
                    .arg(flag)
                    .arg(path)
                    .status()
                    .unwrap()
                    .success());
            };
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(top.join("box")).unwrap();
            fs::write(top.join("file"), "f").unwrap();
            set(&top.join("file"), 0o644);
            set(&top.join("box"), 0o755);
            flags("uchg", &top.join("file"));
            flags("uchg", &top.join("box"));
            let report = change(&top, 0o700, true);
            flags("nouchg", &top.join("file"));
            flags("nouchg", &top.join("box"));
            let mut names: Vec<_> = report.failed.iter().map(|f| f.0.as_str()).collect();
            names.sort();
            assert_eq!(names, ["top/box", "top/file"]);
            assert_eq!(mode(&top.join("file")), 0o644);
        }

        #[test]
        fn a_stop_leaves_the_contents_of_a_folder_that_could_not_be_read_before() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(&top).unwrap();
            fs::write(top.join("f"), "f").unwrap();
            set(&top.join("f"), 0o600);
            set(&top, 0o000);
            let report = apply_and(&top, 0o755, true, |_| false);
            assert_eq!((report.done, report.failed.len()), (1, 0));
            assert_eq!(mode(&top), 0o755);
            assert_eq!(mode(&top.join("f")), 0o600);
        }

        #[test]
        fn what_belongs_to_the_system_refuses_the_change_and_says_why() {
            if unsafe { libc::geteuid() } == 0 {
                return;
            }
            for (path, contents) in [("/dev/null", false), ("/dev", true)] {
                let path = Path::new(path);
                let before = mode(path);
                // It ends after the first, which is the folder itself.
                let report = apply_and(path, 0o700, contents, |_| false);
                assert_eq!((report.done, report.failed.len()), (0, 1));
                assert!(
                    report.failed[0].1.contains("not permitted"),
                    "{:?}",
                    report.failed
                );
                assert_eq!(mode(path), before);
            }
        }

        #[test]
        fn a_stop_after_the_folder_leaves_its_contents() {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().join("top");
            fs::create_dir_all(&top).unwrap();
            fs::write(top.join("f"), "f").unwrap();
            set(&top.join("f"), 0o600);
            set(&top, 0o700);
            let report = apply_and(&top, 0o755, true, |_| false);
            assert_eq!(report.done, 1);
            assert_eq!(mode(&top), 0o755);
            assert_eq!(mode(&top.join("f")), 0o600);
        }
    }
}
