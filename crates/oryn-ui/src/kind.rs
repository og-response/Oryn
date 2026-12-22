//! What a file is, told from its name.

use organza::{Color, rgb};

/// The look and the words for a file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    Folder,
    Document {
        /// The letters on its symbol.
        badge: String,
        /// The colour behind them.
        tone: Color,
        words: String,
    },
}

const RED: Color = rgb(0xC93636);
const BLUE: Color = rgb(0x2C6FB8);
const OCHRE: Color = rgb(0x8A6A12);
const PINK: Color = rgb(0xA33A78);
const GREY: Color = rgb(0x5B6072);
const VIOLET: Color = rgb(0x7A4FC4);
const GREEN: Color = rgb(0x1C7A3C);
const RUST: Color = rgb(0xA34E1B);
const COAL: Color = rgb(0x40444F);

/// The endings that have words or a colour of their own.
const KNOWN: &[(&str, Color, &str)] = &[
    ("7z", OCHRE, "7-Zip archive"),
    ("app", GREY, "Application"),
    ("css", BLUE, "Style sheet"),
    ("csv", GREEN, "CSV table"),
    ("doc", BLUE, "Word document"),
    ("docx", BLUE, "Word document"),
    ("gif", VIOLET, "GIF image"),
    ("gz", OCHRE, "Gzip archive"),
    ("heic", VIOLET, "HEIC photo"),
    ("html", RUST, "HTML page"),
    ("jpeg", VIOLET, "JPEG photo"),
    ("jpg", VIOLET, "JPEG photo"),
    ("js", OCHRE, "JavaScript source"),
    ("json", OCHRE, "JSON text"),
    ("key", GREY, "Keynote presentation"),
    ("lock", GREY, "Lock file"),
    ("m4a", PINK, "Audio"),
    ("md", BLUE, "Markdown text"),
    ("mov", PINK, "QuickTime movie"),
    ("mp3", PINK, "MP3 audio"),
    ("mp4", PINK, "MPEG-4 movie"),
    ("otf", COAL, "Font"),
    ("pdf", RED, "PDF document"),
    ("png", VIOLET, "PNG image"),
    ("ppt", RUST, "PowerPoint presentation"),
    ("pptx", RUST, "PowerPoint presentation"),
    ("rs", RUST, "Rust source"),
    ("svg", VIOLET, "SVG image"),
    ("swift", RUST, "Swift source"),
    ("tar", OCHRE, "Tar archive"),
    ("tiff", VIOLET, "TIFF image"),
    ("toml", GREY, "TOML text"),
    ("ttc", COAL, "Font"),
    ("ttf", COAL, "Font"),
    ("txt", GREY, "Plain text"),
    ("wav", PINK, "Audio"),
    ("webp", VIOLET, "WebP image"),
    ("xls", GREEN, "Excel workbook"),
    ("xlsx", GREEN, "Excel workbook"),
    ("zip", OCHRE, "ZIP archive"),
];

const PICTURES: &[&str] = &["gif", "heic", "jpeg", "jpg", "png", "tiff", "webp"];

/// The most letters a symbol has room for.
const BADGE: usize = 4;

pub(crate) fn kind(name: &str, folder: bool) -> Kind {
    if folder {
        return Kind::Folder;
    }
    let ending = ending(name).unwrap_or_default().to_lowercase();
    let known = KNOWN
        .binary_search_by(|(e, ..)| (*e).cmp(&ending))
        .ok()
        .map(|i| KNOWN[i]);
    let badge = ending.to_uppercase();
    let words = match known {
        Some((.., words)) => words.into(),
        None if ending.is_empty() => "File".into(),
        None => format!("{badge} file"),
    };
    Kind::Document {
        badge: if badge.chars().count() <= BADGE {
            badge
        } else {
            String::new()
        },
        tone: known.map_or(GREY, |(_, tone, _)| tone),
        words,
    }
}

/// Whether the host can make a picture of a file with this name.
pub(crate) fn is_picture(name: &str) -> bool {
    ending(name).is_some_and(|ending| PICTURES.iter().any(|p| p.eq_ignore_ascii_case(ending)))
}

/// What follows the last dot. A name that starts with its only dot has none.
fn ending(name: &str) -> Option<&str> {
    let (stem, ending) = name.rsplit_once('.')?;
    let plain = !ending.is_empty() && ending.chars().all(char::is_alphanumeric);
    (!stem.is_empty() && plain).then_some(ending)
}

/// Where a name is cut in two so that its ending stays in sight when the name
/// is too long: two characters before the last dot. A folder is not cut.
pub(crate) fn cut(name: &str, folder: bool) -> usize {
    let Some(ending) = ending(name).filter(|_| !folder) else {
        return name.len();
    };
    let dot = name.len() - ending.len() - 1;
    name[..dot]
        .char_indices()
        .rev()
        .nth(1)
        .map_or(0, |(i, _)| i)
        .max(first_char(name))
}

fn first_char(name: &str) -> usize {
    name.chars().next().map_or(0, char::len_utf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(name: &str) -> (String, String) {
        match kind(name, false) {
            Kind::Folder => unreachable!("a file is not a folder"),
            Kind::Document { badge, words, .. } => (badge, words),
        }
    }

    #[test]
    fn the_table_is_in_order_so_that_it_can_be_searched() {
        assert!(KNOWN.is_sorted_by(|a, b| a.0 < b.0));
    }

    #[test]
    fn the_ending_gives_the_words_and_the_badge() {
        assert_eq!(words("Report.PDF"), ("PDF".into(), "PDF document".into()));
        assert_eq!(words("data.xyz"), ("XYZ".into(), "XYZ file".into()));
        assert_eq!(
            words("a.photoslibrary"),
            (String::new(), "PHOTOSLIBRARY file".into())
        );
        assert_eq!(words("Makefile"), (String::new(), "File".into()));
        assert_eq!(words(".gitignore"), (String::new(), "File".into()));
        assert_eq!(kind("photos.jpg", true), Kind::Folder);
        assert!(is_picture("DSC_0412.JPG") && !is_picture("jpg") && !is_picture("a.jpg.txt"));
    }

    #[test]
    fn a_name_is_cut_two_characters_before_its_ending() {
        let parts = |name: &str| {
            let at = cut(name, false);
            (name[..at].to_string(), name[at..].to_string())
        };
        assert_eq!(
            parts("brand-guidelines.pdf"),
            ("brand-guidelin".into(), "es.pdf".into())
        );
        assert_eq!(parts("отчёт.pdf"), ("отч".into(), "ёт.pdf".into()));
        assert_eq!(parts("a.b"), ("a".into(), ".b".into()));
        assert_eq!(parts("Makefile"), ("Makefile".into(), String::new()));
        assert_eq!(
            parts("v1. final draft"),
            ("v1. final draft".into(), String::new())
        );
        assert_eq!(cut("folder.app", true), 10);
    }
}
