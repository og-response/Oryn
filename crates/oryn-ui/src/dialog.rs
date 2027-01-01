use organza::style::{Display, LengthPercentageAuto};
use organza::{Color, El, FONT_SEMIBOLD, NodeId, Overlay, Role, Slot, Ui, div, text, text_input};
use oryn_words::tr;

use crate::clash::ClashDialog;
use crate::delete::DeleteDialog;
use crate::kit::{Kit, SMALL, at, enable, line, show};
use crate::message::Message;
use crate::names::NameDialog;
use crate::new_look::NewLookDialog;
use crate::pack::PackDialog;
use crate::programs::ProgramsDialog;
use crate::properties::PropertiesDialog;
use crate::rename::RenameDialog;
use crate::saved::SaveDialog;
use crate::search::SearchDialog;
use crate::send::SendDialog;
use crate::server::ServerDialog;
use crate::shortcuts_dialog::ShortcutsDialog;
use crate::tags_dialog::TagsDialog;
use crate::theme::DELETE;
use crate::troubles::TroublesDialog;
use crate::unsaved::UnsavedDialog;
use crate::utility::UtilityDialog;
use crate::window::Unfinished;
use crate::works_dialog::WorksDialog;

pub(crate) enum Dialog {
    Name(NameDialog),
    Rename(RenameDialog),
    Pack(PackDialog),
    Mask(crate::mask::MaskDialog),
    Date(crate::date::DateDialog),
    OpenWith(crate::open_with::OpenWithDialog),
    Split(crate::parts::SplitDialog),
    Remake(crate::remake::RemakeDialog),
    Clash(ClashDialog),
    Delete(DeleteDialog),
    Send(SendDialog),
    Properties(Box<PropertiesDialog>),
    Troubles(TroublesDialog),
    Works(WorksDialog),
    Search(SearchDialog),
    Save(SaveDialog),
    Unsaved(UnsavedDialog),
    Shortcuts(ShortcutsDialog),
    Programs(ProgramsDialog),
    Tags(TagsDialog),
    Utility(UtilityDialog),
    Server(ServerDialog),
    NewLook(NewLookDialog),
}

impl Dialog {
    pub fn node(&self) -> NodeId {
        match self {
            Dialog::Name(dialog) => dialog.node,
            Dialog::Rename(dialog) => dialog.node,
            Dialog::Pack(dialog) => dialog.node,
            Dialog::Mask(dialog) => dialog.node,
            Dialog::Date(dialog) => dialog.node,
            Dialog::OpenWith(dialog) => dialog.node,
            Dialog::Split(dialog) => dialog.node,
            Dialog::Remake(dialog) => dialog.node,
            Dialog::Clash(dialog) => dialog.node,
            Dialog::Delete(dialog) => dialog.node,
            Dialog::Send(dialog) => dialog.node,
            Dialog::Properties(dialog) => dialog.node,
            Dialog::Troubles(dialog) => dialog.node,
            Dialog::Works(dialog) => dialog.node,
            Dialog::Search(dialog) => dialog.node,
            Dialog::Save(dialog) => dialog.node,
            Dialog::Unsaved(dialog) => dialog.node,
            Dialog::Utility(dialog) => dialog.node(),
            Dialog::Shortcuts(dialog) => dialog.node,
            Dialog::Programs(dialog) => dialog.node,
            Dialog::Tags(dialog) => dialog.node,
            Dialog::Server(dialog) => dialog.node,
            Dialog::NewLook(dialog) => dialog.node,
        }
    }

    pub fn goes_back(&mut self, ui: &mut Ui) -> bool {
        match self {
            Dialog::Shortcuts(dialog) => dialog.goes_back(ui),
            Dialog::Programs(dialog) => dialog.goes_back(ui),
            Dialog::Tags(dialog) => dialog.goes_back(ui),
            Dialog::Utility(dialog) => dialog.goes_back(ui),
            _ => false,
        }
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        match self {
            Dialog::Name(_)
            | Dialog::Pack(_)
            | Dialog::Mask(_)
            | Dialog::Date(_)
            | Dialog::OpenWith(_)
            | Dialog::Split(_)
            | Dialog::Remake(_)
            | Dialog::Delete(_)
            | Dialog::Send(_)
            | Dialog::Properties(_)
            | Dialog::Works(_)
            | Dialog::Search(_)
            | Dialog::Save(_)
            | Dialog::Unsaved(_)
            | Dialog::Shortcuts(_)
            | Dialog::Programs(_)
            | Dialog::Tags(_)
            | Dialog::Server(_)
            | Dialog::NewLook(_) => {}
            Dialog::Rename(dialog) => dialog.settle(ui),
            Dialog::Clash(dialog) => dialog.settle(ui),
            Dialog::Troubles(dialog) => dialog.settle(ui),
            Dialog::Utility(dialog) => dialog.settle(ui),
        }
    }
}

#[derive(Default)]
pub(crate) struct Bar {
    note: Slot,
    cancel: Slot,
    cancel_word: Slot,
    go: Slot,
    word: Slot,
    other: Option<(&'static str, Message)>,
    beside: Slot,
}

impl Bar {
    pub fn with(label: &'static str, message: Message) -> Bar {
        Bar {
            other: Some((label, message)),
            ..Bar::default()
        }
    }

