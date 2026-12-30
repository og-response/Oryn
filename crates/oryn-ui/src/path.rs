//! What the fields have in common that a path is typed in.

use organza::{Slot, Ui};

use crate::dialog::typed;
use crate::kit::at;

/// A field that starts with a path in it.
#[derive(Default)]
pub(crate) struct PathField {
    pub slot: Slot,
    start: String,
    /// How the field has the first path: it has a space for a line break.
    shown: String,
}

impl PathField {
    pub fn new(start: String) -> PathField {
        PathField {
            start,
            ..PathField::default()
        }
    }

    /// The path that stands in the field at first.
    pub fn start(&self) -> &str {
        &self.start
    }

    /// Goes to the field, which was just mounted with its first path.
    pub fn open(&mut self, ui: &mut Ui) {
        self.shown = typed(ui, &self.slot);
        self.select(ui);
    }

    /// Goes to the field and selects the whole path.
    pub fn select(&self, ui: &mut Ui) {
        let field = at(&self.slot);
        ui.focus(field);
        // The caret at the end brings the end of a long path into view.
        let end = ui.input_text(field).map_or(0, str::len);
        ui.set_input_selection(field, 0..end);
    }

    /// The path in the field. The first one is taken as it was, also with a line break.
    pub fn path(&self, ui: &Ui) -> String {
        let path = typed(ui, &self.slot);
        if path == self.shown {
            self.start.clone()
        } else {
            path
        }
    }
}
