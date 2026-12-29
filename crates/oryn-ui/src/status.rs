//! The row at the bottom: what is in the folder, and what can be done with
//! the files that are selected.

use organza::style::Display;
use organza::{Color, El, FONT_SEMIBOLD, Role, Slot, Ui, div, text};

use crate::folder::Open;
use crate::format;
use crate::header::Look;
use crate::icons::Glyph;
use crate::kit::{Kit, at, line, show};
use crate::message::Message;
use crate::system::TRASH;

/// What can be done about the last thing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Offer {
    Undo,
    Stop,
}

pub(crate) struct Status {
    kit: Kit,
    root: Slot,
    words: Slot,
    actions: Slot,
    /// The actions that a narrow window leaves to the menu of the files.
    more: Slot,
    undo: Slot,
    stop: Slot,
    update: Slot,
    update_word: Slot,
}

impl Status {
    pub fn new(kit: Kit) -> Status {
        Status {
            kit,
            root: Slot::default(),
            words: Slot::default(),
            actions: Slot::default(),
            more: Slot::default(),
            undo: Slot::default(),
            stop: Slot::default(),
            update: Slot::default(),
            update_word: Slot::default(),
        }
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let offer = |label, message, slot| {
            kit.text_button(label, "", Some(message))
                .slot(slot)
                .text_color(kit.colors.accent)
                .font_weight(FONT_SEMIBOLD)
                .hidden()
        };
        let actions = div()
            .slot(&self.actions)
            .role(Role::Group)
            .access_label("Selected files")
            .flex_row()
            .flex_shrink_0()
            .gap(2.)
            .child(kit.text_button("Open", "", Some(Message::Open)))
            .child(
                div()
                    .slot(&self.more)
                    .flex_row()
                    .gap(2.)
                    .child(kit.text_button("Quick View", "F3", None))
                    .child(kit.text_button("Rename", "F2", Some(Message::Rename)))
                    .child(kit.text_button("Compress", "", None))
                    .child(kit.text_button(TRASH, "F8", Some(Message::Trash))),
            )
            .child(
                kit.text_button("Clear", "", Some(Message::ClearSelection))
                    .text_color(kit.colors.muted),
            )
            .hidden();
        let update = kit
            .control("", Some(Message::Update))
            .slot(&self.update)
            .h(28.)
            .px(10.)
            .text_color(kit.colors.accent)
            .font_weight(FONT_SEMIBOLD)
            .child(text("").slot(&self.update_word).whitespace_nowrap())
            .hidden();
        div()
            .slot(&self.root)
            .h(44.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(2.)
            .pl(20.)
            .pr(12.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(line("").slot(&self.words).flex_1().tabular_numbers())
            .child(offer("Undo", Message::UndoThis, &self.undo))
            .child(offer("Stop", Message::Stop, &self.stop))
            .child(actions)
            .child(update)
            .child(
                div()
                    .px(6.)
                    .flex_shrink_0()
                    .child(div().w(1.).h(18.).bg(kit.colors.line)),
            )
            .child(kit.icon_button(Glyph::Commands, 16., "All commands", None))
            .child(kit.icon_button(Glyph::Terminal, 16., "Terminal", None))
    }

    /// Goes with the look of the top, where the capsules have no lines around them.
    pub fn dress(&self, ui: &mut Ui, look: Look) {
        let line = match look {
            Look::Plain => self.kit.colors.line,
            Look::Capsules => Color::TRANSPARENT,
        };
        ui.set_paint(at(&self.root), |p| p.border_color = line);
    }

    /// Leaves out what a narrow window has no room for.
    pub fn fit(&self, ui: &mut Ui, wide: bool) {
        show(ui, at(&self.more), Display::Flex, wide);
    }

    /// Shows the button for the update of Oryn with this word on it, or none.
    pub fn offer_update(&self, ui: &mut Ui, word: Option<&str>) {
        if let Some(word) = word {
            ui.set_text(at(&self.update_word), word);
            ui.set_access(at(&self.update), |a| a.label = Some(word.into()));
        }
        show(ui, at(&self.update), Display::Flex, word.is_some());
    }

    /// Shows what is selected, or how many files there are. What there is to
    /// say comes first: why a folder did not open, or how the work goes.
    pub fn show(&self, ui: &mut Ui, open: &Open, says: Option<(&str, Option<Offer>)>) {
        let (all, count, size) = (
            open.order.len(),
            open.selection.count(),
            open.selection.size(),
        );
        let selected = || {
            format!(
                "{} of {} selected",
                format::number(count),
                format::number(all)
            )
        };
        let words = match says {
            Some((words, _)) => words.into(),
            None if !open.is_here() => String::new(),
            None if count == 0 => format::items(all),
            None if size == 0 => selected(),
            None => format!("{}, {}", selected(), format::size(size)),
        };
        ui.set_text(at(&self.words), &words);
        let loud = says.is_some() || count > 0;
        let colors = &self.kit.colors;
        ui.set_text_color(
            at(&self.words),
            if loud { colors.text } else { colors.muted },
        );
        show(ui, at(&self.actions), Display::Flex, count > 0);
        let offered = says.and_then(|(_, offer)| offer);
        for (slot, offer) in [(&self.undo, Offer::Undo), (&self.stop, Offer::Stop)] {
            show(ui, at(slot), Display::Flex, offered == Some(offer));
        }
    }
}
