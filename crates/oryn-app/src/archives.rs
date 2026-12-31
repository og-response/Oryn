use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::Error;
use oryn_core::plain_error::plain_error;
use oryn_core::services::archive_format::{self, Level};
use oryn_core::services::fs_archive::{
    Index, NotExtracted, Picks, compress_stepwise, extract_picked, extract_stepwise,
};
use oryn_core::services::origin::{OriginMark, hand_down};
use oryn_core::services::zip_lock::Locked;
use oryn_core::vfs::archive_at;
use oryn_ui::host::{Archives, Inside, Packed, Step, Weight};
use oryn_ui::{Format, Packing, Trouble, Troubles};
use oryn_words::{later, tr, translated};

const LOCKED: &str = later!("it is locked with a password, which Oryn cannot take yet");

const REMEMBERED: usize = 2;

#[derive(PartialEq)]
struct Version {
    archive: PathBuf,
    len: u64,
    changed: Option<SystemTime>,
}

impl Version {
    fn of(archive: &Path) -> Result<Version, String> {
        let facts = fs::metadata(archive).map_err(|error| plain_error(&error.to_string()))?;
        Ok(Version {
            archive: archive.into(),
            len: facts.len(),
            changed: facts.modified().ok(),
        })
    }
}

pub struct DiskArchives<M> {
    marks: M,
    indexes: Mutex<Vec<(Version, Arc<Index>)>>,
}

impl<M> DiskArchives<M> {
    pub fn new(marks: M) -> DiskArchives<M> {
        DiskArchives {
            marks,
            indexes: Mutex::default(),
        }
    }

    fn index(&self, archive: &Path) -> Result<Arc<Index>, String> {
        let version = Version::of(archive)?;
        let known = || self.indexes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, index)) = known().iter().find(|(known, _)| *known == version) {
            return Ok(index.clone());
        }
        let index = Index::read(archive, &|_| true);
        let index = Arc::new(index.map_err(|error| plain_error(&format!("{error:#}")))?);
        let mut known = known();
        known.retain(|(other, _)| other.archive != version.archive);
        known.insert(0, (version, index.clone()));
        known.truncate(REMEMBERED);
        Ok(index)
    }
}

impl<M: OriginMark + Send + Sync> Archives for DiskArchives<M> {
    fn extract(&self, archive: &Path, to: &Path, step: &mut Step) -> Result<Troubles, String> {
        let step = RefCell::new(step);
        let done = extract_stepwise(archive, to, &|bytes| (step.borrow_mut())(bytes));
        let troubles = done.map_or_else(troubles, |()| Ok(Troubles::default()))?;
        hand_down(&self.marks, archive, to);
        Ok(troubles)
    }

    fn compress(
        &self,
        files: &[PathBuf],
        to: &Path,
        packing: Packing,
        step: &mut Step,
    ) -> Result<(), String> {
        let step = RefCell::new(step);
        let done = compress_stepwise(files, to, saved(packing), &|bytes| {
            (step.borrow_mut())(bytes)
        });
        done.map_err(|error| plain_error(&format!("{error:#}")))
    }

    fn split(&self, path: &Path) -> Option<(PathBuf, String)> {
        archive_at(path)
    }

    fn list(&self, archive: &Path, folder: &str) -> Result<Vec<Packed>, String> {
        let members = self.index(archive)?.folder(folder);
        let members = members.ok_or(tr!("There is no such folder in the archive"))?;
        let packed = members.into_iter().map(|member| Packed {
            name: member.name,
            folder: member.folder,
            size: member.size,
            modified: member.modified.unwrap_or_default(),
        });
        Ok(packed.collect())
    }

    fn weigh(&self, files: &Inside) -> Result<Weight, String> {
        let (index, picks) = (self.index(&files.archive)?, picks(files));
        Ok(Weight {
            read: index.read_for(&picks),
            written: index.size_of(&picks),
        })
    }

    fn take_out(&self, files: &Inside, to: &Path, step: &mut Step) -> Result<Troubles, String> {
        let step = RefCell::new(step);
        let done = extract_picked(&files.archive, picks(files), to, &|bytes| {
            (step.borrow_mut())(bytes)
        });
        let troubles = done.map_or_else(troubles, |()| Ok(Troubles::default()))?;
        hand_down(&self.marks, &files.archive, to);
        Ok(troubles)
    }
}

fn picks(files: &Inside) -> Picks {
    Picks::new(&files.folder, files.names.iter().cloned())
}

