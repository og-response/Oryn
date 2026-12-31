//! What a file is, told from its name.

use organza::{Color, rgb};
use oryn_words::{later, tr, translated};

use crate::system::MAC;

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
    ("7z", OCHRE, later!("7-Zip archive")),
    ("age", COAL, later!("Encrypted file")),
    ("app", GREY, later!("Application")),
    ("bmp", VIOLET, later!("BMP image")),
    ("bz2", OCHRE, later!("Bzip2 archive")),
    ("css", BLUE, later!("Style sheet")),
    ("csv", GREEN, later!("CSV table")),
    ("doc", BLUE, later!("Word document")),
    ("docx", BLUE, later!("Word document")),
    ("gif", VIOLET, later!("GIF image")),
    ("gz", OCHRE, later!("Gzip archive")),
    ("heic", VIOLET, later!("HEIC photo")),
    ("heif", VIOLET, later!("HEIF photo")),
    ("html", RUST, later!("HTML page")),
    ("jpeg", VIOLET, later!("JPEG photo")),
    ("jpg", VIOLET, later!("JPEG photo")),
    ("js", OCHRE, later!("JavaScript source")),
    ("json", OCHRE, later!("JSON text")),
    ("key", GREY, later!("Keynote presentation")),
    ("lock", GREY, later!("Lock file")),
    ("m4a", PINK, later!("Audio")),
    ("md", BLUE, later!("Markdown text")),
    ("mov", PINK, later!("QuickTime movie")),
    ("mp3", PINK, later!("MP3 audio")),
    ("mp4", PINK, later!("MPEG-4 movie")),
    ("otf", COAL, later!("Font")),
    ("pdf", RED, later!("PDF document")),
    ("png", VIOLET, later!("PNG image")),
    ("ppt", RUST, later!("PowerPoint presentation")),
    ("pptx", RUST, later!("PowerPoint presentation")),
    ("rs", RUST, later!("Rust source")),
    ("svg", VIOLET, later!("SVG image")),
    ("swift", RUST, later!("Swift source")),
    ("tar", OCHRE, later!("Tar archive")),
    ("tbz", OCHRE, later!("Bzip2 archive")),
    ("tbz2", OCHRE, later!("Bzip2 archive")),
    ("tgz", OCHRE, later!("Gzip archive")),
    ("tif", VIOLET, later!("TIFF image")),
    ("tiff", VIOLET, later!("TIFF image")),
    ("toml", GREY, later!("TOML text")),
    ("ttc", COAL, later!("Font")),
    ("ttf", COAL, later!("Font")),
    ("txt", GREY, later!("Plain text")),
    ("txz", OCHRE, later!("XZ archive")),
    ("tzst", OCHRE, later!("Zstandard archive")),
    ("wav", PINK, later!("Audio")),
    ("webp", VIOLET, later!("WebP image")),
    ("xls", GREEN, later!("Excel workbook")),
    ("xlsx", GREEN, later!("Excel workbook")),
    ("xz", OCHRE, later!("XZ archive")),
    ("zip", OCHRE, later!("ZIP archive")),
    ("zst", OCHRE, later!("Zstandard archive")),
];

const PICTURES: &[&str] = &[
    "bmp", "gif", "heic", "heif", "jpeg", "jpg", "png", "tif", "tiff", "webp",
];

const ARCHIVES: [&str; 13] = [
    ".7z",
    ".tar",
    ".tar.bz2",
    ".tar.gz",
    ".tar.xz",
    ".tar.zst",
    ".tar.zstd",
    ".tbz",
    ".tbz2",
    ".tgz",
    ".txz",
    ".tzst",
    ".zip",
];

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
        Some((.., words)) => translated(words).into(),
        None if ending.is_empty() => tr!("File").into(),
        None => tr!("{kind} file", kind = badge),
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

/// Whether a folder of this name is an application, which opens as a file does.
pub(crate) fn is_app(name: &str) -> bool {
    MAC && name.len() > 4 && name.to_lowercase().ends_with(".app")
}

/// Whether the host can make a picture of a file with this name.
pub(crate) fn is_picture(name: &str) -> bool {
    ending(name).is_some_and(|ending| PICTURES.iter().any(|p| p.eq_ignore_ascii_case(ending)))
}

pub fn archive_stem(name: &str) -> Option<&str> {
    let stem = |ending: &&str| {
        let (stem, end) = name.split_at_checked(name.len().checked_sub(ending.len())?)?;
        (!stem.is_empty() && end.eq_ignore_ascii_case(ending)).then_some(stem)
    };
    ARCHIVES.iter().find_map(stem)
}

/// What follows the last dot. A name that starts with its only dot has none.
fn ending(name: &str) -> Option<&str> {
    let (stem, ending) = name.rsplit_once('.')?;
    let plain = !ending.is_empty() && ending.chars().all(char::is_alphanumeric);
    (!stem.is_empty() && plain).then_some(ending)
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
    fn an_archive_is_told_by_its_whole_ending() {
        assert_eq!(archive_stem("photos.TAR.gz"), Some("photos"));
        assert_eq!(archive_stem("v1.2.zip"), Some("v1.2"));
        for other in [".zip", "zip", "a.gz", "a.zip.txt", "ы", ""] {
            assert_eq!(archive_stem(other), None, "{other:?}");
        }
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
}
