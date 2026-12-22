//! The row at the bottom: what is in the folder, and what can be done with
//! the files that are selected.

use organza::taffy::style::Display;
use organza::{El, Role, Slot, Ui, div};

use crate::folder::Open;
use crate::format;
use crate::icons::Glyph;
use crate::kit::{Kit, at, line, show};
use crate::message::Message;

pub(crate) struct Status {
    kit: Kit,
    words: Slot,
    actions: Slot,
    /// The actions that a narrow window leaves to the menu of the files.
    more: Slot,
    /// Open, as it is for a folder and as it is for what does not open yet.
    open: [Slot; 2],
}

impl Status {
    pub fn new(kit: Kit) -> Status {
        Status {
            kit,
            words: Slot::default(),
            actions: Slot::default(),
            more: Slot::default(),
            open: Default::default(),
        }
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let actions = div()
            .slot(&self.actions)
            .role(Role::Group)
            .access_label("Selected files")
            .flex_row()
            .flex_shrink_0()
            .gap(2.)
            .child(
                kit.text_button("Open", "", Some(Message::Open))
                    .slot(&self.open[0]),
            )
            .child(kit.text_button("Open", "", None).slot(&self.open[1]))
            .child(
                div()
                    .slot(&self.more)
                    .flex_row()
                    .gap(2.)
                    .child(kit.text_button("Quick View", "F3", None))
                    .child(kit.text_button("Rename", "F2", None))
                    .child(kit.text_button("Compress", "", None))
                    .child(kit.text_button("Trash", "F8", None)),
            )
            .child(
                kit.text_button("Clear", "", Some(Message::ClearSelection))
                    .text_color(kit.colors.muted),
            )
            .hidden();
        div()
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
            .child(actions)
            .child(
                div()
                    .px(6.)
                    .flex_shrink_0()
                    .child(div().w(1.).h(18.).bg(kit.colors.line)),
            )
            .child(kit.icon_button(Glyph::Commands, 16., "All commands", None))
            .child(kit.icon_button(Glyph::Terminal, 16., "Terminal", None))
    }

    /// Leaves out what a narrow window has no room for.
    pub fn fit(&self, ui: &mut Ui, wide: bool) {
        show(ui, at(&self.more), Display::Flex, wide);
    }

    /// Shows what is selected, or how many files there are. `trouble` comes
    /// first: it says why a folder did not open.
    pub fn show(&self, ui: &mut Ui, open: &Open, trouble: Option<&str>) {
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
        let words = match trouble {
            Some(trouble) => trouble.into(),
            None if !open.is_here() => String::new(),
            None if count == 0 => format::items(all),
            None if size == 0 => selected(),
            None => format!("{}, {}", selected(), format::size(size)),
        };
        ui.set_text(at(&self.words), &words);
        let loud = trouble.is_some() || count > 0;
        let colors = &self.kit.colors;
        ui.set_text_color(
            at(&self.words),
            if loud { colors.text } else { colors.muted },
        );
        show(ui, at(&self.actions), Display::Flex, count > 0);
        let single = open.selection.single();
        let folder = single.is_some_and(|i| open.entries.get(i as usize).folder);
        show(ui, at(&self.open[0]), Display::Flex, folder);
        show(ui, at(&self.open[1]), Display::Flex, !folder);
    }
}
