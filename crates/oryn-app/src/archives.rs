use std::cell::RefCell;
use std::path::{Path, PathBuf};

use anyhow::Error;
use oryn_core::plain_error::plain_error;
use oryn_core::services::archive_format::{self, Level};
use oryn_core::services::fs_archive::{NotExtracted, compress_stepwise, extract_stepwise};
use oryn_core::services::origin::{OriginMark, hand_down};
use oryn_core::services::zip_lock::Locked;
use oryn_ui::host::{Archives, Step};
use oryn_ui::{Format, Packing, Trouble, Troubles};

const LOCKED: &str = "it is locked with a password, which Oryn cannot take yet";

pub struct DiskArchives<M> {
    marks: M,
}

impl<M> DiskArchives<M> {
    pub fn new(marks: M) -> DiskArchives<M> {
        DiskArchives { marks }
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
}

fn troubles(error: Error) -> Result<Troubles, String> {
    if error.is::<Locked>() {
        return Err(LOCKED.into());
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
    use std::fs;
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
