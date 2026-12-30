//! The dialog that asks for the folder that files are copied or moved to.

use std::path::PathBuf;

use organza::{NodeId, Slot, Ui, div};

use crate::dialog::{self, Bar, field, title, typed};
use crate::format;
use crate::kit::{Kit, at};
use crate::message::Message;
use crate::work::{Selected, Work};

pub(crate) struct SendDialog {
    kit: Kit,
    pub node: NodeId,
    files: Selected,
    moves: bool,
    /// The folder that stands in the field at first, and how the field has it.
    start: String,
    shown: String,
    path: Slot,
    bar: Bar,
    /// The tickets of what the host was asked and has not answered: whether the
    /// folder in the field is there, and which one the user chooses instead.
    check: Option<u32>,
    choice: Option<u32>,
}

impl SendDialog {
    /// Asks where `files` go, with the path of the folder `start` in the field.
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected, moves: bool, start: String) -> SendDialog {
        let (path, bar) = (Slot::default(), Bar::default());
        let words = words(&files, moves);
        let input = field(kit, "Folder", &start, &path);
        let choose = dialog::button(kit, "Choose…", Message::Browse).h(32.);
        let row = div()
            .flex_row()
            .gap(10.)
            .child(div().flex_1().min_w_0().child(input))
            .child(choose);
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(row);
        let node = dialog::open(ui, kit, &words, (560., None), content, &bar);
        ui.focus(at(&path));
        let shown = typed(ui, &path);
        // The caret at the end brings the end of a long path into view.
        ui.set_input_selection(at(&path), 0..shown.len());
        let dialog = SendDialog {
            kit: kit.clone(),
            node,
            files,
            moves,
            start,
            shown,
            path,
            bar,
            check: None,
            choice: None,
        };
        dialog.show(ui, "");
        dialog
    }

    /// The path in the field. The one that the dialog came with is taken as it
    /// is, as a name may end in a space or have a line break.
    fn target(&self, ui: &Ui) -> String {
        let path = typed(ui, &self.path);
        if path == self.shown {
            self.start.clone()
        } else {
            path.trim().into()
        }
    }

    /// Says what the button does, and `trouble`, which is why it did not.
    fn show(&self, ui: &mut Ui, trouble: &str) {
        let empty = self.target(ui).is_empty();
        let (note, bad) = match self.check {
            Some(_) => ("Looking for the folder…", false),
            None if empty => ("It needs a folder.", true),
            None => (trouble, true),
        };
        let works = self.check.is_none() && !empty;
        let go = verb(self.moves);
        self.bar.show(ui, &self.kit, go, works, note, bad);
    }

    /// The path changed, so the answer for the one before is of no use.
    pub fn retype(&mut self, ui: &mut Ui) {
        self.check = None;
        self.show(ui, "");
    }

    /// Has the host look for the folder, unless it does already.
    pub fn check(&mut self, ui: &mut Ui, ticket: u32) -> Option<Work> {
        let path = self.target(ui);
        if self.check.is_some() || path.is_empty() {
            return None;
        }
        self.check = Some(ticket);
        // The button is off meanwhile, and what is wrong is put right here.
        ui.focus(at(&self.path));
        self.show(ui, "");
        Some(Work::FindFolder { ticket, path })
    }

    /// Has the user choose a folder in the dialog of the system, unless it is open.
    pub fn browse(&mut self, ui: &mut Ui, ticket: u32) -> Option<Work> {
        if self.choice.is_some() {
            return None;
        }
        self.choice = Some(ticket);
        self.retype(ui);
        Some(Work::ChooseFolder {
            ticket,
            title: words(&self.files, self.moves),
            button: verb(self.moves).into(),
            start: self.start.clone(),
        })
    }

    /// Takes an answer of the host. Returns what to do if there is a folder now.
    pub fn found(&mut self, ui: &mut Ui, ticket: u32, to: Result<PathBuf, String>) -> Option<Work> {
        if self.check == Some(ticket) {
            self.check = None;
        } else if self.choice == Some(ticket) {
            self.choice = None;
        } else {
            return None;
        }
        match to {
            Ok(to) => Some(Work::Send {
                files: self.files.clone(),
                moves: self.moves,
                to,
            }),
            Err(why) => {
                ui.focus(at(&self.path));
                self.show(ui, &why);
                None
            }
        }
    }
}

fn verb(moves: bool) -> &'static str {
    if moves { "Move" } else { "Copy" }
}

fn words(files: &Selected, moves: bool) -> String {
    format!("{} {} to", verb(moves), format::items(files.names.len()))
}
