//! What the fields have in common that a path is typed in.

use organza::{Slot, Ui};

use crate::dialog::typed;
use crate::kit::at;

/// A field that starts with a path in it.
#[derive(Default)]
pub(crate) struct PathField {
    pub slot: Slot,
    start: String,
    /// Whether the user changed the path since.
    pub edited: bool,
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

    /// Goes to the field and selects the whole path.
    pub fn select(&self, ui: &mut Ui) {
        self.focus(ui);
        // The caret at the end brings the end of a long path into view.
        let end = typed(ui, &self.slot).len();
        ui.set_input_selection(at(&self.slot), 0..end);
    }

    pub fn focus(&self, ui: &mut Ui) {
        ui.focus(at(&self.slot));
    }

    /// The path in the field. Until the user changes it, it is the first one as it
    /// was, also with a line break, for which the field has a space.
    pub fn path(&self, ui: &Ui) -> String {
        if self.edited {
            typed(ui, &self.slot)
        } else {
            self.start.clone()
        }
    }
}
