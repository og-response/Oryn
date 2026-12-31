use organza::{El, NodeId, Slot, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::kit::{Kit, Segments, at, line};
use crate::message::Message;
use crate::names::{Taken, split};
use crate::work::{Selected, Work};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Zip,
    TarGz,
    TarXz,
    TarZst,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Zip, Format::TarGz, Format::TarXz, Format::TarZst];

    pub fn ending(self) -> &'static str {
        match self {
            Format::Zip => ".zip",
            Format::TarGz => ".tar.gz",
            Format::TarXz => ".tar.xz",
            Format::TarZst => ".tar.zst",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Format::Zip => "ZIP",
            Format::TarGz => "TAR.GZ",
            Format::TarXz => "TAR.XZ",
            Format::TarZst => "TAR.ZST",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Fast,
    #[default]
    Normal,
    Smallest,
}

impl Level {
    const ALL: [Level; 3] = [Level::Fast, Level::Normal, Level::Smallest];

    fn label(self) -> &'static str {
        match self {
            Level::Fast => tr!("Fast", context = "compression"),
            Level::Normal => tr!("Normal", context = "compression"),
            Level::Smallest => tr!("Smallest", context = "compression"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Packing {
    pub format: Format,
    pub level: Level,
}

pub(crate) fn stem(single: Option<(&str, bool)>) -> String {
    let stem = single.map_or("", |(name, folder)| split(name, folder).0);
    match stem.trim_start_matches('.') {
        "" => tr!("Archive").into(),
        stem => stem.into(),
    }
}

pub(crate) fn whole(stem: &str, format: Format) -> String {
    format!("{stem}{}", format.ending())
}

pub(crate) fn free_stem(stem: &str, taken: &Taken, format: Format) -> String {
    let free = |name: &String| taken.trouble(&whole(name, format)).is_none();
    let numbered = (2..1000).map(|n| format!("{stem} {n}"));
    let first = std::iter::once(stem.into()).chain(numbered).find(free);
    first.unwrap_or_else(|| stem.into())
}

pub(crate) fn free_name(stem: &str, taken: &Taken, format: Format) -> Result<String, &'static str> {
    if stem.trim().is_empty() {
        return Err(tr!("It needs a name."));
    }
    let name = whole(stem, format);
    match taken.trouble(&name) {
        Some(trouble) => Err(trouble),
        None => Ok(name),
    }
}

pub(crate) fn name_row(kit: &Kit, start: &str, name: &Slot, ending: El) -> El {
    let input = field(kit, tr!("Name"), start, name);
    let row = div()
        .flex_row()
        .items_center()
        .gap(8.)
        .child(div().flex_1().min_w_0().child(input))
        .child(ending.flex_shrink_0().text_color(kit.colors.muted));
    labelled(kit, tr!("Name"), row)
}

pub(crate) struct PackDialog {
    kit: Kit,
    pub node: NodeId,
    files: Selected,
    taken: Taken,
    packing: Packing,
    name: Slot,
    ending: Slot,
    formats: Segments,
    levels: Segments,
    bar: Bar,
}

impl PackDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected, stem: &str, taken: Taken) -> PackDialog {
        let (name, ending, bar) = (Slot::default(), Slot::default(), Bar::default());
        let formats = Segments::new(Format::ALL.len());
        let levels = Segments::new(Level::ALL.len());
        let packing = Packing::default();
        let start = free_stem(stem, &taken, packing.format);
        let words = tr!(
            "Compress {count} item",
            "Compress {count} items",
            count = files.names.len(),
        );
        let format = formats.el(kit, tr!("Format"), Format::ALL.map(Message::PackFormat));
        let level = levels.el(kit, tr!("Compression"), Level::ALL.map(Message::PackLevel));
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(name_row(kit, &start, &name, line("").slot(&ending).w(56.)))
            .child(labelled(kit, tr!("Format"), div().flex_row().child(format)))
            .child(labelled(
                kit,
                tr!("Compression"),
                div().flex_row().child(level),
            ));
        let node = dialog::open(ui, kit, &words, (460., None), content, &bar);
        ui.focus(at(&name));
        ui.set_input_selection(at(&name), 0..start.len());
        let dialog = PackDialog {
            kit: kit.clone(),
            node,
            files,
            taken,
            packing,
            name,
            ending,
            formats,
            levels,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    pub fn set_format(&mut self, ui: &mut Ui, format: Format) {
        self.packing.format = format;
        self.show(ui);
    }

    pub fn set_level(&mut self, ui: &mut Ui, level: Level) {
        self.packing.level = level;
        self.show(ui);
    }

    fn whole_name(&self, ui: &Ui) -> Result<String, &'static str> {
        free_name(&typed(ui, &self.name), &self.taken, self.packing.format)
    }

    pub fn show(&self, ui: &mut Ui) {
        let Packing { format, level } = self.packing;
        ui.set_text(at(&self.ending), format.ending());
        let formats = Format::ALL.map(|one| (one.label().into(), one == format));
        self.formats.show(ui, &self.kit, formats);
        let levels = Level::ALL.map(|one| (one.label().into(), one == level));
        self.levels.show(ui, &self.kit, levels);
        let trouble = self.whole_name(ui).err();
        let (note, works) = (trouble.unwrap_or_default(), trouble.is_none());
        self.bar
            .show(ui, &self.kit, tr!("Compress"), works, note, true);
    }

    pub fn work(&self, ui: &Ui) -> Result<Work, ()> {
        let name = self.whole_name(ui).map_err(drop)?;
        Ok(Work::Compress {
            files: self.files.clone(),
            name,
            packing: self.packing,
            password: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_is_named_after_a_single_file_and_is_not_hidden() {
        for (single, right) in [
            (Some(("a.b.txt", false)), "a.b"),
            (Some(("v1.2", true)), "v1.2"),
            (Some((".profile", false)), "profile"),
            (Some(("...", true)), "Archive"),
            (None, "Archive"),
        ] {
            assert_eq!(stem(single), right);
        }
    }
}
