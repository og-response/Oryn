use organza::{Color, rgb};
use oryn_words::{later, tr, translated};

use crate::icons::Glyph;
use crate::system::MAC;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    Folder,
    Document {
        badge: String,
        sort: Sort,
        words: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sort {
    Other,
    Text,
    Paper,
    Table,
    Slides,
    Picture,
    Sound,
    Film,
    Archive,
    Code,
    Page,
    Letters,
    Locked,
    Program,
}

impl Sort {
    pub fn glyph(self) -> Glyph {
        match self {
            Sort::Other | Sort::Text | Sort::Paper => Glyph::Lines,
            Sort::Table => Glyph::Table,
            Sort::Slides => Glyph::Slides,
            Sort::Picture => Glyph::Pictures,
            Sort::Sound => Glyph::Music,
            Sort::Film => Glyph::Play,
            Sort::Archive => Glyph::Archive,
            Sort::Code | Sort::Page => Glyph::Code,
            Sort::Letters => Glyph::Typeface,
            Sort::Locked => Glyph::Lock,
            Sort::Program => Glyph::Grid,
        }
    }

    pub fn tones(self) -> (Color, Color) {
        let (from, to) = match self {
            Sort::Paper => (0xFF7565, 0xD32B36),
            Sort::Text => (0x5CA8FF, 0x2162DA),
            Sort::Table => (0x3FCB7B, 0x128043),
            Sort::Slides | Sort::Page => (0xFF9560, 0xC64213),
            Sort::Picture => (0xB08CFF, 0x6D3BE0),
            Sort::Sound | Sort::Film => (0xFF7DB4, 0xC42C84),
            Sort::Archive => (0xF8BC45, 0xA86200),
            Sort::Code => (0x4CC9D6, 0x0B7285),
            Sort::Other | Sort::Letters | Sort::Locked | Sort::Program => (0x9AA1B5, 0x565B6D),
        };
        (rgb(from), rgb(to))
    }
}

const KNOWN: &[(&str, Sort, &str)] = &[
    ("7z", Sort::Archive, later!("7-Zip archive")),
    ("age", Sort::Locked, later!("Encrypted file")),
    ("app", Sort::Program, later!("Application")),
    ("bmp", Sort::Picture, later!("BMP image")),
    ("bz2", Sort::Archive, later!("Bzip2 archive")),
    ("css", Sort::Code, later!("Style sheet")),
    ("csv", Sort::Table, later!("CSV table")),
    ("doc", Sort::Text, later!("Word document")),
    ("docx", Sort::Text, later!("Word document")),
    ("gif", Sort::Picture, later!("GIF image")),
    ("gz", Sort::Archive, later!("Gzip archive")),
    ("heic", Sort::Picture, later!("HEIC photo")),
    ("heif", Sort::Picture, later!("HEIF photo")),
    ("html", Sort::Page, later!("HTML page")),
    ("jpeg", Sort::Picture, later!("JPEG photo")),
    ("jpg", Sort::Picture, later!("JPEG photo")),
    ("js", Sort::Code, later!("JavaScript source")),
    ("json", Sort::Code, later!("JSON text")),
    ("key", Sort::Slides, later!("Keynote presentation")),
    ("lock", Sort::Other, later!("Lock file")),
    ("m4a", Sort::Sound, later!("Audio")),
    ("md", Sort::Text, later!("Markdown text")),
    ("mov", Sort::Film, later!("QuickTime movie")),
    ("mp3", Sort::Sound, later!("MP3 audio")),
    ("mp4", Sort::Film, later!("MPEG-4 movie")),
    ("otf", Sort::Letters, later!("Font")),
    ("pdf", Sort::Paper, later!("PDF document")),
    ("png", Sort::Picture, later!("PNG image")),
    ("ppt", Sort::Slides, later!("PowerPoint presentation")),
    ("pptx", Sort::Slides, later!("PowerPoint presentation")),
    ("rs", Sort::Code, later!("Rust source")),
    ("svg", Sort::Picture, later!("SVG image")),
    ("swift", Sort::Code, later!("Swift source")),
    ("tar", Sort::Archive, later!("Tar archive")),
    ("tbz", Sort::Archive, later!("Bzip2 archive")),
    ("tbz2", Sort::Archive, later!("Bzip2 archive")),
    ("tgz", Sort::Archive, later!("Gzip archive")),
    ("tif", Sort::Picture, later!("TIFF image")),
    ("tiff", Sort::Picture, later!("TIFF image")),
    ("toml", Sort::Code, later!("TOML text")),
    ("ttc", Sort::Letters, later!("Font")),
    ("ttf", Sort::Letters, later!("Font")),
    ("txt", Sort::Text, later!("Plain text")),
    ("txz", Sort::Archive, later!("XZ archive")),
    ("tzst", Sort::Archive, later!("Zstandard archive")),
    ("wav", Sort::Sound, later!("Audio")),
    ("webp", Sort::Picture, later!("WebP image")),
    ("xls", Sort::Table, later!("Excel workbook")),
    ("xlsx", Sort::Table, later!("Excel workbook")),
    ("xz", Sort::Archive, later!("XZ archive")),
    ("zip", Sort::Archive, later!("ZIP archive")),
    ("zst", Sort::Archive, later!("Zstandard archive")),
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
        sort: known.map_or(Sort::Other, |(_, sort, _)| sort),
        words,
    }
}

pub(crate) fn is_app(name: &str) -> bool {
    MAC && name.len() > 4 && name.to_lowercase().ends_with(".app")
}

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

    #[test]
    fn the_letters_on_a_symbol_can_be_read() {
        let light = |color: Color| {
            let part = |c: f32| match c <= 0.04045 {
                true => c / 12.92,
                false => ((c + 0.055) / 1.055).powf(2.4),
            };
            0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
        };
        for (ending, sort, _) in KNOWN {
            let read = 1.05 / (light(sort.tones().1) + 0.05);
            assert!(read >= 4.5, "{ending} {read}");
        }
    }
}
