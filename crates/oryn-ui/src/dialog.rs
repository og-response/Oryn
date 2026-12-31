//! What the dialogs have in common: a panel in the middle of the window with a
//! line of buttons at its bottom.

use organza::style::{Display, LengthPercentageAuto};
use organza::{Color, El, FONT_SEMIBOLD, NodeId, Overlay, Role, Slot, Ui, div, text, text_input};
use oryn_words::tr;

use crate::clash::ClashDialog;
use crate::delete::DeleteDialog;
use crate::kit::{Kit, SMALL, at, enable, line, show};
use crate::message::Message;
use crate::names::NameDialog;
use crate::pack::PackDialog;
use crate::programs::ProgramsDialog;
use crate::properties::PropertiesDialog;
use crate::rename::RenameDialog;
use crate::search::SearchDialog;
use crate::send::SendDialog;
use crate::shortcuts_dialog::ShortcutsDialog;
use crate::theme::DELETE;
use crate::troubles::TroublesDialog;
use crate::utility::UtilityDialog;
use crate::window::Unfinished;

/// The dialog that is open.
pub(crate) enum Dialog {
    Name(NameDialog),
    Rename(RenameDialog),
    Pack(PackDialog),
    Clash(ClashDialog),
    Delete(DeleteDialog),
    Send(SendDialog),
    Properties(Box<PropertiesDialog>),
    Troubles(TroublesDialog),
    Search(SearchDialog),
    Shortcuts(ShortcutsDialog),
    Programs(ProgramsDialog),
    Utility(UtilityDialog),
}

impl Dialog {
    pub fn node(&self) -> NodeId {
        match self {
            Dialog::Name(dialog) => dialog.node,
            Dialog::Rename(dialog) => dialog.node,
            Dialog::Pack(dialog) => dialog.node,
            Dialog::Clash(dialog) => dialog.node,
            Dialog::Delete(dialog) => dialog.node,
            Dialog::Send(dialog) => dialog.node,
            Dialog::Properties(dialog) => dialog.node,
            Dialog::Troubles(dialog) => dialog.node,
            Dialog::Search(dialog) => dialog.node,
            Dialog::Utility(dialog) => dialog.node(),
            Dialog::Shortcuts(dialog) => dialog.node,
            Dialog::Programs(dialog) => dialog.node,
        }
    }

    /// Goes back to the page before, if the dialog shows another one.
    pub fn goes_back(&mut self, ui: &mut Ui) -> bool {
        match self {
            Dialog::Shortcuts(dialog) => dialog.goes_back(ui),
            Dialog::Programs(dialog) => dialog.goes_back(ui),
            _ => false,
        }
    }

    /// Brings the rows in view in line with the scroll. It runs in every frame.
    pub fn settle(&mut self, ui: &mut Ui) {
        match self {
            Dialog::Name(_)
            | Dialog::Pack(_)
            | Dialog::Delete(_)
            | Dialog::Send(_)
            | Dialog::Properties(_)
            | Dialog::Search(_)
            | Dialog::Shortcuts(_)
            | Dialog::Programs(_) => {}
            Dialog::Rename(dialog) => dialog.settle(ui),
            Dialog::Clash(dialog) => dialog.settle(ui),
            Dialog::Troubles(dialog) => dialog.settle(ui),
            Dialog::Utility(dialog) => dialog.settle(ui),
        }
    }
}

/// The line at the bottom: a note, Cancel, and the button that does it.
#[derive(Default)]
pub(crate) struct Bar {
    note: Slot,
    cancel: Slot,
    go: Slot,
    word: Slot,
}

