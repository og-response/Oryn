use std::fs::Metadata;
use std::io;
use std::path::Path;
use walkdir::WalkDir;

pub trait OriginMark {
    fn read(&self, path: &Path) -> Option<Vec<u8>>;
    fn write(&self, path: &Path, facts: &Metadata, mark: &[u8]) -> io::Result<()>;
}

pub fn hand_down(marks: &dyn OriginMark, from: &Path, to: &Path) {
    let Some(mark) = marks.read(from) else {
        return;
    };
    for entry in WalkDir::new(to).into_iter().flatten() {
        if let Ok(facts) = entry.metadata() {
            if !facts.is_symlink() {
                let _ = marks.write(entry.path(), &facts, &mark);
            }
        }
    }
}

pub struct SystemMark;

#[cfg(target_os = "macos")]
impl OriginMark for SystemMark {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        xattr::get(path, QUARANTINE).ok().flatten()
    }

    fn write(&self, path: &Path, facts: &Metadata, mark: &[u8]) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let mode = facts.permissions().mode();
        let locked = mode & 0o200 == 0;
        let set = |mode| std::fs::set_permissions(path, PermissionsExt::from_mode(mode));
        if locked {
            set(mode | 0o200)?;
        }
        let written = xattr::set(path, QUARANTINE, mark);
        if locked {
            set(mode)?;
        }
        written
    }
}

#[cfg(target_os = "macos")]
const QUARANTINE: &str = "com.apple.quarantine";

#[cfg(windows)]
impl OriginMark for SystemMark {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut mark = Vec::new();
        let stream = std::fs::File::open(zone_of(path)).ok()?;
        stream.take(MOST).read_to_end(&mut mark).ok()?;
        Some(mark)
    }

    fn write(&self, path: &Path, facts: &Metadata, mark: &[u8]) -> io::Result<()> {
        if facts.is_dir() {
            return Ok(());
        }
        std::fs::write(zone_of(path), mark)?;
        let times = std::fs::FileTimes::new().set_modified(facts.modified()?);
        let file = std::fs::File::options().write(true).open(path)?;
        file.set_times(times)
    }
}

#[cfg(windows)]
const MOST: u64 = 64 * 1024;

#[cfg(windows)]
fn zone_of(path: &Path) -> std::path::PathBuf {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    stream.into()
}

#[cfg(not(any(target_os = "macos", windows)))]
impl OriginMark for SystemMark {
    fn read(&self, _: &Path) -> Option<Vec<u8>> {
        None
    }

    fn write(&self, _: &Path, _: &Metadata, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs;

    #[derive(Default)]
    struct Noted {
        mark: Option<Vec<u8>>,
        written: RefCell<Vec<String>>,
    }

    impl OriginMark for Noted {
        fn read(&self, _: &Path) -> Option<Vec<u8>> {
            self.mark.clone()
        }

        fn write(&self, path: &Path, _: &Metadata, mark: &[u8]) -> io::Result<()> {
            let name = path.file_name().unwrap().to_string_lossy();
            let mark = String::from_utf8_lossy(mark);
            self.written.borrow_mut().push(format!("{name} {mark}"));
            Err(io::Error::other("this disk keeps no marks"))
        }
    }

    fn tree() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("out/in")).unwrap();
        fs::write(tmp.path().join("out/in/a.txt"), "a").unwrap();
        fs::write(tmp.path().join("beside.txt"), "b").unwrap();
        tmp
    }

    #[test]
    fn what_came_out_gets_the_mark_and_a_link_does_not_pass_it_on() {
        let tmp = tree();
        #[cfg(unix)]
        std::os::unix::fs::symlink("../beside.txt", tmp.path().join("out/link")).unwrap();
        let marks = Noted {
            mark: Some(b"web".to_vec()),
            ..Noted::default()
        };
        hand_down(&marks, Path::new("a.zip"), &tmp.path().join("out"));
        let written = marks.written.into_inner();
        assert_eq!(written, ["out web", "in web", "a.txt web"]);
    }

    #[test]
    fn nothing_is_marked_for_an_archive_without_a_mark() {
        let marks = Noted::default();
        hand_down(&marks, Path::new("a.zip"), tree().path());
        assert!(marks.written.into_inner().is_empty());
    }

    #[test]
    fn the_mark_of_the_system_goes_from_the_archive_to_its_files() {
        let tmp = tree();
        let (archive, out) = (tmp.path().join("beside.txt"), tmp.path().join("out"));
        let file = out.join("in/a.txt");
        let mut only_read = fs::metadata(&file).unwrap().permissions();
        only_read.set_readonly(cfg!(target_os = "macos"));
        fs::set_permissions(&file, only_read.clone()).unwrap();
        let before = fs::metadata(&file).unwrap().modified().unwrap();
        let mark = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        let facts = fs::metadata(&archive).unwrap();
        SystemMark.write(&archive, &facts, mark).unwrap();
        hand_down(&SystemMark, &archive, &out);
        let keeps = cfg!(any(windows, target_os = "macos"));
        let kept = SystemMark.read(&file);
        assert_eq!(kept.as_deref(), keeps.then_some(&mark[..]));
        let after = fs::metadata(&file).unwrap();
        assert_eq!(after.modified().unwrap(), before);
        assert_eq!(after.permissions(), only_read);
    }
}
