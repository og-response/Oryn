//! The dialog that asks before files are deleted for good.

use organza::{NodeId, Ui, div, text};

use crate::dialog::{self, Bar, title};
use crate::folder::Open;
use crate::format;
use crate::kit::Kit;
use crate::work::{Selected, Work};

pub(crate) struct DeleteDialog {
    pub node: NodeId,
    files: Selected,
}

impl DeleteDialog {
    /// Asks about `files`, which are the ones that are selected in `open`.
    pub fn ask(ui: &mut Ui, kit: &Kit, open: &Open, files: Selected) -> DeleteDialog {
        let what = match &files.names[..] {
            [name] => name.clone(),
            names => format::items(names.len()),
        };
        // What a link leads to stays.
        let mut chosen = open.selection.iter();
        let folders = chosen.any(|entry| {
            let entry = open.entries.get(entry as usize);
            entry.folder && !entry.link
        });
        let note = match (folders, files.names.len()) {
            (false, _) => "This cannot be undone.",
            (true, 1) => "Everything in it is deleted too. This cannot be undone.",
            (true, _) => "Everything in the folders is deleted too. This cannot be undone.",
        };
        let content = div()
            .flex_col()
            .gap(8.)
            .p(22.)
            .child(title("Delete permanently?"))
            .child(text(what.clone()).truncate_middle())
            .child(text(note).text_color(kit.colors.muted));
        let bar = Bar::default();
        let label = format!("Delete {what} permanently?");
        let node = dialog::open(ui, kit, &label, (440., None), content, &bar);
        bar.show(ui, kit, "Delete", true, "", false);
        bar.warn(ui);
        bar.focus(ui);
        DeleteDialog { node, files }
    }

    pub fn work(&self) -> Work {
        Work::Delete(self.files.clone())
    }
}
