use std::path::{Path, PathBuf};

use oryn_core::copy_contents::{Plan, plan};
use oryn_core::picture_batch::{Failure, read_as_png};
use oryn_ui::host::Held;

use crate::remakes::words;

pub fn read(files: &[PathBuf]) -> Result<Held, String> {
    match plan(files) {
        Plan::Text { text, lines } => Ok(Held::Text { text, lines }),
        Plan::Image { path, .. } => match read_as_png(&path) {
            Ok(png) => Ok(Held::Picture {
                png: png.bytes,
                width: png.width,
                height: png.height,
            }),
            Err(failure) => Err(why(&path, failure)),
        },
        Plan::Refuse(why) => Err(why),
    }
}

fn why(path: &Path, failure: Failure) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{name}: {}", words(failure).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::tests::Room;

    #[test]
    fn texts_and_one_picture_are_read_out_of_files() {
        let room = Room::new("texts");
        let file = |name: &str, holds: &[u8]| {
            let path = room.0.join(name);
            std::fs::write(&path, holds).expect("a file");
            path
        };
        let texts = Held::Text {
            text: "one\ntwo\n".into(),
            lines: 2,
        };
        assert_eq!(read(&[file("a.txt", b"one\ntwo\n")]), Ok(texts));
        let told = read(&[file("a.txt", b"\0")]);
        assert_eq!(told, Err("a.txt is not a text".into()));
        let gif =
            b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";
        let Ok(Held::Picture { png, width, height }) = read(&[file("a.gif", gif)]) else {
            panic!("a picture");
        };
        assert_eq!((width, height), (1, 1));
        assert!(png.starts_with(b"\x89PNG"));
        let told = read(&[file("a.png", b"")]);
        let words = "a.png: it is damaged or no picture that Oryn can read";
        assert_eq!(told, Err(words.into()));
    }
}
