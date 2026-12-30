//! What is in a file, as Quick View shows it. The host reads it.

/// How Quick View shows a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// As what it is: a text. A file that is none as its bytes.
    #[default]
    Whole,
    Bytes,
}

/// A file to read for Quick View: `file` in the folder at `folder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub ticket: u32,
    pub folder: String,
    pub file: String,
    pub way: Way,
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
