use std::path::{Path, PathBuf};
use std::time::Duration;

use oryn_core::services::fs_config::data_dir;
use oryn_core::thumbs::{CAP_BYTES, Cache, Key, Pixels, dir_under};
use oryn_ui::host::{Image, Keep, KeepPictures};

const SLOW: Duration = Duration::from_millis(4);

pub struct SavedPictures {
    dir: PathBuf,
}

impl SavedPictures {
    pub fn here() -> Option<SavedPictures> {
        let dir = dir_under(&data_dir().ok()?);
        Some(SavedPictures { dir })
    }

    pub fn cache(&self) -> Cache {
        Cache::new(&self.dir, CAP_BYTES)
    }
}

impl KeepPictures for SavedPictures {
    fn find(&self, file: &Path, size: (u32, u32)) -> Result<Image, Keep> {
        let cache = self.cache();
        let key = Key::of(file, size).ok().filter(|_| !cache.holds(file));
        let Some(key) = key else {
            return Err(Box::new(|_, _| {}));
        };
        if let Some(found) = cache.get(&key).and_then(|png| Pixels::unpack(&png)) {
            return Ok(Image {
                width: found.width,
                height: found.height,
                pixels: found.rgba.into(),
            });
        }
        Err(Box::new(move |image, took| {
            if took < SLOW {
                return;
            }
            let png = Pixels::pack(image.width, image.height, &image.pixels);
            if let Some(png) = png {
                let _ = cache.put(&key, &png);
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const SIZE: (u32, u32) = (2, 1);

    fn image() -> Image {
        Image {
            width: 2,
            height: 1,
            pixels: [9, 8, 7, 255, 1, 2, 3, 4].into(),
        }
    }

    fn saved(folder: &Path) -> SavedPictures {
        SavedPictures {
            dir: folder.join("kept"),
        }
    }

    fn keep(saved: &SavedPictures, file: &Path, took: Duration) {
        let keep = saved.find(file, SIZE).expect_err("not kept yet");
        keep(&image(), took);
    }

    #[test]
    fn a_picture_that_took_long_is_found_again_until_the_file_changes() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jpg");
        fs::write(&file, "one").unwrap();
        let saved = saved(folder.path());
        keep(&saved, &file, SLOW);
        let found = saved.find(&file, SIZE).ok().expect("a kept picture");
        assert_eq!((found.width, found.height), SIZE);
        assert_eq!(found.pixels, image().pixels);
        assert!(saved.find(&file, (4, 4)).is_err());
        fs::write(&file, "three").unwrap();
        assert!(saved.find(&file, SIZE).is_err());
    }

    #[test]
    fn a_picture_that_is_made_quickly_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jpg");
        fs::write(&file, "one").unwrap();
        let saved = saved(folder.path());
        keep(&saved, &file, Duration::ZERO);
        assert!(!saved.dir.exists());
    }

    #[test]
    fn a_kept_picture_that_is_broken_is_made_again() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jpg");
        fs::write(&file, "one").unwrap();
        let saved = saved(folder.path());
        keep(&saved, &file, SLOW);
        for kept in fs::read_dir(&saved.dir).unwrap() {
            fs::write(kept.unwrap().path(), "broken").unwrap();
        }
        keep(&saved, &file, SLOW);
        assert!(saved.find(&file, SIZE).is_ok());
    }

    #[test]
    fn nothing_is_kept_of_the_kept_pictures_or_of_a_file_that_is_gone() {
        let folder = tempfile::tempdir().unwrap();
        let saved = saved(folder.path());
        fs::create_dir(&saved.dir).unwrap();
        let own = saved.dir.join("own.png");
        fs::write(&own, "one").unwrap();
        keep(&saved, &own, SLOW);
        keep(&saved, &folder.path().join("gone.jpg"), SLOW);
        assert_eq!(fs::read_dir(&saved.dir).unwrap().count(), 1);
    }

    #[test]
    fn the_program_keeps_its_pictures_in_its_own_folder() {
        let saved = SavedPictures::here().expect("a folder for them");
        assert_eq!(saved.dir, dir_under(&data_dir().unwrap()));
    }
}
