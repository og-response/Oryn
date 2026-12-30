//! How Properties opens, and how the host tells what it has found.

use organza::Ui;

use super::Window;
use super::jobs::selected;
use crate::dialog::Dialog;
use crate::properties::{ExamineRequest, PropertiesDialog, Traits};

impl Window {
    /// Shows what the selected files are.
    pub(super) fn open_properties(&mut self, ui: &mut Ui) {
        self.lists.ticket += 1;
        let (kit, open) = (&self.parts.kit, self.pane.open());
        let (dialog, request) =
            PropertiesDialog::open(ui, kit, open, selected(open), self.lists.ticket);
        self.jobs.dialog = Some(Dialog::Properties(Box::new(dialog)));
        self.jobs.examine = Some(request);
    }

    /// The next files to look at for Properties.
    pub fn next_examine(&mut self) -> Option<ExamineRequest> {
        self.jobs.examine.take()
    }

    /// Brings an answer to an [`ExamineRequest`]: what is known so far, or why
    /// the files cannot be looked at.
    pub fn examined(&mut self, ui: &mut Ui, ticket: u32, found: Result<Traits, String>) {
        self.hear(ui);
        if let Some(Dialog::Properties(dialog)) = &mut self.jobs.dialog {
            dialog.show(ui, ticket, found);
        }
    }
}
