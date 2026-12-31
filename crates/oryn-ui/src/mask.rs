use organza::{NodeId, Slot, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::kit::{Kit, at};

pub(crate) struct MaskDialog {
    kit: Kit,
    pub node: NodeId,
    pub selects: bool,
    mask: Slot,
    bar: Bar,
}

impl MaskDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, selects: bool, start: &str) -> MaskDialog {
        let (mask, bar) = (Slot::default(), Bar::default());
        let words = match selects {
            true => tr!("Select by a pattern"),
            false => tr!("Deselect by a pattern"),
        };
        let label = tr!("A pattern such as *.png, or a part of the name");
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(words))
            .child(labelled(kit, label, field(kit, label, start, &mask)));
        let node = dialog::open(ui, kit, words, (420., None), content, &bar);
        ui.focus(at(&mask));
        ui.set_input_selection(at(&mask), 0..start.len());
        MaskDialog {
            kit: kit.clone(),
            node,
            selects,
            mask,
            bar,
        }
    }

    pub fn mask(&self, ui: &Ui) -> String {
        typed(ui, &self.mask).trim().into()
    }

    pub fn show(&self, ui: &mut Ui, count: usize) {
        let word = match self.selects {
            true => tr!("Select"),
            false => tr!("Deselect"),
        };
        let note = tr!("{count} item fits", "{count} items fit", count = count);
        self.bar.show(ui, &self.kit, word, count > 0, &note, false);
    }
}

pub(crate) fn extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty() && !extension.is_empty()).then_some(extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_only_begins_or_ends_with_a_dot_has_no_extension() {
        assert_eq!(extension("a.tar.gz"), Some("gz"));
        for name in ["a", ".profile", "a."] {
            assert_eq!(extension(name), None, "{name}");
        }
    }
}
