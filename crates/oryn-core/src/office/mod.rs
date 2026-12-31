mod compound;
mod odf;
mod ods;
mod ooxml;
mod ppt;
mod rtf;
mod sheets;
mod word;
pub mod xml;

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use oryn_words::tr;

use crate::services::ServiceResult;

pub use odf::OdfReader;
pub use ods::OdsReader;
pub use ooxml::OoxmlReader;
pub use ppt::PowerPointReader;
pub use rtf::RtfReader;
pub use sheets::SpreadsheetReader;
pub use word::WordReader;

pub(crate) const MAX_PARAGRAPHS: usize = 20_000;
const BEFORE: &str = "--- Slide ";
const AFTER: &str = " ---";

#[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficeSheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
}

#[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficeDoc {
    pub kind: String,
    pub paragraphs: Vec<String>,
    pub sheets: Vec<OfficeSheet>,
    pub truncated: bool,
}

impl OfficeDoc {
    pub fn text(kind: &str, paragraphs: Vec<String>) -> Self {
        let truncated = paragraphs.len() >= MAX_PARAGRAPHS;
        Self {
            kind: kind.into(),
            paragraphs,
            sheets: Vec::new(),
            truncated,
        }
    }
}

pub trait OfficeReader: Send + Sync {
    fn extensions(&self) -> &'static [&'static str];

    fn read(&self, path: &Path) -> ServiceResult<OfficeDoc>;

    fn accepts(&self, ext: &str) -> bool {
        self.extensions().contains(&ext)
    }
}

pub struct OfficeReaders {
    readers: Vec<Box<dyn OfficeReader>>,
}

impl OfficeReaders {
    pub fn new(readers: Vec<Box<dyn OfficeReader>>) -> Self {
        Self { readers }
    }

    pub fn standard() -> &'static OfficeReaders {
        static STANDARD: LazyLock<OfficeReaders> = LazyLock::new(OfficeReaders::default);
        &STANDARD
    }

    pub fn reader_for(&self, ext: &str) -> Option<&dyn OfficeReader> {
        self.readers
            .iter()
            .find(|r| r.accepts(ext))
            .map(|r| r.as_ref())
    }
}

impl Default for OfficeReaders {
    fn default() -> Self {
        Self::new(vec![
            Box::new(OoxmlReader),
            Box::new(OdfReader),
            Box::new(OdsReader),
            Box::new(SpreadsheetReader),
            Box::new(WordReader),
            Box::new(PowerPointReader),
            Box::new(RtfReader),
        ])
    }
}

impl OfficeReader for OfficeReaders {
    fn extensions(&self) -> &'static [&'static str] {
        &[]
    }

    fn accepts(&self, ext: &str) -> bool {
        self.reader_for(ext).is_some()
    }

    fn read(&self, path: &Path) -> ServiceResult<OfficeDoc> {
        let ext = extension_of(path);
        let Some(reader) = self.reader_for(&ext) else {
            return Err(damaged());
        };
        if is_locked(path) {
            return Err(locked());
        }
        reader.read(path)
    }
}

pub(crate) fn damaged() -> anyhow::Error {
    anyhow::anyhow!(tr!(
        "This document is damaged, or is not what its name says"
    ))
}

pub(crate) fn locked() -> anyhow::Error {
    anyhow::anyhow!(tr!("This document is locked with a password"))
}

fn is_locked(path: &Path) -> bool {
    let head = compound::sniff(path);
    if head.starts_with(&compound::MARK) {
        let file = compound::Compound::open(path);
        return file.is_ok_and(|file| file.has("EncryptedPackage") || file.has("EncryptedSummary"));
    }
    head.starts_with(b"PK") && has_locked_parts(path).unwrap_or(false)
}

fn has_locked_parts(path: &Path) -> Option<bool> {
    const MANIFEST: u64 = 1 << 20;
    let mut zip = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let part = zip.by_name("META-INF/manifest.xml").ok()?;
    let mut manifest = Vec::new();
    part.take(MANIFEST).read_to_end(&mut manifest).ok()?;
    Some(String::from_utf8_lossy(&manifest).contains("encryption-data"))
}

