//! What Quick View shows of a file.

use std::fs::Metadata;
use std::io;
use std::path::Path;

use oryn_core::cloud::{CloudState, state_of};
use oryn_core::plain_error::plain_error;
use oryn_core::preview::{
    Kind, Lang, Tok, hex_dump, highlight, kind_of, looks_text, picture_size, read_text,
};
use oryn_ui::{Contents, Found, Line, Tone, Way};
use oryn_words::tr;

/// The most bytes that are shown of a text, of a page and of any other file.
const TEXT: usize = 1 << 20;
const PAGE: usize = 128 << 10;
const BYTES: usize = 256 << 10;
/// A picture is read whole, so a larger one is not shown as a picture.
const PICTURE: u64 = 256 << 20;
/// The most characters in a line. What is longer goes on in the next.
const LONG: usize = 4096;
/// The columns from one tab stop to the next.
const TAB: usize = 4;
/// The width of 16 bytes as numbers.
const NUMBERS: usize = 48;

pub fn read(path: &Path, way: Way) -> Result<Found, String> {
    here(path, path.symlink_metadata())?;
    // What a link leads to may be away too.
    let facts = here(path, path.metadata())?;
    // A pipe or a device may never end.
    if !facts.is_file() {
        return Err(tr!("This is not a file that can be shown").into());
    }
    let found = match way {
        Way::Whole => whole(path, facts.len()),
        Way::Source => source(path).map(Found::Contents),
        Way::Bytes => bytes(path).map(Found::Contents),
    };
    found.map_err(plain)
}

/// The facts of a file that is on this computer. A look at what is in any other would download it.
fn here(path: &Path, facts: io::Result<Metadata>) -> Result<Metadata, String> {
    let facts = facts.map_err(plain)?;
    if state_of(path, &facts) == CloudState::Placeholder {
        return Err(tr!("This file is only in the cloud. Open it to download it.").into());
    }
    Ok(facts)
}

fn plain(error: io::Error) -> String {
    plain_error(&error.to_string())
}

fn whole(path: &Path, size: u64) -> io::Result<Found> {
    match kind_of(path) {
        Kind::Image if size <= PICTURE => Ok(Found::Picture(picture_size(path))),
        Kind::Markdown if size > 0 && looks_text(path) => {
            let (source, cut) = read_text(path, PAGE)?;
            let cut = cut.then_some(PAGE as u64);
            Ok(Found::Contents(Contents::Page { source, cut }))
        }
        _ => source(path).map(Found::Contents),
    }
}

/// The lines of a text, and the bytes of a file that is none.
fn source(path: &Path) -> io::Result<Contents> {
    if !looks_text(path) {
        return bytes(path);
    }
    let lang = match kind_of(path) {
        Kind::Code(lang) => Some(lang),
        Kind::Image => Some(Lang::Markup),
        _ => None,
    };
    let (text, cut) = read_text(path, TEXT)?;
    Ok(Contents::Lines {
        lines: lines(&text, lang),
        cut: cut.then_some(TEXT as u64),
        bytes: false,
    })
}

fn lines(text: &str, lang: Option<Lang>) -> Vec<Line> {
    // Some old files have only this at the end of a line.
    let text = text.replace('\r', "\n");
    let mut in_comment = false;
    let mut lines = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = printed(line);
        let parts = match lang {
            Some(lang) => highlight(&line, lang, &mut in_comment),
            None => vec![(Tok::Plain, line)],
        };
        let mark = (index + 1).to_string();
        lines.extend(pieces(mark, parts));
    }
    lines
}

/// The line with spaces in place of its tabs, and without what has no look.
fn printed(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        match c {
            '\t' => {
                let spaces = TAB - column % TAB;
                out.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            c if c.is_control() => {}
            c => {
                out.push(c);
                column += 1;
            }
        }
    }
    out
}

/// A line, and what is over [`LONG`] in lines after it.
fn pieces(mark: String, parts: Vec<(Tok, String)>) -> Vec<Line> {
    let (mut lines, mut room) = (Vec::new(), LONG);
    let mut line = Line {
        mark,
        parts: Vec::new(),
    };
    for (tok, words) in parts {
        let mut rest = words.as_str();
        while !rest.is_empty() {
            if room == 0 {
                lines.push(std::mem::take(&mut line));
                room = LONG;
            }
            let end = rest
                .char_indices()
                .nth(room)
                .map_or(rest.len(), |(at, _)| at);
            let (piece, after) = rest.split_at(end);
            room -= piece.chars().count();
            line.parts.push((tone(tok), piece.into()));
            rest = after;
        }
    }
    lines.push(line);
    lines
}

