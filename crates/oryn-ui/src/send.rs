//! The dialog that asks for the folder that files are copied or moved to.

use organza::{NodeId, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, title};
use crate::kit::{Kit, Tick, Ticked, at};
use crate::location::Location;
use crate::message::Message;
use crate::path::PathField;
use crate::work::{FoundPath, Selected, Work};

pub(crate) struct SendDialog {
    kit: Kit,
    pub node: NodeId,
    files: Selected,
    moves: bool,
    path: PathField,
    tick: Tick,
    checked: Option<bool>,
    checks: Option<bool>,
    start: Location,
    bar: Bar,
    /// The tickets of what the host was asked and has not answered: whether the
    /// folder in the field is there, and which one the user chooses instead.
    check: Option<u32>,
    choice: Option<u32>,
}

impl SendDialog {
    /// Asks where `files` go, with the path of the folder `start` in the field.
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        (files, moves): (Selected, bool),
        start: Location,
        checked: Option<bool>,
    ) -> SendDialog {
        let (path, bar) = (PathField::new(start.to_string()), Bar::default());
        let tick = Tick::default();
        let words = words(&files, moves);
        let input = field(kit, tr!("Folder"), path.start(), &path.slot);
        let choose = dialog::button(kit, tr!("Choose…"), Message::Browse).h(32.);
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
            .child(row)
            .children(checked.map(|_| {
                let words = tr!("Compare the copies with the originals");
                let tick = tick.el(kit, words, Message::CheckCopy);
                div().flex_row().child(tick)
            }));
        let node = dialog::open(ui, kit, &words, (560., None), content, &bar);
        path.select(ui);
        let dialog = SendDialog {
            kit: kit.clone(),
            node,
            files,
            moves,
            path,
            tick,
            checked,
            checks: None,
            start,
            bar,
            check: None,
            choice: None,
        };
        dialog.show(ui, "");
        dialog.show_tick(ui);
        dialog
    }

    fn show_tick(&self, ui: &mut Ui) {
        let Some(on) = self.checks.or(self.checked) else {
            return;
        };
        let ticked = if on { Ticked::Yes } else { Ticked::No };
        self.tick.show(ui, &self.kit, ticked);
    }

    pub fn turn_check(&mut self, ui: &mut Ui) {
        self.checks = self.checks.or(self.checked).map(|on| !on);
        self.show_tick(ui);
    }

    /// Says what the button does, and `trouble`, which is why it did not.
    fn show(&self, ui: &mut Ui, trouble: &str) {
        let empty = self.path.path(ui).trim().is_empty();
        let (note, bad) = match self.check {
            Some(_) => (tr!("Looking for the folder…"), false),
            None if empty => (tr!("It needs a folder."), true),
            None => (trouble, true),
        };
        let works = self.check.is_none() && !empty;
        let go = verb(self.moves);
        self.bar.show(ui, &self.kit, go, works, note, bad);
    }

    /// The path changed, so the answer for the one before is of no use.
    pub fn retype(&mut self, ui: &mut Ui) {
        self.path.edited = true;
        self.check = None;
        self.show(ui, "");
    }

    /// Has the host look for the folder, unless it does already.
    pub fn check(&mut self, ui: &mut Ui, ticket: u32) -> Option<Work> {
        let path = self.path.path(ui);
        if self.check.is_some() || path.trim().is_empty() {
            return None;
        }
        self.check = Some(ticket);
        // The button is off meanwhile, and what is wrong is put right here.
        ui.focus(at(&self.path.slot));
        self.show(ui, "");
        Some(Work::FindFolder {
            ticket,
            path,
            opens: false,
        })
    }

    /// Has the user choose a folder in the dialog of the system, unless it is open.
    pub fn browse(&mut self, ui: &mut Ui, ticket: u32) -> Option<Work> {
        if self.choice.is_some() {
            return None;
        }
        self.choice = Some(ticket);
        // The answer for the path in the field is of no use now.
        self.check = None;
        self.show(ui, "");
        Some(Work::ChooseFolder {
            ticket,
            title: words(&self.files, self.moves),
            button: verb(self.moves).into(),
            start: self.start.clone(),
        })
    }

    /// Takes an answer of the host. Returns what to do if there is a folder now.
    pub fn found(
        &mut self,
        ui: &mut Ui,
        ticket: u32,
        found: Result<FoundPath, String>,
    ) -> Option<Work> {
        if self.check == Some(ticket) {
            self.check = None;
        } else if self.choice == Some(ticket) {
            self.choice = None;
        } else {
            return None;
        }
        match found {
            Ok(found) => Some(Work::Send {
                files: self.files.clone(),
                moves: self.moves,
                to: found.folder,
                checks: self.checks,
            }),
            Err(why) => {
                ui.focus(at(&self.path.slot));
                self.show(ui, &why);
                None
            }
        }
    }
}

fn verb(moves: bool) -> &'static str {
    if moves { tr!("Move") } else { tr!("Copy") }
}

fn words(files: &Selected, moves: bool) -> String {
    let count = files.names.len();
    if moves {
        tr!(
            "Move {count} item to",
            "Move {count} items to",
            count = count
        )
    } else {
        tr!(
            "Copy {count} item to",
            "Copy {count} items to",
            count = count
        )
    }
}
