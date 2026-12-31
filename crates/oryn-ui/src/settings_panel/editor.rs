use organza::{El, FONT_SEMIBOLD, Slot, Ui, div};
use oryn_words::{later, tr, translated};

use super::option;
use crate::dialog::{field, typed};
use crate::kit::{Kit, at, enable};
use crate::message::Message;

const EDITOR: &str = later!("Text editor");
const EDITOR_ABOUT: &str =
    later!("Opens the selected files with F4. Leave it empty for the one of the system.");

#[derive(Default)]
pub(super) struct Editor {
    field: Slot,
    keep: Slot,
    kept: Option<String>,
}

impl Editor {
    pub fn el(&self, kit: &Kit) -> El {
        let label = translated(EDITOR);
        let field = field(kit, label, "", &self.field)
            .placeholder(tr!("Program"))
            .access_help(translated(EDITOR_ABOUT))
            .flex_1()
            .min_w_0()
            .on_change(kit.inbox.sends(Message::TypeEditor))
            .on_submit(kit.inbox.sends(Message::KeepEditor));
        let keep = kit
            .text_button(tr!("Save"), "", Message::KeepEditor)
            .access_label(tr!("Save the text editor"))
            .slot(&self.keep)
            .h(32.)
            .text_color(kit.colors.accent)
            .font_weight(FONT_SEMIBOLD);
        let line = div()
            .flex_row()
            .items_center()
            .gap(6.)
            .child(field)
            .child(keep);
        div()
            .flex_col()
            .gap(8.)
            .child(option(kit, label, translated(EDITOR_ABOUT)))
            .child(line)
    }

    pub fn show(&mut self, ui: &mut Ui, editor: &str) {
        if self.kept.as_deref() != Some(editor) {
            self.kept = Some(editor.into());
            if typed(ui, &self.field) != editor {
                ui.set_input_text(at(&self.field), editor);
            }
        }
        self.show_field(ui);
    }

    pub fn show_field(&self, ui: &mut Ui) {
        let changed = self.changed(ui).is_some();
        let focused = ui.focused().is_some();
        enable(ui, at(&self.keep), changed);
        if focused && ui.focused().is_none() {
            ui.focus(at(&self.field));
        }
    }

    pub fn changed(&self, ui: &Ui) -> Option<String> {
        let line = typed(ui, &self.field).trim().to_string();
        (self.kept.as_deref() != Some(&line)).then_some(line)
    }
}
