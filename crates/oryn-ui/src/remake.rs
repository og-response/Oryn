use std::ffi::{OsStr, OsString};
use std::path::Path;

use organza::{NodeId, Slot, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::kit::{Kit, Segments, Tick, Ticked, at};
use crate::message::Message;
use crate::work::{Selected, Work};

const LONGEST: u32 = 32_768;
const SIDES: [u32; 4] = [1280, 1920, 2560, 3840];
const QUALITIES: [u8; 4] = [60, 75, 85, 95];
const READ: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    Png,
    Jpeg,
    WebP,
}

impl PictureFormat {
    const CHOICES: [Option<PictureFormat>; 4] = [
        None,
        Some(PictureFormat::Png),
        Some(PictureFormat::Jpeg),
        Some(PictureFormat::WebP),
    ];

    fn label(self) -> &'static str {
        match self {
            PictureFormat::Png => "PNG",
            PictureFormat::Jpeg => "JPEG",
            PictureFormat::WebP => "WebP",
        }
    }

    fn ending(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Jpeg => "jpg",
            PictureFormat::WebP => "webp",
        }
    }

    pub fn of(file: &Path) -> PictureFormat {
        match ending(file).as_str() {
            "jpg" | "jpeg" => PictureFormat::Jpeg,
            "webp" => PictureFormat::WebP,
            _ => PictureFormat::Png,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remake {
    pub fit: Option<(u32, u32)>,
    pub format: Option<PictureFormat>,
    pub quality: u8,
    pub strip: bool,
    pub replace: bool,
}

impl Default for Remake {
    fn default() -> Remake {
        Remake {
            fit: Some((1920, 1920)),
            format: None,
            quality: 85,
            strip: true,
            replace: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reshape {
    Side(u32),
    Format(Option<PictureFormat>),
    Quality(u8),
    Strip,
    Replace,
}

fn ending(file: &Path) -> String {
    let ending = file.extension().unwrap_or_default();
    ending.to_string_lossy().to_ascii_lowercase()
}

pub(crate) fn can_remake(name: &str) -> bool {
    READ.contains(&ending(Path::new(name)).as_str())
}

pub(crate) fn new_name(file: &Path, format: Option<PictureFormat>) -> OsString {
    let own = PictureFormat::of(file);
    let format = format.unwrap_or(own);
    let is_written = !matches!(ending(file).as_str(), "gif" | "bmp");
    let name = if format == own && is_written {
        file.file_name().map(OsStr::to_owned)
    } else {
        let stem = file.file_stem().map(OsStr::to_owned);
        stem.map(|mut name| {
            name.push(".");
            name.push(format.ending());
            name
        })
    };
    name.unwrap_or_default()
}

fn read_fit(text: &str) -> Result<Option<(u32, u32)>, ()> {
    let side = |text: &str| {
        let side = text.trim().parse::<u32>().ok();
        side.filter(|side| (1..=LONGEST).contains(side)).ok_or(())
    };
    match text.split_once(['x', 'X', '×', 'х', 'Х']) {
        _ if text.trim().is_empty() => Ok(None),
        Some((width, height)) => Ok(Some((side(width)?, side(height)?))),
        None => side(text).map(|side| Some((side, side))),
    }
}

pub(crate) struct RemakeDialog {
    kit: Kit,
    pub node: NodeId,
    files: Selected,
    how: Remake,
    fit: Slot,
    sides: Segments,
    formats: Segments,
    qualities: Segments,
    strip: Tick,
    replace: Tick,
    bar: Bar,
}

impl RemakeDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected) -> RemakeDialog {
        let (fit, bar) = (Slot::default(), Bar::default());
        let sides = Segments::new(SIDES.len());
        let formats = Segments::new(PictureFormat::CHOICES.len());
        let qualities = Segments::new(QUALITIES.len());
        let (strip, replace) = (Tick::default(), Tick::default());
        let how = Remake::default();
        let start = how.fit.map_or(String::new(), |(side, _)| side.to_string());
        let words = tr!(
            "Resize and convert {count} picture",
            "Resize and convert {count} pictures",
            count = files.names.len(),
        );
        let press = Message::Reshape;
        let largest = tr!("Largest size, such as 1920 or 1920×1080. Empty keeps it");
        let size = div()
            .flex_row()
            .items_center()
            .gap(10.)
            .child(div().w(150.).child(field(kit, largest, &start, &fit)))
            .child(sides.el(
                kit,
                tr!("Common sizes"),
                SIDES.map(|side| press(Reshape::Side(side))),
            ));
        let format = formats.el(
            kit,
            tr!("Format"),
            PictureFormat::CHOICES.map(|format| press(Reshape::Format(format))),
        );
        let quality = qualities.el(
            kit,
            tr!("Quality of a JPEG"),
            QUALITIES.map(|quality| press(Reshape::Quality(quality))),
        );
        let row = |label, control| labelled(kit, label, div().flex_row().child(control));
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(labelled(kit, largest, size))
            .child(row(tr!("Format"), format))
            .child(row(tr!("Quality of a JPEG"), quality))
            .child(strip.el(
                kit,
                tr!("Remove the place and the camera data"),
                press(Reshape::Strip),
            ))
            .child(
                replace.el(
                    kit,
                    tr!(
                        "Replace the originals, which go to the {trash}",
                        trash = crate::system::trash()
                    )
                    .as_str(),
                    press(Reshape::Replace),
                ),
            );
        let node = dialog::open(ui, kit, &words, (520., None), content, &bar);
        ui.focus(at(&fit));
        ui.set_input_selection(at(&fit), 0..start.len());
        let mut dialog = RemakeDialog {
            kit: kit.clone(),
            node,
            files,
            how,
            fit,
            sides,
            formats,
            qualities,
            strip,
            replace,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    pub fn reshape(&mut self, ui: &mut Ui, change: Reshape) {
        match change {
            Reshape::Side(side) => {
                ui.set_input_text(at(&self.fit), &side.to_string());
                ui.focus(at(&self.fit));
            }
            Reshape::Format(format) => self.how.format = format,
            Reshape::Quality(quality) => self.how.quality = quality,
            Reshape::Strip => self.how.strip = !self.how.strip,
            Reshape::Replace => self.how.replace = !self.how.replace,
        }
        self.show(ui);
    }

    fn read(&mut self, ui: &Ui) -> Result<(), &'static str> {
        self.how.fit = read_fit(&typed(ui, &self.fit))
            .map_err(|()| tr!("Type a size such as 1920 or 1920×1080."))?;
        let Remake {
            fit, format, strip, ..
        } = self.how;
        match fit.is_none() && format.is_none() && !strip {
            true => Err(tr!("Nothing would change.")),
            false => Ok(()),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let trouble = self.read(ui).err();
        let (kit, how) = (&self.kit, self.how);
        let side = |side: u32| (side.to_string(), how.fit == Some((side, side)));
        self.sides.show(ui, kit, SIDES.map(side));
        let format = |format: Option<PictureFormat>| {
            let label = format.map_or(tr!("As it is"), PictureFormat::label);
            (label.into(), how.format == format)
        };
        self.formats
            .show(ui, kit, PictureFormat::CHOICES.map(format));
        let quality = |quality: u8| (format!("{quality}%"), how.quality == quality);
        self.qualities.show(ui, kit, QUALITIES.map(quality));
        let ticked = |on| if on { Ticked::Yes } else { Ticked::No };
        self.strip.show(ui, kit, ticked(how.strip));
        self.replace.show(ui, kit, ticked(how.replace));
        let go = tr!("Resize and convert");
        let note = trouble.unwrap_or_default();
        self.bar.show(ui, kit, go, trouble.is_none(), note, true);
    }

    pub fn work(&mut self, ui: &Ui) -> Result<Work, ()> {
        self.read(ui).map_err(drop)?;
        Ok(Work::Remake {
            files: self.files.clone(),
            how: self.how,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_one_side_or_two() {
        for (text, right) in [
            (" ", Ok(None)),
            (" 1920 ", Ok(Some((1920, 1920)))),
            ("1920x1080", Ok(Some((1920, 1080)))),
            ("800 × 600", Ok(Some((800, 600)))),
            ("0", Err(())),
            ("some", Err(())),
            ("1920x", Err(())),
            ("99999", Err(())),
        ] {
            assert_eq!(read_fit(text), right, "{text}");
        }
    }

    #[test]
    fn the_name_stays_unless_the_format_changes() {
        use PictureFormat::{Jpeg, Png, WebP};
        for (file, format, right) in [
            ("a/Photo.JPEG", None, "Photo.JPEG"),
            ("Photo.JPEG", Some(Jpeg), "Photo.JPEG"),
            ("Photo.JPEG", Some(WebP), "Photo.webp"),
            ("a.b.png", Some(Jpeg), "a.b.jpg"),
            ("a.gif", None, "a.png"),
            ("a.bmp", Some(Png), "a.png"),
        ] {
            assert_eq!(new_name(Path::new(file), format), right);
        }
        assert!(can_remake("a.WEBP") && !can_remake("a.txt") && !can_remake("png"));
    }
}
