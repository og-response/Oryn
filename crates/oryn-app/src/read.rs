mod media;
mod pages;
mod papers;
#[cfg(test)]
pub(crate) mod shed;

use std::fmt::Display;
use std::fs::Metadata;
use std::io;
use std::path::Path;

use oryn_core::helper::{AudioOutput, Helpers};
use oryn_core::media::MediaProbe;
use oryn_core::media::frames::VideoFrames;
use oryn_core::office::OfficeReader;
use oryn_core::pdf::PdfEngine;

use oryn_core::cloud::{CloudState, state_of};
use oryn_core::plain_error::plain_error;
use oryn_core::preview::{
    Kind, Lang, Tok, hex_dump, highlight, kind_of, looks_text, picture_size, read_text,
};
use oryn_ui::{Contents, Found, Line, Tone, Way};
use oryn_words::tr;

pub const TEXT: usize = 1 << 20;
const PAGE: usize = 128 << 10;
const BYTES: usize = 256 << 10;
const PICTURE: u64 = 256 << 20;
const LONG: usize = 4096;
const TAB: usize = 4;
const NUMBERS: usize = 48;

pub struct Reader {
    pub pdf: Box<dyn PdfEngine>,
    pub office: Box<dyn OfficeReader>,
    pub media: Box<dyn MediaProbe>,
    pub sound: Box<dyn AudioOutput>,
    pub frames: Box<dyn VideoFrames>,
}

impl Reader {
    pub fn new(helpers: Helpers, frames: Box<dyn VideoFrames>) -> Reader {
        Reader {
            pdf: Box::new(helpers.clone()),
            office: Box::new(helpers.clone()),
            media: Box::new(helpers.clone()),
            sound: Box::new(helpers),
            frames,
        }
    }

    pub fn read(&self, path: &Path, way: Way) -> Result<Found, String> {
        here(path, path.symlink_metadata())?;
        let facts = here(path, path.metadata())?;
        if !facts.is_file() {
            return Err(tr!("This is not a file that can be shown").into());
        }
        let found = match way {
            Way::Whole => self.whole(path, facts.len()),
            Way::Source => source(path).map(Found::Contents).map_err(Into::into),
            Way::Bytes => bytes(path).map(Found::Contents).map_err(Into::into),
        };
        found.map_err(plain)
    }

    fn whole(&self, path: &Path, size: u64) -> anyhow::Result<Found> {
        let contents = match kind_of(path) {
            _ if size == 0 => source(path)?,
            Kind::Image if size <= PICTURE => return Ok(Found::Picture(picture_size(path))),
            Kind::Markdown if looks_text(path) => {
                let (source, cut) = read_text(path, PAGE)?;
                let cut = cut.then_some(PAGE as u64);
                Contents::Page { source, cut }
            }
            Kind::Pdf => pages::pages(&*self.pdf, path)?,
            Kind::Office => papers::paper(&*self.office, path)?,
            Kind::Audio => media::sound(&*self.media, &*self.sound, path)?,
            Kind::Video => media::film(&*self.media, &*self.frames, path)?,
            _ => source(path)?,
        };
        Ok(Found::Contents(contents))
    }
}

pub fn here(path: &Path, facts: io::Result<Metadata>) -> Result<Metadata, String> {
    let facts = facts.map_err(plain)?;
    if state_of(path, &facts) == CloudState::Placeholder {
        return Err(tr!("This file is only in the cloud. Open it to download it.").into());
    }
    Ok(facts)
}

fn plain(error: impl Display) -> String {
    plain_error(&error.to_string())
}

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

    use oryn_core::media::MediaInfo;
    use oryn_core::office::OfficeDoc;

    use super::shed::{DAMAGED, Office, Probe, reader};
    use super::*;

    fn read(path: &Path, way: Way) -> Result<Found, String> {
        reader().read(path, way)
    }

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

    fn lines(path: &Path, way: Way) -> (Vec<Line>, Option<u64>, bool) {
        let found = read(path, way).expect("it can be read");
        let Found::Contents(Contents::Lines { lines, cut, bytes }) = found else {
            panic!("{} is not shown as lines", path.display());
        };
        (lines, cut, bytes)
    }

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

    #[test]
    fn documents_sounds_and_films_go_to_their_readers() {
        let room = Room::new();
        let mut reader = reader();
        reader.office = Box::new(Office(Some(|| OfficeDoc::text("docx", Vec::new()))));
        reader.media = Box::new(Probe(Some(MediaInfo::default())));
        let found = |name: &str| {
            let file = room.file(name, "words");
            let Ok(Found::Contents(contents)) = reader.read(&file, Way::Whole) else {
                panic!("{name} is not shown");
            };
            contents
        };
        assert!(matches!(found("a.pdf"), Contents::Pages(_)));
        assert!(matches!(found("a.docx"), Contents::Paper { .. }));
        assert!(matches!(found("a.mp3"), Contents::Sound(_)));
        assert!(matches!(found("a.mp4"), Contents::Film(_)));
    }

    #[test]
    fn a_broken_document_says_why_and_still_shows_its_bytes() {
        let room = Room::new();
        for name in ["broken.pdf", "a.docx", "a.mp3", "a.mp4"] {
            let file = room.file(name, [0, 1, 2]);
            assert_eq!(read(&file, Way::Whole).err().unwrap(), DAMAGED, "{name}");
            assert!(shown(&file, Way::Bytes).2, "{name}");
        }
    }
}
