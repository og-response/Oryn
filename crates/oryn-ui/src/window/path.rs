//! The field that takes the place of the path, for a folder that the user types.

use std::ops::Range;

use organza::{NodeId, Ui};
use oryn_words::tr;

use super::Window;
use crate::dialog;
use crate::folder::{Place, Travel};
use crate::kit::at;
use crate::location::Location;
use crate::message::Message;
use crate::path::PathField;
use crate::work::{FoundPath, Work};

/// The field while it is open.
pub(super) struct TypedPath {
    field: PathField,
    state: State,
    /// What had the keyboard before, and whether that was the button for the
    /// field, which is another node when the path is back.
    before: Option<NodeId>,
    from_button: bool,
    /// Whether the tab went on its way to another folder since.
    overtaken: bool,
}

enum State {
    Typing,
    /// The host looks for the folder, with this ticket.
    Looking(u32),
    /// Why the folder does not open.
    Failed(String),
}

impl TypedPath {
    fn has_focus(&self, ui: &Ui) -> bool {
        ui.focused() == self.field.slot.get()
    }

    /// The text of the field, and what is selected of it.
    pub fn text(&self, ui: &Ui) -> (String, Range<usize>) {
        let selected = ui.input_selection(at(&self.field.slot));
        (
            dialog::typed(ui, &self.field.slot),
            selected.unwrap_or_default(),
        )
    }

    /// What there is to say about the path.
    pub fn says(&self) -> Option<&str> {
        match &self.state {
            State::Typing => None,
            State::Looking(_) => Some(tr!("Looking for the folder…")),
            State::Failed(why) => Some(why),
        }
    }

    pub fn overtake(&mut self) {
        self.overtaken = true;
    }
}

impl Window {
    /// Has the user type a path in place of the one that is shown, which is
    /// selected in the field.
    pub(super) fn type_path(&mut self, ui: &mut Ui) {
        if let Some(typed) = &self.typed {
            return typed.field.select(ui);
        }
        let before = ui.focused();
        let path = self.pane.tab().path();
        let start = path
            .filter(|path| path.tag().is_none())
            .map(Location::to_string);
        let field = PathField::new(start.unwrap_or_default());
        let bar = self.path_bar();
        bar.type_path(ui, &field.slot, field.start());
        field.select(ui);
        self.typed = Some(TypedPath {
            field,
            state: State::Typing,
            before,
            from_button: before.is_some() && before == bar.path_button(),
            overtaken: false,
        });
    }

    /// Brings the path back.
    pub(super) fn close_path(&mut self, ui: &mut Ui) {
        if self.typed.take().is_none() {
            return;
        }
        self.show_path(ui);
        self.show_status(ui);
        // The field may have had it.
        if ui.focused().is_none() {
            self.pane.files.focus(ui);
        }
    }

    /// Brings the path back, and the keyboard to where it was.
    pub(super) fn leave_path(&mut self, ui: &mut Ui) {
        let typed = self.typed.as_ref();
        let from_button = typed.is_some_and(|typed| typed.from_button);
        let before = typed.and_then(|typed| typed.before);
        self.close_path(ui);
        if from_button {
            let button = self.path_bar().path_button();
            button.inspect(|&button| ui.focus_visible(button));
        } else {
            before.inspect(|&before| ui.focus(before));
        }
    }

    /// Brings the path back once the user has gone on to something else, before
    /// `next` is done, which may open a dialog. A question of the host above the
    /// field gives the keyboard back to it.
    pub(super) fn settle_path(&mut self, ui: &mut Ui, next: Option<&Message>) {
        // The files have the keyboard by then.
        let escape = next == Some(&Message::Escape);
        // A press in the field is one in its pane too.
        let own = next == Some(&Message::Activate(self.pane.files.list()));
        // Files from another application may only pass over the window.
        let ends = next.is_some_and(|next| next.is_new() && !next.works_beside_path()) && !own;
        let left = |typed: &TypedPath| {
            let moved = ends || !(escape || typed.has_focus(ui));
            typed.overtaken || (moved && ui.overlays().is_empty())
        };
        if self.typed.as_ref().is_some_and(left) {
            self.close_path(ui);
        }
    }

    /// Puts the field into the bar that has the path now, as it was in the one before.
    pub(super) fn keep_typing(&self, ui: &mut Ui, text: &str, selected: Range<usize>) {
        let bar = self.path_bar();
        let stays = |typed: &&TypedPath| {
            let field = typed.field.slot.get();
            field.and_then(|field| ui.parent(field)) == Some(bar.root())
        };
        if let Some(typed) = self.typed.as_ref().filter(|typed| !stays(typed)) {
            bar.type_path(ui, &typed.field.slot, text);
            typed.field.focus(ui);
            ui.set_input_selection(at(&typed.field.slot), selected);
            self.mark_path(ui);
        }
    }

    /// The path changed, so what the host says about the one before is of no use.
    pub(super) fn retype_path(&mut self, ui: &mut Ui) {
        if let Some(typed) = &mut self.typed {
            typed.field.edited = true;
        }
        self.set_state(ui, State::Typing);
    }

    fn set_state(&mut self, ui: &mut Ui, state: State) {
        if let Some(typed) = &mut self.typed {
            typed.state = state;
            self.mark_path(ui);
            self.show_status(ui);
        }
    }

    fn mark_path(&self, ui: &mut Ui) {
        if let Some(typed) = &self.typed {
            let bad = matches!(typed.state, State::Failed(_));
            self.path_bar().mark_path(ui, &typed.field.slot, bad);
        }
    }

    /// Has the host look for the folder in the field, unless it does already.
    pub(super) fn go_to_path(&mut self, ui: &mut Ui) {
        let Some(typed) = &self.typed else { return };
        if matches!(typed.state, State::Looking(_)) {
            return;
        }
        let path = typed.field.path(ui);
        if !path.is_empty() && Some(&path[..]) == self.pane.open().path().here() {
            // It is open, and stays so.
            self.close_path(ui);
            if self.pane.tab().leaves() {
                self.visit(path);
            }
            return;
        }
        self.jobs.ticket += 1;
        let ticket = self.jobs.ticket;
        self.jobs.ask(Work::FindFolder {
            ticket,
            path,
            opens: true,
        });
        self.set_state(ui, State::Looking(ticket));
    }

    /// Takes the answer of the host if the field waits for it, and opens the folder.
    pub(super) fn found_path(
        &mut self,
        ui: &mut Ui,
        ticket: u32,
        found: &Result<FoundPath, String>,
    ) {
        let waits = |typed: &TypedPath| matches!(typed.state, State::Looking(t) if t == ticket);
        if !self.typed.as_ref().is_some_and(waits) {
            return;
        }
        let found = match found {
            Ok(found) => found,
            Err(why) => return self.set_state(ui, State::Failed(why.clone())),
        };
        self.close_path(ui);
        self.open_found(ui, found);
    }

    pub(super) fn open_found(&mut self, ui: &mut Ui, found: &FoundPath) {
        let folder = Location::from(found.folder.as_path());
        if self.pane.open().is_results() {
            return self.open_beside_results(ui, Place::At(folder), found.file.clone());
        }
        if found.file.is_none() {
            return self.visit(folder);
        }
        // A folder that opens anew has no filter that hides the file.
        self.ask_for(Place::At(folder), Travel::To);
        self.pane.tab_mut().picks = found.file.clone();
    }
}
