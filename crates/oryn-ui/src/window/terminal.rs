use std::rc::Rc;
use std::time::Instant;

use organza::Ui;
use oryn_words::translated;

use super::Window;
use crate::folder::Open;
use crate::terminal::Shells;
use crate::work::ON_SERVER;

impl Window {
    pub fn offer_terminal(&mut self, ui: &mut Ui, shells: Rc<dyn Shells>) {
        self.drawer.offer(shells);
        self.show_terminal(ui);
    }

    pub fn runs_in_terminal(&self) -> bool {
        self.drawer.runs_program()
    }

    pub(super) fn toggle_terminal(&mut self, ui: &mut Ui) {
        let seen = self.cursors_in_view(ui);
        if self.drawer.is_shown() {
            let focused = self.drawer.has_focus(ui);
            self.drawer.close(ui);
            self.leave_terminal(ui, focused);
        } else if self.pane.open().is_far() {
            // Its shell would run on this computer.
            self.jobs.tell(translated(ON_SERVER).into());
            self.show_status(ui);
        } else {
            self.close_path(ui);
            let folder = shell_folder(self.pane.open());
            self.drawer.open(ui, &self.parts.kit, folder);
        }
        self.show_terminal(ui);
        self.reveal(ui, seen);
    }

    pub(super) fn terminal_ended(&mut self, ui: &mut Ui, why: Option<String>) {
        let focused = self.drawer.has_focus(ui);
        self.drawer.end(ui);
        self.leave_terminal(ui, focused);
        self.show_terminal(ui);
        if let Some(why) = why {
            self.jobs.tell(why);
            self.show_status(ui);
        }
    }

    fn leave_terminal(&self, ui: &mut Ui, focused: bool) {
        if focused || ui.focused().is_none() {
            self.pane.files.focus(ui);
        }
    }

    pub(super) fn show_terminal(&self, ui: &mut Ui) {
        let (offered, shown) = (self.drawer.is_offered(), self.drawer.is_shown());
        self.parts.status.offer_terminal(ui, offered, shown);
    }

    pub(super) fn settle_terminal(&mut self, ui: &mut Ui, now: Instant) {
        let folder = shell_folder(self.pane.open());
        self.drawer.follow(ui, folder, now);
    }
}

fn shell_folder(open: &Open) -> Option<&str> {
    let is_folder = open.is_here() && open.archive.is_none();
    let root = Some(open.root()).filter(|root| is_folder && !root.is_nowhere())?;
    root.here().filter(|_| root.tag().is_none())
}