impl Bar {
    fn el(&self, kit: &Kit) -> El {
        let go = blank(kit, "", Message::Confirm)
            .slot(&self.go)
            .bg(kit.colors.fill)
            .hover_bg(kit.colors.fill.opacity(0.9))
            .text_color(Color::WHITE)
            .child(text("").slot(&self.word).whitespace_nowrap());
        div()
            .h(62.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(10.)
            .px(22.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(line("").slot(&self.note).flex_1())
            .child(button(kit, tr!("Cancel"), Message::Cancel).slot(&self.cancel))
            .child(go)
    }

    /// Says what the button does and whether it can. `bad` marks the note as the reason.
    pub fn show(&self, ui: &mut Ui, kit: &Kit, go: &str, works: bool, note: &str, bad: bool) {
        ui.set_text(at(&self.word), go);
        ui.set_access(at(&self.go), |a| a.label = Some(go.into()));
        enable(ui, at(&self.go), works);
        ui.set_text(at(&self.note), note);
        let colors = &kit.colors;
        let color = if bad { colors.danger } else { colors.muted };
        ui.set_text_color(at(&self.note), color);
    }

    /// Gives the button the colour of what cannot be taken back.
    pub fn warn(&self, ui: &mut Ui) {
        ui.set_bg(at(&self.go), DELETE);
        ui.set_hover(at(&self.go), |h| h.bg = Some(DELETE.opacity(0.9)));
    }

    /// Shows Cancel, or leaves it out while the dialog has changed nothing.
    pub fn offer_cancel(&self, ui: &mut Ui, offered: bool) {
        show(ui, at(&self.cancel), Display::Flex, offered);
    }

    pub fn focus(&self, ui: &mut Ui) {
        ui.focus(at(&self.go));
    }
}

/// A button of a dialog without its colours and its word.
fn blank(kit: &Kit, label: &str, message: Message) -> El {
    kit.control(label, message)
        .h(34.)
        .px(16.)
        .rounded(9.)
        .font_weight(FONT_SEMIBOLD)
        .focus_ring(kit.colors.accent, 2., 2.)
}

/// A button that is not the one that does what the dialog is for.
pub(crate) fn button(kit: &Kit, label: &str, message: Message) -> El {
    blank(kit, label, message)
        .bg(kit.colors.field)
        .border(1.)
        .border_color(kit.colors.line)
        .hover_bg(kit.colors.segment)
        .child(text(label).whitespace_nowrap())
}

/// Opens a dialog of at most this size. Without a height it is as high as
/// `content`. A press beside it closes nothing, as it may hold work.
pub(crate) fn open(
    ui: &mut Ui,
    kit: &Kit,
    label: &str,
    size: (f32, Option<f32>),
    content: El,
    bar: &Bar,
) -> NodeId {
    let (width, height) = size;
    let panel = kit
        .panel(label, 14.)
        .role(Role::Dialog)
        .w(width)
        .when(height.is_some(), |el| el.h(height.unwrap_or_default()))
        .style(|s| {
            s.max_size.width = LengthPercentageAuto::Percent(1.);
            s.max_size.height = LengthPercentageAuto::Percent(1.);
        })
        .flex_col()
        .overflow_hidden()
        .child(content.flex_1().min_h_0())
        .child(bar.el(kit));
    let veil = kit
        .veil(20.)
        .flex_row()
        .items_center()
        .justify_center()
        .child(panel);
    let options = Overlay {
        modal: true,
        // Escape.
        on_dismiss: Some(Box::new(kit.inbox.sends(Message::Cancel))),
        ..Default::default()
    };
    ui.open_overlay(veil, options)
}

/// Asks whether to quit while the host is still at something.
pub(crate) fn ask_to_quit(ui: &mut Ui, kit: &Kit, what: Unfinished) -> NodeId {
    let (words, then) = match what {
        Unfinished::Work => (
            tr!("Quit while Oryn is still working?"),
            tr!("The work stops. What is done by then stays."),
        ),
        Unfinished::Program => (
            tr!("Quit while a program runs in the terminal?"),
            tr!("The program ends with Oryn."),
        ),
    };
    let bar = Bar::default();
    let content = div()
        .flex_col()
        .gap(8.)
        .p(22.)
        .child(title(words))
        .child(text(then).text_color(kit.colors.muted));
    let node = open(ui, kit, words, (440., None), content, &bar);
    bar.show(ui, kit, tr!("Quit"), true, "", false);
    bar.focus(ui);
    node
}

pub(crate) fn title(words: &str) -> El {
    text(words)
        .role(Role::Heading)
        .text_size(17.)
        .line_height(22.)
        .font_weight(FONT_SEMIBOLD)
}

/// A field to type in.
pub(crate) fn field(kit: &Kit, label: &str, initial: &str, slot: &Slot) -> El {
    text_input(initial)
        .slot(slot)
        .access_label(label)
        .w_full()
        .h(32.)
        .flex_shrink_0()
        .px(10.)
        .py(6.)
        .rounded(8.)
        .bg(kit.colors.window)
        .border(1.)
        .border_color(kit.colors.line)
        .focus_border_color(kit.colors.accent)
        .on_change(kit.inbox.sends(Message::Retype))
        .on_submit(kit.inbox.sends(Message::Confirm))
}

/// A control with its name above it.
pub(crate) fn labelled(kit: &Kit, label: &str, control: El) -> El {
    div()
        .flex_col()
        .gap(5.)
        .child(note(kit, label).access_hidden())
        .child(control)
}

/// Small text that comes second.
pub(crate) fn note(kit: &Kit, words: &str) -> El {
    line(words).text_size(SMALL).text_color(kit.colors.dim)
}

/// The text of a field.
pub(crate) fn typed(ui: &Ui, field: &Slot) -> String {
    ui.input_text(at(field)).unwrap_or_default().to_string()
}
