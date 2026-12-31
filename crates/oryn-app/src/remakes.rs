use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use oryn_core::picture_batch::{self, Failure, Format, LONGEST_SIDE, Options, Order};
use oryn_core::plain_error::plain_error;
use oryn_core::services::origin::{OriginMark, hand_down};
use oryn_ui::host::Remakes;
use oryn_ui::{PictureFormat, Remake};
use oryn_words::{number, tr};

pub struct DiskRemakes<M> {
    marks: M,
}

impl<M> DiskRemakes<M> {
    pub fn new(marks: M) -> DiskRemakes<M> {
        DiskRemakes { marks }
    }
}

impl<M: OriginMark + Send + Sync> Remakes for DiskRemakes<M> {
    fn remake(
        &self,
        files: &[PathBuf],
        how: Remake,
        to: &Path,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(usize, Result<(), String>),
    ) {
        let order = |(index, file): (usize, &PathBuf)| Order {
            from: file.clone(),
            to: to.join(index.to_string()),
            format: match how.format.unwrap_or_else(|| PictureFormat::of(file)) {
                PictureFormat::Png => Format::Png,
                PictureFormat::Jpeg => Format::Jpeg,
                PictureFormat::WebP => Format::WebP,
            },
        };
        let orders: Vec<_> = files.iter().enumerate().map(order).collect();
        let options = Options {
            fit: how.fit,
            quality: how.quality,
            strip: how.strip,
        };
        picture_batch::run(&orders, options, stop, &mut |index, made| match made {
            Ok(()) => {
                hand_down(&self.marks, &orders[index].from, &orders[index].to);
                tell(index, Ok(()));
            }
            Err(failure) => {
                if let Some(why) = words(failure) {
                    tell(index, Err(why));
                }
            }
        });
    }

    fn png(&self, picture: Vec<u8>) -> Result<Vec<u8>, String> {
        match picture_batch::as_png(picture) {
            Ok(png) => Ok(png.bytes),
            Err(failure) => Err(words(failure).unwrap_or_default()),
        }
    }
}

pub fn words(failure: Failure) -> Option<String> {
    let why = |error: &dyn ToString| plain_error(&error.to_string());
    Some(match failure {
        Failure::Stopped => return None,
        Failure::TooLarge => tr!(
            "it is too large. At most {side} pixels a side fit",
            side = number(LONGEST_SIDE as usize),
        ),
        Failure::Unreadable(_) => tr!("it is damaged or no picture that Oryn can read").into(),
        Failure::Unwritten(error) => why(&error),
        Failure::Io(error) => why(&error),
    })
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Metadata};
    use std::io::{self, ErrorKind};
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Marks(Mutex<Vec<PathBuf>>);

    impl OriginMark for Marks {
        fn read(&self, _: &Path) -> Option<Vec<u8>> {
            Some(b"web".into())
        }

        fn write(&self, path: &Path, _: &Metadata, _: &[u8]) -> io::Result<()> {
            self.0.lock().unwrap().push(path.into());
            Ok(())
        }
    }

    fn picture(width: u8, height: u8) -> Vec<u8> {
        let mut bytes = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec();
        bytes.extend([width, 0, 0, 0, height, 0, 0, 0, 1, 0, 24, 0]);
        bytes.extend([0; 24]);
        let row = (usize::from(width) * 3).next_multiple_of(4);
        bytes.extend(vec![90; row * usize::from(height)]);
        bytes
    }

    #[test]
    fn pictures_are_made_beside_and_what_is_none_is_told() {
        let room = tempfile::tempdir().unwrap();
        let files = ["a.jpg", "b.webp", "c.gif"].map(|name| room.path().join(name));
        let original = picture(40, 20);
        fs::write(&files[0], &original).unwrap();
        fs::write(&files[1], &original).unwrap();
        fs::write(&files[2], "words").unwrap();
        let remakes = DiskRemakes::new(Marks::default());
        let how = Remake {
            fit: Some((10, 10)),
            ..Remake::default()
        };
        let (stop, mut told) = (AtomicBool::new(false), Vec::new());
        remakes.remake(&files, how, room.path(), &stop, &mut |index, made| {
            told.push((index, made));
        });
        told.sort();
        let damaged = "it is damaged or no picture that Oryn can read";
        let right = [(0, Ok(())), (1, Ok(())), (2, Err(damaged.into()))];
        assert_eq!(told, right);
        for (name, start) in [("0", &b"\xff\xd8"[..]), ("1", b"RIFF")] {
            let made = fs::read(room.path().join(name)).unwrap();
            assert!(made.starts_with(start));
        }
        assert_eq!(remakes.marks.0.lock().unwrap().len(), 2);
        assert_eq!(fs::read(&files[0]).unwrap(), original);

        let jpeg = Remake {
            format: Some(PictureFormat::Jpeg),
            ..how
        };
        let to = room.path().join("to");
        fs::create_dir(&to).unwrap();
        remakes.remake(&files[1..2], jpeg, &to, &stop, &mut |_, made| {
            assert_eq!(made, Ok(()));
        });
        let made = fs::read(to.join("0")).unwrap();
        assert!(made.starts_with(b"\xff\xd8"));
        remakes.remake(
            &files[..1],
            jpeg,
            &to,
            &AtomicBool::new(true),
            &mut |_, _| panic!("it is stopped"),
        );
    }

    #[test]
    fn a_copied_picture_becomes_a_png_or_is_told() {
        let remakes = DiskRemakes::new(Marks::default());
        let png = remakes.png(picture(4, 2)).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let why = remakes.png(b"words".into()).unwrap_err();
        assert_eq!(why, "it is damaged or no picture that Oryn can read");
    }

    #[test]
    fn a_failure_has_its_words_unless_it_was_stopped() {
        assert_eq!(words(Failure::Stopped), None);
        let large = words(Failure::TooLarge).unwrap();
        assert!(large.contains("32,768"), "{large}");
        let full = io::Error::from(ErrorKind::StorageFull);
        let full = words(Failure::Io(full)).unwrap();
        assert!(full.contains("space"), "{full}");
    }
}