pub fn is_office(ext: &str) -> bool {
    OfficeReaders::standard().accepts(ext)
}

pub fn read_office(path: impl AsRef<Path>) -> ServiceResult<OfficeDoc> {
    OfficeReaders::standard().read(path.as_ref())
}

pub fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub(crate) fn slide_number(name: &str) -> u32 {
    name.chars()
        .rev()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

pub(crate) fn slide_heading(number: usize) -> String {
    format!("{BEFORE}{number}{AFTER}")
}

pub fn slide_of(paragraph: &str) -> Option<usize> {
    let number = paragraph.strip_prefix(BEFORE)?.strip_suffix(AFTER)?;
    number.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(&'static str);

    impl OfficeReader for Fixed {
        fn extensions(&self) -> &'static [&'static str] {
            &["abc"]
        }

        fn read(&self, _: &Path) -> ServiceResult<OfficeDoc> {
            Ok(OfficeDoc::text(self.0, vec!["hi".into()]))
        }
    }

    #[test]
    fn readers_route_by_extension_and_refuse_the_rest() {
        let readers = OfficeReaders::new(vec![Box::new(Fixed("fixed"))]);
        assert!(readers.accepts("abc"));
        assert!(!readers.accepts("docx"));
        assert!(readers.extensions().is_empty());
        let doc = readers.read(Path::new("/x/file.ABC")).unwrap();
        assert_eq!(doc.kind, "fixed");
        assert!(!doc.truncated);
        let err = readers.read(Path::new("/x/file.zzz")).unwrap_err();
        assert_eq!(err.to_string(), damaged().to_string());
    }

    #[test]
    fn the_standard_set_covers_every_common_office_format() {
        for ext in [
            "docx", "docm", "dotx", "doc", "dot", "rtf", "odt", "ott", "xlsx", "xlsm", "xls",
            "xlsb", "ods", "pptx", "pptm", "ppsx", "ppt", "pps", "odp",
        ] {
            assert!(is_office(ext), "{ext}");
        }
        assert!(!is_office("pdf"));
        assert!(!is_office("txt"));
    }

    #[test]
    fn long_documents_are_marked_as_cut() {
        let doc = OfficeDoc::text("doc", vec![String::new(); MAX_PARAGRAPHS]);
        assert!(doc.truncated);
    }

    #[test]
    fn slide_number_orders_numerically_not_lexically() {
        let mut names = vec!["ppt/slides/slide10.xml", "ppt/slides/slide2.xml"];
        names.sort_by_key(|n| slide_number(n));
        assert_eq!(
            names,
            vec!["ppt/slides/slide2.xml", "ppt/slides/slide10.xml"]
        );
        assert_eq!(slide_number("none"), 0);
        assert_eq!(slide_heading(3), "--- Slide 3 ---");
        assert_eq!(slide_of("--- Slide 3 ---"), Some(3));
        for text in ["", "Slide 3", "--- Slide x ---"] {
            assert_eq!(slide_of(text), None, "{text}");
        }
    }

    #[test]
    fn a_locked_document_says_so() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        for (name, stream) in [
            ("a.docx", "EncryptedPackage"),
            ("a.xlsx", "EncryptedPackage"),
            ("a.ppt", "EncryptedSummary"),
        ] {
            let path = dir.path().join(name);
            compound::tests::compound_file(&path, &[(stream, b"x")]);
            assert_eq!(
                read_office(&path).unwrap_err().to_string(),
                locked().to_string()
            );
        }
        for (manifest, right) in [("<manifest:encryption-data/>", locked()), ("", damaged())] {
            let path = dir.path().join("a.odt");
            let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
            zip.start_file::<_, ()>("META-INF/manifest.xml", Default::default())
                .unwrap();
            zip.write_all(manifest.as_bytes()).unwrap();
            zip.finish().unwrap();
            let why = read_office(&path).unwrap_err();
            assert_eq!(why.to_string(), right.to_string());
        }
    }
}
