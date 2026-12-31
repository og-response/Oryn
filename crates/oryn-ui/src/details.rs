//! The panel on the right: a preview of the selected file and its facts.

use organza::style::Display;
use organza::{El, FONT_SEMIBOLD, Fit, ImageFill, Role, Slot, Ui, div, text};
use oryn_words::{later, tr, translated};

use crate::folder::Open;
use crate::format;
use crate::kind::{Kind, kind};
use crate::kit::{Kit, at, show};
use crate::pictures::Pictures;
use crate::symbol::{Frame, Symbol};

pub(crate) const WIDTH: f32 = 268.;
const PAD: f32 = 20.;
/// The box of the preview: square, and lower for a picture.
const INNER: f32 = WIDTH - 2. * PAD - 1.;
pub(crate) const PICTURE: (f32, f32) = (INNER, (INNER * 2. / 3.) as i32 as f32);
/// The space around a symbol in the box.
const MARGIN: f32 = 26.;
const FACTS: [&str; 3] = [later!("Size"), later!("Modified"), later!("Where")];

pub(crate) struct Details {
    kit: Kit,
    root: Slot,
    one: Slot,
    symbol_box: Slot,
    symbol: Symbol,
    picture: Slot,
    title: Slot,
    words: Slot,
    facts: [Slot; 3],
    /// The two lines shown when it is not one file.
    other: [Slot; 2],
}

impl Details {
    pub fn new(kit: Kit) -> Details {
        Details {
            kit,
            root: Slot::default(),
            one: Slot::default(),
            symbol_box: Slot::default(),
            symbol: Symbol::default(),
            picture: Slot::default(),
            title: Slot::default(),
            words: Slot::default(),
            facts: Default::default(),
            other: Default::default(),
        }
    }

    pub fn el(&self) -> El {
        let (kit, colors) = (&self.kit, &self.kit.colors);
        let side = INNER - 2. * MARGIN;
        let frame = Frame {
            width: side,
            height: side,
            folder: side,
            radius: 8.,
        };
        let symbol = div()
            .slot(&self.symbol_box)
            .size(INNER)
            .p(MARGIN)
            .rounded(12.)
            .bg(colors.field)
            .child(self.symbol.el(kit, frame));
        let picture = div()
            .slot(&self.picture)
            .w(PICTURE.0)
            .h(PICTURE.1)
            .rounded(12.)
            .hidden();
        let facts = FACTS.iter().zip(&self.facts).map(|(label, slot)| {
            div()
                .flex_row()
                .gap(10.)
                .child(
                    text(translated(label))
                        .w(76.)
                        .flex_shrink_0()
                        .text_color(colors.dim),
                )
                .child(text("").slot(slot).flex_1().min_w_0())
        });
        let one = div()
            .slot(&self.one)
            .flex_col()
            .gap(16.)
            .child(symbol)
            .child(picture)
            .child(
                div()
                    .flex_col()
                    .child(
                        text("")
                            .slot(&self.title)
                            .role(Role::Heading)
                            .text_size(15.)
                            .line_height(20.)
                            .font_weight(FONT_SEMIBOLD),
                    )
                    .child(text("").slot(&self.words).text_color(colors.muted)),
            )
            .child(div().flex_col().gap(7.).children(facts))
            .hidden();
        let [count, note] = &self.other;
        div()
            .slot(&self.root)
            .role(Role::Group)
            .access_label(tr!("Details"))
            .w(WIDTH)
            .flex_shrink_0()
            .overflow_y_scroll()
            .flex_col()
            .p(PAD)
            .border_l(1.)
            .border_color(colors.line)
            .child(one)
            .child(
                text("")
                    .slot(count)
                    .text_size(15.)
                    .line_height(20.)
                    .font_weight(FONT_SEMIBOLD),
            )
            .child(text("").slot(note).text_color(colors.muted))
    }

    pub fn show(&self, ui: &mut Ui, visible: bool) {
        show(ui, at(&self.root), Display::Flex, visible);
    }

    /// Shows what is selected.
    pub fn select(&self, ui: &mut Ui, open: &Open, pictures: &Pictures) {
        let count = open.selection.count();
        let single = open.selection.single();
        show(ui, at(&self.one), Display::Flex, single.is_some());
        let [title, note] = &self.other;
        show(ui, at(title), Display::Block, count > 1);
        let size = open.selected_size();
        show(
            ui,
            at(note),
            Display::Block,
            count == 0 || count > 1 && size > 0,
        );
        if let Some(entry) = single {
            self.describe(ui, open, entry);
            self.show_picture(ui, pictures, entry);
        } else if count > 1 {
            let selected = tr!(
                "{count} item selected",
                "{count} items selected",
                count = count
            );
            ui.set_text(at(title), &selected);
            ui.set_text(at(note), &tr!("{size} in total", size = format::size(size)));
        } else {
            ui.set_text(
                at(note),
                tr!("Select a file to see its preview, size and dates."),
            );
        }
    }

    fn describe(&self, ui: &mut Ui, open: &Open, entry: u32) {
        let file = open.entries.get(entry as usize);
        let kind = kind(file.name, file.folder);
        self.symbol.show(ui, &kind, None);
        ui.set_text(at(&self.title), file.name);
        let words = match &kind {
            Kind::Folder => tr!("Folder"),
            Kind::Document { words, .. } => words,
        };
        ui.set_text(at(&self.words), words);
        let facts = [
            open.size(entry),
            format::modified(file.modified, open.now),
            open.place(entry),
        ];
        for (slot, fact) in self.facts.iter().zip(facts) {
            ui.set_text(at(slot), &fact);
        }
    }

    /// Shows the picture of `entry` when there is one, and its symbol until then.
    pub fn show_picture(&self, ui: &mut Ui, pictures: &Pictures, entry: u32) {
        let image = pictures.get(entry);
        let fill = image.map(|id| ImageFill {
            id,
            fit: Fit::Cover,
            hole: None,
        });
        ui.set_paint(at(&self.picture), |p| p.image = fill);
        show(ui, at(&self.picture), Display::Block, image.is_some());
        show(ui, at(&self.symbol_box), Display::Block, image.is_none());
    }
}
