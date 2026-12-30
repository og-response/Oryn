//! What is in a file, as Quick View shows it. The host reads it.

use organza::Image;

/// How Quick View shows a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// As what it is: a picture, a page or a text. A file that is none of them as its bytes.
    #[default]
    Whole,
    /// As the text that it is written in.
    Source,
    Bytes,
}

/// A file to read for Quick View: `file` in the folder at `folder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub ticket: u32,
    pub folder: String,
    pub file: String,
    pub way: Way,
    /// The width and the height in pixels that there are for a picture.
    pub room: (u32, u32),
}

/// What a reader finds in a file.
pub enum Found {
    Contents(Contents),
    /// A picture. Its width and height the right way up, if the reader can tell them.
    Picture(Option<(u32, u32)>),
}

/// What Quick View shows of a file. `cut` says how many bytes of the file it
/// is when that is not all of them.
pub enum Contents {
    Lines {
        lines: Vec<Line>,
        cut: Option<u64>,
        /// Whether they are the bytes of the file, and not its text.
        bytes: bool,
    },
    /// The source of a page in Markdown.
    Page { source: String, cut: Option<u64> },
    Picture {
        /// The whole picture, not larger than the room there is for it.
        image: Image,
        /// The width and the height that it has in the file.
        size: (u32, u32),
    },
}

/// A line of text or of bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// What stands before it, such as its number.
    pub mark: String,
    pub parts: Vec<(Tone, String)>,
}

/// What a part of a line is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Keyword,
    Quoted,
    Number,
    Comment,
    Sign,
    Name,
}

/// The size of a picture that is as large as `room` lets it be, and not enlarged.
pub(crate) fn within(size: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let [width, height] = [size.0, size.1].map(|side| f64::from(side.max(1)));
    let scale = (f64::from(room.0) / width).min(f64::from(room.1) / height);
    let side = |side: f64| (side * scale.min(1.)).round().max(1.) as u32;
    (side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_the_room_in_its_own_shape_and_is_not_enlarged() {
        for (size, room, right) in [
            ((400, 200), (100, 100), (100, 50)),
            ((200, 400), (100, 100), (50, 100)),
            ((40, 20), (100, 100), (40, 20)),
            ((60_000, 10), (600, 600), (600, 1)),
            ((0, 0), (100, 100), (1, 1)),
        ] {
            assert_eq!(within(size, room), right, "{size:?} in {room:?}");
        }
    }
}
