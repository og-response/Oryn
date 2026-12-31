use organza::Ui;
use oryn_words::tr;

use super::Window;
use crate::dialog::Dialog;
use crate::mask::{MaskDialog, extension};
use crate::message::{Message, Step};

impl Window {
    pub(super) fn select(&mut self, ui: &mut Ui, message: Message) {
        match message {
            Message::MarkFile => return self.mark_file(ui),
            Message::SelectAll => self.pane.select_all(),
            Message::ClearSelection => self.pane.open_mut().selection.clear(),
            Message::InvertSelection => {
                let open = self.pane.open_mut();
                open.selection.turn(&open.entries, &open.order);
            }
            Message::SelectExtension => {
                let open = self.pane.open_mut();
                let same = open.same_extension();
                open.selection.put(&open.entries, &same, true);
            }
            Message::AskMask { selects } => return self.ask_mask(ui, selects),
            _ => return,
        }
        self.show_selection(ui);
    }

    fn mark_file(&mut self, ui: &mut Ui) {
        let start = self
            .pane
            .cursor()
            .filter(|_| !self.pane.open().selection.gap);
        let Some(index) = start.or_else(|| self.pane.stepped(Step::Down)) else {
            return;
        };
        self.pane.columns.go_on();
        self.pane.mark_at(index);
        self.show_selection(ui);
        self.pane.reveal(ui, self.pane.cursor());
        self.pane.files.focus(ui);
        self.say_cursor(ui);
    }

    pub(super) fn say_cursor(&self, ui: &mut Ui) {
        let open = self.pane.open();
        let Some(entry) = open
            .selection
            .cursor
            .filter(|_| open.selection.is_marking())
        else {
            return;
        };
        let name = open.entries.get(entry as usize).name;
        let words = match open.selection.contains(entry) {
            true => tr!("{name}, selected", name = name),
            false => tr!("{name}, not selected", name = name),
        };
        self.parts.status.speak(ui, &words);
    }

    fn ask_mask(&mut self, ui: &mut Ui, selects: bool) {
        let open = self.pane.open();
        let current = open.current().map(|entry| open.entries.get(entry as usize));
        let own = current.and_then(|file| extension(file.name).filter(|_| !file.folder));
        let start = own.map_or("*".into(), |own| format!("*.{own}"));
        let dialog = MaskDialog::open(ui, &self.parts.kit, selects, &start);
        self.jobs.dialog = Some(Dialog::Mask(dialog));
        self.count_mask(ui);
    }

    fn fitting(&self, ui: &Ui) -> Vec<u32> {
        let Some(Dialog::Mask(dialog)) = &self.jobs.dialog else {
            return Vec::new();
        };
        let open = self.pane.open();
        let mut fitting = open.fitting(&dialog.mask(ui));
        fitting.retain(|&entry| dialog.selects || open.selection.contains(entry));
        fitting
    }

    pub(super) fn count_mask(&mut self, ui: &mut Ui) {
        let count = self.fitting(ui).len();
        if let Some(Dialog::Mask(dialog)) = &self.jobs.dialog {
            dialog.show(ui, count);
        }
    }

    pub(super) fn use_mask(&mut self, ui: &mut Ui) {
        let fitting = self.fitting(ui);
        if fitting.is_empty() {
            return;
        }
        if let Some(Dialog::Mask(dialog)) = self.close_dialog(ui) {
            let open = self.pane.open_mut();
            open.selection.put(&open.entries, &fitting, dialog.selects);
            self.show_selection(ui);
        }
    }
}
