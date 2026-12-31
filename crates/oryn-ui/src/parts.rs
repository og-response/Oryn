use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use organza::{NodeId, Slot, Ui, div, text};
use oryn_words::{number, tr};

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::format;
use crate::kit::{Kit, SMALL, Segments, at};
use crate::message::Message;
use crate::work::Work;

const MOST: u64 = 9_999;
const FAT32: u64 = u32::MAX as u64;
const SIZES: [u64; 4] = [10_000_000, 100_000_000, 700_000_000, FAT32];

pub fn first_part(name: &str) -> Option<&str> {
    let (stem, digits) = name.rsplit_once('.')?;
    let first = digits.len() >= 3
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits.trim_start_matches('0') == "1";
    (first && !matches!(stem, "" | "." | "..")).then_some(stem)
}

pub(crate) fn is_first_part(name: &str) -> bool {
    first_part(name).is_some()
}

fn label(size: u64) -> String {
    match size {
        FAT32 => "FAT32".into(),
        size => format::size(size),
    }
}

fn unit(word: &str) -> Option<f64> {
    Some(match word.trim().to_lowercase().as_str() {
        "" | "b" | "б" => 1.,
        "kb" | "кб" => 1e3,
        "mb" | "мб" => 1e6,
        "gb" | "гб" => 1e9,
        "tb" | "тб" => 1e12,
        "kib" => 1024.,
        "mib" => 1_048_576.,
        "gib" => 1_073_741_824.,
        _ => return None,
    })
}

fn read_size(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("fat32") {
        return Some(FAT32);
    }
    let is_unit = |c: char| !c.is_ascii_digit() && !c.is_whitespace() && !matches!(c, '.' | ',');
    let (amount, word) = text.split_at(text.find(is_unit).unwrap_or(text.len()));
    let amount: String = amount.split_whitespace().collect();
    let amount: f64 = amount.replace(',', ".").parse().ok()?;
    Some((amount * unit(word)?).round() as u64)
}

fn parts(whole: u64, size: Option<u64>) -> Result<u64, String> {
    let Some(size) = size else {
        return Err(tr!("Type a size such as 700 MB.").into());
    };
    if size == 0 {
        return Err(tr!("A part needs at least 1 byte.").into());
    }
    match whole.div_ceil(size) {
        0 | 1 => Err(tr!("The whole file fits into one part.").into()),
        count if count > MOST => Err(tr!(
            "At most {most} parts can be made. Choose a larger size.",
            most = number(MOST as usize),
        )),
        count => Ok(count),
    }
}

pub(crate) struct SplitDialog {
    kit: Kit,
    pub node: NodeId,
    file: PathBuf,
    whole: u64,
    size: Slot,
    sizes: Segments,
    bar: Bar,
}

