use std::borrow::Cow;

use organza::style::Display;
use organza::{AccessValue, Color, El, FONT_SEMIBOLD, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::folder::Open;
use crate::format;
use crate::header::Look;
use crate::icons::Glyph;
use crate::kit::{Kit, announce, announcer, at, line, show};
use crate::message::Message;
use crate::results::Results;
use crate::settings::Removal;
use crate::system::trash;
use crate::window::selected_folder;

const BRANCH: f32 = 220.;

#[derive(Clone, Copy, Default)]
pub(crate) struct Offers {
    pub undo: bool,
    pub stop: bool,
    pub pause: bool,
    pub works: bool,
    pub go_on: bool,
    pub again: bool,
    pub troubles: bool,
    /// Wait no more for a server.
    pub give_up: bool,
}

pub(crate) struct Status {
    kit: Kit,
    root: Slot,
    words: Slot,
    actions: Slot,
    open: Slot,
    more: Slot,
    troubles: Slot,
    changes: Slot,
    show: Slot,
    trash: Slot,
    delete: Slot,
    undo: Slot,
    stop: Slot,
    pause: Slot,
    works: Slot,
    go_on: Slot,
    again: Slot,
    stop_search: Slot,
    branch: Slot,
    branch_word: Slot,
    terminal: Slot,
    terminal_word: Slot,
    give_up: Slot,
    update: Slot,
    update_word: Slot,
    spoken: Slot,
}

impl Status {
    pub fn new(kit: Kit) -> Status {
        Status {
            kit,
            root: Slot::default(),
            words: Slot::default(),
            actions: Slot::default(),
            open: Slot::default(),
            more: Slot::default(),
            troubles: Slot::default(),
            changes: Slot::default(),
            show: Slot::default(),
            trash: Slot::default(),
            delete: Slot::default(),
            undo: Slot::default(),
            stop: Slot::default(),
            pause: Slot::default(),
            works: Slot::default(),
            go_on: Slot::default(),
            again: Slot::default(),
            stop_search: Slot::default(),
            branch: Slot::default(),
            branch_word: Slot::default(),
            terminal: Slot::default(),
            terminal_word: Slot::default(),
            give_up: Slot::default(),
            update: Slot::default(),
            update_word: Slot::default(),
            spoken: Slot::default(),
        }
    }

    pub fn offer_trash(&self, ui: &mut Ui, removal: Removal) {
        let trashes = removal != Removal::ForGood;
        show(ui, at(&self.trash), Display::Flex, trashes);
        show(ui, at(&self.delete), Display::Flex, !trashes);
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let offer = |label, message, slot| {
            kit.text_button(label, "", message)
                .slot(slot)
                .text_color(kit.colors.accent)
                .font_weight(FONT_SEMIBOLD)
                .hidden()
        };
        let actions = div()
            .slot(&self.actions)
            .role(Role::Group)
            .access_label(tr!("Selected files"))
            .flex_row()
            .flex_shrink_0()
            .gap(2.)
            .child(
                kit.text_button(tr!("Open"), "", Message::Open)
                    .slot(&self.open),
            )
            .child(
                kit.text_button(tr!("Show in Folder"), "", Message::ShowInFolder)
                    .slot(&self.show)
                    .hidden(),
            )
            .child(
                div().slot(&self.changes).child(
                    div()
                        .slot(&self.more)
                        .flex_row()
                        .gap(2.)
                        .child(kit.text_button(tr!("Rename"), "F2", Message::Rename))
                        .child(
                            kit.text_button(trash(), "F8", Message::Trash)
                                .slot(&self.trash),
                        )
                        .child(
                            kit.text_button(tr!("Delete"), "F8", Message::Trash)
                                .slot(&self.delete)
                                .hidden(),
                        ),
                ),
            )
            .child(
                kit.text_button(tr!("Clear"), "", Message::ClearSelection)
                    .text_color(kit.colors.muted),
            )
            .hidden();
        let update = kit
            .control("", Message::Update)
            .slot(&self.update)
            .h(28.)
            .px(10.)
            .text_color(kit.colors.accent)
            .font_weight(FONT_SEMIBOLD)
            .child(text("").slot(&self.update_word).whitespace_nowrap())
            .hidden();
        let terminal = kit
            .control(tr!("Terminal"), Message::ToggleTerminal)
            .slot(&self.terminal)
            .h(28.)
            .px(8.)
            .gap(7.)
            .child(kit.icon(Glyph::Terminal, 16.))
            .child(
                text(tr!("Terminal"))
                    .slot(&self.terminal_word)
                    .whitespace_nowrap(),
            )
            .hidden();
        let branch = div()
            .slot(&self.branch)
            .role(Role::Text)
            .flex_row()
            .items_center()
            .min_w_0()
            .max_w(BRANCH)
            .gap(6.)
            .px(8.)
            .text_color(kit.colors.muted)
            .child(kit.icon(Glyph::Branch, 14.).flex_shrink_0())
            .child(
                text("")
                    .slot(&self.branch_word)
                    .truncate_middle()
                    .min_w_0()
                    .access_hidden(),
            )
            .hidden();
        div()
            .slot(&self.root)
            .h(if kit.is_islands() { 34. } else { 44. })
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(2.)
            .pl(20.)
            .pr(12.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(announcer(&self.spoken).access_hidden())
            .child(line("").slot(&self.words).flex_1().tabular_numbers())
            .child(offer(
                tr!("Show all"),
                Message::ShowTroubles,
                &self.troubles,
            ))
            .child(offer(tr!("Try again"), Message::TryAgain, &self.again))
            .child(offer(tr!("Undo"), Message::UndoThis, &self.undo))
            .child(offer(tr!("Show all"), Message::ShowWorks, &self.works))
            .child(offer(tr!("Pause"), Message::Pause(true), &self.pause))
            .child(offer(tr!("Continue"), Message::Pause(false), &self.go_on))
            .child(offer(tr!("Stop"), Message::Stop, &self.stop))
            .child(offer(
                tr!("Stop search"),
                Message::StopSearch,
                &self.stop_search,
            ))
            .child(offer(tr!("Cancel"), Message::GiveUp, &self.give_up))
            .child(actions)
            .child(branch)
            .child(terminal)
            .child(update)
    }

    pub fn dress(&self, ui: &mut Ui, look: Look) {
        let line = match look {
            Look::Plain if !self.kit.is_islands() => self.kit.colors.line,
            _ => Color::TRANSPARENT,
        };
        ui.set_paint(at(&self.root), |p| p.border_color = line);
    }

    pub fn fit(&self, ui: &mut Ui, wide: bool) {
        show(ui, at(&self.more), Display::Flex, wide);
        show(ui, at(&self.terminal_word), Display::Block, wide);
    }

    pub fn offer_terminal(&self, ui: &mut Ui, offered: bool, on: bool) {
        let colors = &self.kit.colors;
        let button = at(&self.terminal);
        show(ui, button, Display::Flex, offered);
        ui.set_access(button, |a| a.value = AccessValue::Toggled(on));
        ui.set_paint(button, |p| {
            p.bg = if on { colors.field } else { Color::TRANSPARENT };
            p.text_color = Some(if on { colors.text } else { colors.muted });
        });
    }

    pub fn offer_update(&self, ui: &mut Ui, word: Option<&str>) {
        if let Some(word) = word {
            ui.set_text(at(&self.update_word), word);
            ui.set_access(at(&self.update), |a| a.label = Some(word.into()));
        }
        show(ui, at(&self.update), Display::Flex, word.is_some());
    }

    pub fn speak(&self, ui: &mut Ui, words: &str) {
        ui.set_access(at(&self.spoken), |a| a.hidden = false);
        announce(ui, &self.spoken, words);
    }

    pub fn show(&self, ui: &mut Ui, open: &Open, says: Option<(Cow<str>, Offers)>) {
        let (all, count, size) = (
            open.order.len(),
            open.selection.count(),
            open.selected_size(),
        );
        let selected = || {
            tr!(
                "{some} of {all} selected",
                some = format::number(count),
                all = format::number(all),
            )
        };
        let words = match &says {
            Some((words, _)) => words.to_string(),
            None if !open.is_here() => String::new(),
            None => {
                let words = match (count, size) {
                    (0, _) if open.left_out > 0 => tr!(
                        "{items}, and {count} left out, as Oryn cannot use the names",
                        items = format::items(all),
                        count = format::number(open.left_out),
                    ),
                    (0, _) => format::items(all),
                    (_, 0) => selected(),
                    _ => format!("{}, {}", selected(), format::size(size)),
                };
                let results = open.results.as_ref();
                results.map_or(words.clone(), |results| results.says(&words))
            }
        };
        ui.set_text(at(&self.words), &words);
        let results = open.is_results();
        let loud = says.is_some() || count > 0 || results;
        let colors = &self.kit.colors;
        ui.set_text_color(
            at(&self.words),
            if loud { colors.text } else { colors.muted },
        );
        show(ui, at(&self.actions), Display::Flex, count > 0);
        let far = open.is_far();
        let opens = !far || selected_folder(open).is_some();
        show(ui, at(&self.open), Display::Flex, opens);
        let changes = !far && open.archive.is_none();
        show(ui, at(&self.changes), Display::Flex, changes);
        show(ui, at(&self.show), Display::Flex, results && count == 1);
        let searches = open.results.as_ref().is_some_and(Results::is_searching);
        show(ui, at(&self.stop_search), Display::Flex, searches);
        if let Some(git) = &open.git {
            ui.set_text(at(&self.branch_word), &git.head.words());
            ui.set_access(at(&self.branch), |a| a.label = Some(git.head.says()));
        }
        show(ui, at(&self.branch), Display::Flex, open.git.is_some());
        let offers = says.map_or(Offers::default(), |(_, offers)| offers);
        for (slot, offered) in [
            (&self.troubles, offers.troubles),
            (&self.undo, offers.undo),
            (&self.stop, offers.stop),
            (&self.pause, offers.pause),
            (&self.works, offers.works),
            (&self.go_on, offers.go_on),
            (&self.again, offers.again),
            (&self.give_up, offers.give_up),
        ] {
            show(ui, at(slot), Display::Flex, offered);
        }
    }
}
