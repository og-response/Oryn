//! Reads a file for Quick View, and makes its picture if it is one.

use std::path::Path;

use organza::MAX_IMAGE_SIDE;
use organza_desktop::load_image_covering;
use oryn_words::tr;

use super::Read;
use crate::contents::{Contents, Found, Way, within};

/// What is in the file at `path`. A picture that cannot be made is shown as what it is written in.
pub fn contents(read: &Read, path: &Path, way: Way, room: (u32, u32)) -> Result<Contents, String> {
    let size = match read(path, way)? {
        Found::Contents(contents) => return Ok(contents),
        Found::Picture(size) => size,
    };
    if let Some(picture) = picture(path, size, room) {
        return Ok(picture);
    }
    match read(path, Way::Source)? {
        Found::Contents(contents) => Ok(contents),
        Found::Picture(_) => Err(tr!("This picture cannot be shown").into()),
    }
}

/// The whole picture in a file, no larger than `room`.
fn picture(path: &Path, size: Option<(u32, u32)>, room: (u32, u32)) -> Option<Contents> {
    let fitted = |size: (u32, u32)| {
        // A box in the shape of the picture cuts nothing off.
        let (width, height) = within(size, room);
        let image = load_image_covering(path, width, height).ok()?;
        // It is smaller when the picture has another shape.
        let whole = (image.width, image.height) == (width, height);
        whole.then_some(Contents::Picture { image, size })
    };
    size.and_then(fitted)
        .or_else(|| measure(path).and_then(fitted))
}

/// The width and the height of a picture, the right way up. A box that is as wide
/// as can be and one pixel high gets the whole width of it, as none is enlarged.
fn measure(path: &Path) -> Option<(u32, u32)> {
    let wide = load_image_covering(path, MAX_IMAGE_SIDE, 1).ok()?;
    let high = load_image_covering(path, 1, MAX_IMAGE_SIDE).ok()?;
    let size = (wide.width, high.height);
    // A larger one is scaled to these sides, and has another shape.
    (size.0 < MAX_IMAGE_SIDE && size.1 < MAX_IMAGE_SIDE).then_some(size)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;
    use crate::contents::Line;

    /// A file for one test, which goes with it.
    struct Temporary(PathBuf);

    impl Temporary {
        fn new(name: &str, bytes: &[u8]) -> Temporary {
            let name = format!("oryn-read-{}-{name}", std::process::id());
            let path = std::env::temp_dir().join(name);
            std::fs::write(&path, bytes).expect("a file");
            Temporary(path)
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            std::fs::remove_file(&self.0).expect("the file goes");
        }
    }

    /// A bitmap whose pixels are all red.
    fn bitmap(width: u32, height: u32) -> Vec<u8> {
        let row = (width * 3).next_multiple_of(4);
        let mut file = b"BM".to_vec();
        for n in [54 + row * height, 0, 54, 40, width, height] {
            file.extend(n.to_le_bytes());
        }
        file.extend([1, 0, 24, 0]);
        file.resize(54, 0);
        for _ in 0..height {
            let end = file.len() + row as usize;
            file.extend([0, 0, 255].repeat(width as usize));
            file.resize(end, 0);
        }
        file
    }

    /// Finds a picture in every file, of the size that it is told.
    fn reader(size: Option<(u32, u32)>) -> Read {
        Arc::new(move |_, way| {
            Ok(match way {
                Way::Whole => Found::Picture(size),
                _ => Found::Contents(Contents::Lines {
                    lines: vec![Line::default()],
                    cut: None,
                    bytes: way == Way::Bytes,
                }),
            })
        })
    }

    #[test]
    fn a_picture_comes_whole_and_no_larger_than_the_room() {
        let file = Temporary::new("wide.bmp", &bitmap(60, 20));
        // The third is wrong, as for a photo that says in another way how it lies.
        for told in [Some((60, 20)), None, Some((20, 60))] {
            for (room, right) in [((30, 30), (30, 10)), ((500, 500), (60, 20))] {
                let Ok(Contents::Picture { image, size }) =
                    contents(&reader(told), &file.0, Way::Whole, room)
                else {
                    panic!("no picture in {room:?}");
                };
                assert_eq!((image.width, image.height), right, "{told:?}");
                assert_eq!(size, (60, 20), "{told:?}");
                assert_eq!(image.pixels[..4], [255, 0, 0, 255]);
            }
        }
    }

    #[test]
    fn what_is_no_picture_is_shown_as_what_it_is_written_in() {
        let file = Temporary::new("broken.bmp", b"BM and no more");
        for told in [Some((60, 20)), None] {
            let found = contents(&reader(told), &file.0, Way::Whole, (100, 100));
            assert!(matches!(found, Ok(Contents::Lines { bytes: false, .. })));
        }
    }
}