impl SplitDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, file: PathBuf, whole: u64) -> SplitDialog {
        let (size, bar) = (Slot::default(), Bar::default());
        let sizes = Segments::new(SIZES.len());
        let fits = |size: &&u64| **size < whole;
        let start = label(*SIZES.iter().rev().find(fits).unwrap_or(&SIZES[0]));
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let words = tr!("Split {name}", name = name);
        let choices = sizes.el(kit, tr!("Common sizes"), SIZES.map(Message::PartSize));
        let sum = tr!(
            "The parts go beside the file, with a checksum. The file itself stays. FAT32 is 4 GB less one byte, the largest file that such a disk takes."
        );
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(labelled(
                kit,
                tr!("Size of a part"),
                field(kit, tr!("Size of a part"), &start, &size),
            ))
            .child(div().flex_row().child(choices))
            .child(text(sum).text_size(SMALL).text_color(kit.colors.dim));
        let node = dialog::open(ui, kit, &words, (460., None), content, &bar);
        ui.focus(at(&size));
        ui.set_input_selection(at(&size), 0..start.len());
        let dialog = SplitDialog {
            kit: kit.clone(),
            node,
            file,
            whole,
            size,
            sizes,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    pub fn set_size(&self, ui: &mut Ui, size: u64) {
        ui.set_input_text(at(&self.size), &label(size));
        ui.focus(at(&self.size));
        self.show(ui);
    }

    pub fn show(&self, ui: &mut Ui) {
        let typed = read_size(&typed(ui, &self.size));
        let choices = SIZES.map(|size| (label(size), typed == Some(size)));
        self.sizes.show(ui, &self.kit, choices);
        let parts = parts(self.whole, typed);
        let works = parts.is_ok();
        let note = parts.map_or_else(
            |trouble| trouble,
            |count| tr!("{count} part", "{count} parts", count = count as usize),
        );
        self.bar
            .show(ui, &self.kit, tr!("Split"), works, &note, !works);
    }

    pub fn work(&self, ui: &Ui) -> Result<Work, ()> {
        let size = read_size(&typed(ui, &self.size));
        parts(self.whole, size).map_err(drop)?;
        Ok(Work::Split {
            file: self.file.clone(),
            size: size.ok_or(())?,
        })
    }
}

pub(crate) fn joined(first: &Path) -> Option<PathBuf> {
    let name = first.file_name().and_then(OsStr::to_str)?;
    Some(first.with_file_name(first_part(name)?))
}

pub(crate) fn needed(first: &Path) -> Vec<PathBuf> {
    let Some(whole) = joined(first) else {
        return Vec::new();
    };
    let width = first.extension().map_or(0, OsStr::len);
    let beside = |ending: String| {
        let mut path = whole.clone().into_os_string();
        path.push(ending);
        PathBuf::from(path)
    };
    let most = 10_u64.saturating_pow(width as u32).min(MOST + 1);
    let parts = (1..most).map(|number| beside(format!(".{number:0width$}")));
    parts.chain([beside(".sha256".into())]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_read_as_people_write_it() {
        for (text, right) in [
            ("700 MB", Some(700_000_000)),
            ("1.5gb", Some(1_500_000_000)),
            (" 1,5 GB ", Some(1_500_000_000)),
            ("4 096", Some(4096)),
            ("10 МБ", Some(10_000_000)),
            ("2 KiB", Some(2048)),
            ("1 MiB", Some(1 << 20)),
            ("1 GiB", Some(1 << 30)),
            ("3 b", Some(3)),
            ("1 TB", Some(1_000_000_000_000)),
            ("fat32", Some(FAT32)),
            ("0", Some(0)),
            ("99999999999999999999 TB", Some(u64::MAX)),
            ("", None),
            ("ten MB", None),
            ("5 parsecs", None),
            ("1.2.3", None),
            ("-1 MB", None),
        ] {
            assert_eq!(read_size(text), right, "{text:?}");
        }
    }

    #[test]
    fn only_the_first_part_is_joined() {
        assert_eq!(first_part("film.mkv.001"), Some("film.mkv"));
        assert_eq!(first_part("film.0001"), Some("film"));
        assert_eq!(first_part("....001"), Some("..."));
        for other in ["film.002", "film.01", "film", ".001", "..001", "film.0a1"] {
            assert_eq!(first_part(other), None, "{other}");
        }
        assert_eq!(joined(Path::new("/a/b.001")), Some("/a/b".into()));
    }

    #[test]
    fn joining_needs_every_part_and_the_checksum() {
        let all = needed(Path::new("/a/b.001"));
        assert_eq!(all.len(), 1000);
        for path in ["/a/b.001", "/a/b.002", "/a/b.999", "/a/b.sha256"] {
            assert!(all.contains(&path.into()), "{path}");
        }
        assert_eq!(needed(Path::new("/a/b.00001")).len(), 10_000);
        assert!(needed(Path::new("/a/b")).is_empty());
    }

    #[test]
    fn the_parts_are_two_at_least_and_not_too_many() {
        assert_eq!(parts(10, Some(4)), Ok(3));
        assert_eq!(parts(9_999, Some(1)), Ok(9_999));
        for (whole, size) in [(10, None), (10, Some(0)), (10, Some(10)), (10_000, Some(1))] {
            assert!(parts(whole, size).is_err());
        }
    }
}