fn troubles(error: Error) -> Result<Troubles, String> {
    if error.is::<Locked>() {
        return Err(translated(LOCKED).into());
    }
    match error.downcast::<NotExtracted>() {
        Ok(NotExtracted(missing)) => {
            let list = missing.into_iter().map(|one| Trouble {
                path: one.name,
                why: plain_error(&one.why),
            });
            let list: Vec<_> = list.collect();
            Ok(Troubles {
                count: list.len(),
                list,
            })
        }
        Err(error) => Err(plain_error(&format!("{error:#}"))),
    }
}

fn saved(packing: Packing) -> archive_format::Packing {
    archive_format::Packing {
        format: match packing.format {
            Format::Zip => archive_format::Format::Zip,
            Format::TarGz => archive_format::Format::TarGz,
            Format::TarXz => archive_format::Format::TarXz,
            Format::TarZst => archive_format::Format::TarZst,
        },
        level: match packing.level {
            oryn_ui::Level::Fast => Level::Fast,
            oryn_ui::Level::Normal => Level::Normal,
            oryn_ui::Level::Smallest => Level::Best,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fs::Metadata;
    use std::io;
    use std::sync::Mutex;

    use oryn_core::services::archive_format::{kind_of, stem_of};
    use oryn_core::services::origin::SystemMark;
    use oryn_core::services::zip_lock::{Cipher, ZipLock};
    use oryn_ui::archive_stem;

    use super::*;
    use crate::start::tests::Room;

    #[derive(Default)]
    struct Web(Mutex<Vec<PathBuf>>);

    impl OriginMark for Web {
        fn read(&self, _: &Path) -> Option<Vec<u8>> {
            Some(b"web".to_vec())
        }

        fn write(&self, path: &Path, _: &Metadata, _: &[u8]) -> io::Result<()> {
            self.0.lock().unwrap().push(path.into());
            Ok(())
        }
    }

    fn filled(name: &str) -> (Room, PathBuf) {
        let room = Room::new(name);
        let folder = room.0.join("Set");
        fs::create_dir_all(folder.join("in")).unwrap();
        fs::write(folder.join("in/a.txt"), "a".repeat(1000)).unwrap();
        fs::create_dir(room.0.join("out")).unwrap();
        (room, folder)
    }

    #[test]
    fn the_window_and_the_core_know_the_same_archives() {
        for name in [
            "a.zip",
            "a.7z",
            "a.tar",
            "a.tar.gz",
            "a.tgz",
            "a.tar.bz2",
            "a.tbz2",
            "a.tbz",
            "a.tar.xz",
            "a.txz",
            "a.tar.zst",
            "a.tzst",
            "A.TAR.ZSTD",
            "a.gz",
            ".zip",
            "a.rar",
            "a",
        ] {
            let stem = kind_of(name).map(|_| stem_of(name));
            assert_eq!(archive_stem(name), stem, "{name}");
        }
        for format in Format::ALL {
            let core = saved(Packing {
                format,
                level: oryn_ui::Level::Normal,
            });
            assert_eq!(core.format.extension(), format.ending());
        }
    }

    #[test]
    fn a_folder_goes_into_each_kind_of_archive_and_comes_out_with_its_origin() {
        let levels = [
            oryn_ui::Level::Fast,
            oryn_ui::Level::Normal,
            oryn_ui::Level::Smallest,
        ];
        for (format, level) in Format::ALL.into_iter().zip(levels.into_iter().cycle()) {
            let (room, folder) = filled("archives-round");
            let archive = room.0.join(format!("a{}", format.ending()));
            let archives = DiskArchives::new(Web::default());
            let mut read = 0;
            let mut step = |bytes| {
                read += bytes;
                true
            };
            let packing = Packing { format, level };
            archives
                .compress(&[folder], &archive, packing, &mut step)
                .unwrap();
            assert_eq!(read, 1000);
            read = 0;
            let out = room.0.join("out");
            let mut step = |bytes| {
                read += bytes;
                true
            };
            let troubles = archives.extract(&archive, &out, &mut step).unwrap();
            assert_eq!(troubles, Troubles::default());
            assert!(read > 0);
            assert_eq!(fs::read(out.join("Set/in/a.txt")).unwrap().len(), 1000);
            let marked = archives.marks.0.into_inner().unwrap();
            assert!(marked.contains(&out.join("Set/in/a.txt")));
        }
    }

    #[test]
    fn an_archive_lists_like_a_folder_and_gives_what_is_picked() {
        let (room, folder) = filled("archives-inside");
        fs::write(folder.join("top.txt"), "top").unwrap();
        let zip = room.0.join("a.zip");
        let archives = DiskArchives::new(Web::default());
        let packing = Packing::default();
        archives
            .compress(&[folder], &zip, packing, &mut |_| true)
            .unwrap();
        assert_eq!(
            archives.split(&zip.join("Set/in")),
            Some((zip.clone(), "Set/in".into()))
        );
        assert_eq!(archives.split(&room.0), None);
        let names = |folder: &str| -> Vec<(String, bool, u64)> {
            let listed = archives.list(&zip, folder).unwrap().into_iter();
            let mut listed: Vec<_> = listed.map(|m| (m.name, m.folder, m.size)).collect();
            listed.sort();
            listed
        };
        assert_eq!(names(""), [("Set".into(), true, 0)]);
        let set = [("in".into(), true, 0), ("top.txt".into(), false, 3)];
        assert_eq!(names("Set"), set);
        assert!(archives.list(&zip, "Set").unwrap()[0].modified > 0);
        assert!(archives.list(&zip, "gone").is_err());

        let files = Inside {
            archive: zip.clone(),
            folder: "Set".into(),
            names: vec!["in".into()],
        };
        let weight = archives.weigh(&files).unwrap();
        assert_eq!(weight.written, 1000);
        assert!(weight.read < 1000);
        let out = room.0.join("out");
        let troubles = archives.take_out(&files, &out, &mut |_| true).unwrap();
        assert_eq!(troubles, Troubles::default());
        assert_eq!(fs::read(out.join("in/a.txt")).unwrap().len(), 1000);
        assert!(!out.join("top.txt").exists());
        let marked = archives.marks.0.lock().unwrap().clone();
        assert!(marked.contains(&out.join("in/a.txt")));
    }

    #[test]
    fn an_archive_that_changes_is_read_again() {
        let (room, folder) = filled("archives-again");
        let archives = DiskArchives::new(SystemMark);
        let paths: Vec<PathBuf> = (0..3).map(|n| room.0.join(format!("{n}.zip"))).collect();
        let pack = |files: &[PathBuf], to: &Path| {
            let done = archives.compress(files, to, Packing::default(), &mut |_| true);
            done.unwrap();
        };
        for path in &paths {
            pack(std::slice::from_ref(&folder), path);
            assert_eq!(archives.list(path, "").unwrap().len(), 1);
        }
        assert_eq!(archives.indexes.lock().unwrap().len(), REMEMBERED);
        let known = archives.index(&paths[2]).unwrap();
        assert!(Arc::ptr_eq(&known, &archives.index(&paths[2]).unwrap()));
        pack(&[folder.join("in"), folder.join("in/a.txt")], &paths[2]);
        assert_eq!(archives.list(&paths[2], "").unwrap().len(), 2);
        assert_eq!(archives.indexes.lock().unwrap().len(), REMEMBERED);
        fs::remove_file(&paths[2]).unwrap();
        assert!(archives.list(&paths[2], "").is_err());
        fs::write(&paths[2], "no zip").unwrap();
        assert!(archives.list(&paths[2], "").is_err());
    }

    #[test]
    fn what_cannot_be_extracted_is_told() {
        let (room, folder) = filled("archives-locked");
        let archives = DiskArchives::new(SystemMark);
        let (zip, out) = (room.0.join("a.zip"), room.0.join("out"));
        let lock = ZipLock {
            cipher: Cipher::Aes256,
            password: "secret".to_string().into(),
        };
        oryn_core::services::fs_archive::compress_zip_locked(&[folder], &zip, Some(&lock)).unwrap();
        let locked = archives.extract(&zip, &out, &mut |_| true);
        assert_eq!(locked, Err(LOCKED.into()));
        fs::write(&zip, "no zip").unwrap();
        assert!(archives.extract(&zip, &out, &mut |_| true).is_err());
        let gone = [room.0.join("gone")];
        let why = archives.compress(&gone, &zip, Packing::default(), &mut |_| true);
        assert!(why.unwrap_err().starts_with("Cannot find"));
    }

    #[test]
    fn items_that_are_left_out_are_listed_with_the_reason() {
        let missing = oryn_core::services::fs_archive::Missing {
            name: "pipe".into(),
            why: "No such file (os error 2)".into(),
        };
        let found = troubles(NotExtracted(vec![missing]).into()).unwrap();
        assert_eq!((found.count, &found.list[0].path[..]), (1, "pipe"));
        assert_eq!(found.list[0].why, "No such file");
    }
}