fn tone(tok: Tok) -> Tone {
    match tok {
        Tok::Plain => Tone::Plain,
        Tok::Keyword => Tone::Keyword,
        Tok::String => Tone::Quoted,
        Tok::Number => Tone::Number,
        Tok::Comment => Tone::Comment,
        Tok::Punct => Tone::Sign,
        Tok::Type => Tone::Name,
    }
}

fn bytes(path: &Path) -> io::Result<Contents> {
    let dump = hex_dump(path, 0, BYTES)?;
    let more = path.metadata()?.len() > BYTES as u64;
    let line = |row: oryn_core::preview::HexLine| Line {
        mark: format!("{:08x}", row.offset),
        parts: vec![
            (Tone::Plain, format!("{:NUMBERS$}  ", row.hex)),
            (Tone::Sign, row.ascii),
        ],
    };
    Ok(Contents::Lines {
        lines: dump.into_iter().map(line).collect(),
        cut: more.then_some(BYTES as u64),
        bytes: true,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use oryn_core::cloud::simulate;

    use super::*;

    struct Room(tempfile::TempDir);

    impl Room {
        fn new() -> Room {
            Room(tempfile::tempdir().expect("a folder"))
        }

        fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
            let path = self.0.path().join(name);
            std::fs::write(&path, bytes).expect("a file");
            path
        }
    }

    /// The lines of a file, how much of it they are, and whether they are its bytes.
    fn lines(path: &Path, way: Way) -> (Vec<Line>, Option<u64>, bool) {
        let found = read(path, way).expect("it can be read");
        let Found::Contents(Contents::Lines { lines, cut, bytes }) = found else {
            panic!("{} is not shown as lines", path.display());
        };
        (lines, cut, bytes)
    }

    /// The same with each line as text.
    fn shown(path: &Path, way: Way) -> (Vec<String>, Option<u64>, bool) {
        let (lines, cut, bytes) = lines(path, way);
        let words = |line: Line| {
            let parts = line.parts.into_iter().map(|(_, words)| words);
            format!("{}|{}", line.mark, parts.collect::<String>())
        };
        (lines.into_iter().map(words).collect(), cut, bytes)
    }

    #[test]
    fn a_text_comes_in_lines_with_their_numbers() {
        let room = Room::new();
        let text = room.file("notes.txt", "a\tb\r\n\r\nпривет\u{1b}[0m\rend\n");
        let lines = ["1|a   b", "2|", "3|привет[0m", "4|end"];
        assert_eq!(
            shown(&text, Way::Whole),
            (lines.map(String::from).to_vec(), None, false)
        );
        let old = room.file(
            "old",
            b"\xcf\xf0\xe8\xe2\xe5\xf2, \xea\xe0\xea \xe4\xe5\xeb\xe0",
        );
        assert_eq!(shown(&old, Way::Whole).0, ["1|Привет, как дела"]);
    }

    #[test]
    fn code_has_colours_and_its_comments_go_over_lines() {
        let room = Room::new();
        let code = room.file("a.rs", "let a = \"x\"; /* one\ntwo */ 5 Vec");
        let (lines, ..) = lines(&code, Way::Whole);
        let part = |line: usize, tone, words: &str| {
            lines[line].parts.contains(&(tone, String::from(words)))
        };
        assert!(part(0, Tone::Keyword, "let") && part(0, Tone::Quoted, "\"x\""));
        assert!(part(0, Tone::Comment, "/* one") && part(1, Tone::Comment, "two */"));
        assert!(part(1, Tone::Number, "5") && part(1, Tone::Name, "Vec"));
    }

    #[test]
    fn an_empty_file_has_no_lines_whatever_it_is_called() {
        let room = Room::new();
        for name in ["a", "a.txt", "a.md", "a.rs", "a.zip"] {
            let file = room.file(name, "");
            for way in [Way::Whole, Way::Source, Way::Bytes] {
                assert!(shown(&file, way).0.is_empty(), "{name} {way:?}");
            }
        }
    }

    #[test]
    fn a_large_file_shows_its_beginning_and_says_so() {
        let room = Room::new();
        let large = room.file("large.log", "0123456789abcde\n".repeat(TEXT / 16 + 1));
        let (lines, cut, _) = shown(&large, Way::Whole);
        assert_eq!((lines.len(), cut), (TEXT / 16, Some(TEXT as u64)));
        let (lines, cut, bytes) = shown(&large, Way::Bytes);
        assert_eq!((lines.len(), cut), (BYTES / 16, Some(BYTES as u64)));
        assert!(bytes);
        let page = room.file("large.md", "word ".repeat(PAGE / 5 + 1));
        assert!(matches!(
            read(&page, Way::Whole),
            Ok(Found::Contents(Contents::Page { source, cut: Some(cut) }))
                if source.len() == PAGE && cut == PAGE as u64
        ));
        let exact = room.file("exact.log", "0123456789abcde\n".repeat(TEXT / 16));
        assert_eq!(shown(&exact, Way::Whole).1, None);
    }

    #[test]
    fn a_long_line_goes_on_in_the_next_without_a_number() {
        let room = Room::new();
        let text = room.file("a.json", format!("\"{}\"\nb", "я".repeat(LONG)));
        let lines = shown(&text, Way::Whole).0;
        assert_eq!(lines[0], format!("1|\"{}", "я".repeat(LONG - 1)));
        assert_eq!(lines[1..], ["|я\"", "2|b"]);
    }

    #[test]
    fn a_file_without_text_shows_its_bytes() {
        let room = Room::new();
        let bytes: Vec<u8> = (0..20).map(|n| n * 4).collect();
        let file = room.file("a.txt", &bytes);
        let first = "00 04 08 0c 10 14 18 1c  20 24 28 2c 30 34 38 3c";
        let last = "40 44 48 4c";
        let right = [
            format!("00000000|{first}  ........ $(,048<"),
            format!("00000010|{last:NUMBERS$}  @DHL"),
        ];
        for way in [Way::Whole, Way::Source, Way::Bytes] {
            assert_eq!(shown(&file, way), (right.to_vec(), None, true), "{way:?}");
        }
    }

    #[test]
    fn a_page_is_shown_as_one_and_as_its_source() {
        let room = Room::new();
        let page = room.file("a.md", "# One\n\ntwo");
        assert!(matches!(
            read(&page, Way::Whole),
            Ok(Found::Contents(Contents::Page { source, cut: None })) if source == "# One\n\ntwo"
        ));
        assert_eq!(shown(&page, Way::Source).0, ["1|# One", "2|", "3|two"]);
    }

    #[test]
    fn a_picture_is_found_by_its_name_and_its_size_in_the_file() {
        let room = Room::new();
        let mut head = b"BM".to_vec();
        for n in [54_u32 + 60 * 20 * 3, 0, 54, 40, 60, 20, 24 << 16 | 1] {
            head.extend(n.to_le_bytes());
        }
        head.resize(54 + 60 * 20 * 3, 0);
        let picture = room.file("a.bmp", &head);
        assert!(matches!(
            read(&picture, Way::Whole),
            Ok(Found::Picture(Some((60, 20))))
        ));
        assert!(matches!(
            read(&room.file("a.heic", "no picture"), Way::Whole),
            Ok(Found::Picture(None))
        ));
        assert_eq!(
            shown(&room.file("a.svg", "<svg/>"), Way::Source).0,
            ["1|<svg/>"]
        );
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        let room = Room::new();
        let trouble = |path: &Path| read(path, Way::Whole).err().expect("no file");
        let gone = trouble(&room.0.path().join("gone.txt"));
        assert!(!gone.is_empty() && !gone.contains("os error"), "{gone}");
        assert_eq!(
            trouble(room.0.path()),
            "This is not a file that can be shown"
        );
    }

    #[test]
    fn a_file_that_is_only_in_the_cloud_is_not_downloaded() {
        let room = Room::new();
        let file = room.file("a.txt", "far away");
        simulate(&file, Some(CloudState::Placeholder));
        for way in [Way::Whole, Way::Source, Way::Bytes] {
            let why = read(&file, way).err().expect("it is not read");
            assert!(why.contains("only in the cloud"), "{why}");
        }
        simulate(&file, None);
        assert_eq!(shown(&file, Way::Whole).0, ["1|far away"]);
    }
}