    fn el(&self, kit: &Kit) -> El {
        let go = blank(kit, "", Message::Confirm)
            .slot(&self.go)
            .bg(kit.main().0)
            .hover_bg(kit.main().0.opacity(0.9))
            .text_color(kit.main().1)
            .child(text("").slot(&self.word).whitespace_nowrap());
        let word = text(tr!("Cancel")).slot(&self.cancel_word);
        let cancel = framed(kit, tr!("Cancel"), Message::Cancel)
            .slot(&self.cancel)
            .child(word.whitespace_nowrap());
        div()
            .h(62.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(10.)
            .px(22.)
            .border_t(1.)
            .border_color(kit.edge_color())
            .child(line("").slot(&self.note).flex_1())
            .children(
                (self.other.clone())
                    .map(|(label, message)| button(kit, label, message).slot(&self.beside)),
            )
            .child(cancel)
            .child(go)
    }

    pub fn show(&self, ui: &mut Ui, kit: &Kit, go: &str, works: bool, note: &str, bad: bool) {
        ui.set_text(at(&self.word), go);
        ui.set_access(at(&self.go), |a| a.label = Some(go.into()));
        enable(ui, at(&self.go), works);
        ui.set_text(at(&self.note), note);
        let colors = &kit.colors;
        let color = if bad { colors.danger } else { colors.muted };
        ui.set_text_color(at(&self.note), color);
    }

    pub fn warn(&self, ui: &mut Ui) {
        self.tint(ui, DELETE, Color::WHITE);
    }

    pub fn calm(&self, ui: &mut Ui, kit: &Kit) {
        let (fill, ink) = kit.main();
        self.tint(ui, fill, ink);
    }

    fn tint(&self, ui: &mut Ui, fill: Color, ink: Color) {
        ui.set_paint(at(&self.go), |p| (p.bg, p.text_color) = (fill, Some(ink)));
        ui.set_hover(at(&self.go), |h| h.bg = Some(fill.opacity(0.9)));
    }

    pub fn call_cancel(&self, ui: &mut Ui, words: &str) {
        ui.set_text(at(&self.cancel_word), words);
        ui.set_access(at(&self.cancel), |a| a.label = Some(words.into()));
    }

    pub fn offer_cancel(&self, ui: &mut Ui, offered: bool) {
        show(ui, at(&self.cancel), Display::Flex, offered);
    }

    pub fn offer_other(&self, ui: &mut Ui, works: bool) {
        enable(ui, at(&self.beside), works);
    }

    pub fn focus(&self, ui: &mut Ui) {
        ui.focus(at(&self.go));
    }

    /// Goes to Cancel, for what should not be done without a thought, and shows
    /// it after a click too, as Enter does not do what the other button says.
    pub fn focus_cancel(&self, ui: &mut Ui) {
        ui.focus_visible(at(&self.cancel));
    }
}

fn blank(kit: &Kit, label: &str, message: Message) -> El {
    kit.control(label, message)
        .h(34.)
        .px(16.)
        .rounded(kit.round(9.))
        .font_weight(FONT_SEMIBOLD)
        .focus_ring(kit.colors.accent, 2., 2.)
}

pub(crate) fn button(kit: &Kit, label: &str, message: Message) -> El {
    framed(kit, label, message).child(text(label).whitespace_nowrap())
}

fn framed(kit: &Kit, label: &str, message: Message) -> El {
    blank(kit, label, message)
        .bg(kit.colors.field)
        .border(1.)
        .border_color(kit.edge_color())
        .hover_bg(if kit.soft {
            kit.colors.field.lerp(kit.colors.text, 0.05)
        } else {
            kit.colors.segment
        })
}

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
        on_dismiss: Some(Box::new(kit.inbox.sends(Message::Cancel))),
        ..Default::default()
    };
    ui.open_overlay(veil, options)
}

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

pub(crate) fn field(kit: &Kit, label: &str, initial: &str, slot: &Slot) -> El {
    text_input(initial)
        .slot(slot)
        .access_label(label)
        .w_full()
        .h(32.)
        .flex_shrink_0()
        .px(if kit.soft { 14. } else { 10. })
        .py(6.)
        .rounded(kit.round(8.))
        .bg(if kit.soft {
            kit.colors.field
        } else {
            kit.colors.window
        })
        .border(1.)
        .border_color(kit.edge_color())
        .focus_border_color(kit.colors.accent)
        .on_change(kit.inbox.sends(Message::Retype))
        .on_submit(kit.inbox.sends(Message::Confirm))
}

pub(crate) fn labelled(kit: &Kit, label: &str, control: El) -> El {
    div()
        .flex_col()
        .gap(5.)
        .child(note(kit, label).access_hidden())
        .child(control)
}

pub(crate) fn note(kit: &Kit, words: &str) -> El {
    line(words).text_size(SMALL).text_color(kit.colors.dim)
}

pub(crate) fn typed(ui: &Ui, field: &Slot) -> String {
    ui.input_text(at(field)).unwrap_or_default().to_string()
}
