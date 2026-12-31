//! The dialog for files whose names are taken where they go.

use std::cell::Cell;
use std::rc::Rc;

use organza::{El, FONT_SEMIBOLD, GridCell, GridShape, NodeId, Slot, Ui, VirtualGrid, div, text};
use organza_files::local_time;
use oryn_words::{later, tr, translated};

use crate::dialog::{self, Bar, note, title};
use crate::format;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, Segments, at, line};
use crate::message::Message;
use crate::symbol::{Frame, Symbol};
use crate::system::trash;
use crate::work::{Choice, Clash, Clashes, Facts, Work};

const CHOICES: [(&str, Choice); 3] = [
    (later!("Keep both"), Choice::KeepBoth),
    (later!("Replace"), Choice::Replace),
    (later!("Skip"), Choice::Skip),
];
/// The width of the choices of a file, the height of its row, and how high the rows get.
const CHOOSE: f32 = 252.;
const ROW: f32 = 69.;
const ROWS: f32 = 300.;
const SIDE: Frame = Frame {
    width: 48.,
    height: 48.,
    folder: 48.,
    radius: 6.,
};
/// How much is left of the file that a choice does away with.
const GONE: f32 = 0.45;

/// The nodes for one of two files.
#[derive(Default)]
struct Side {
    whole: Slot,
    symbol: Symbol,
    name: Slot,
    facts: Slot,
    newer: Slot,
}

struct Row {
    /// Which file the row shows. A row that scrolls out of view shows another.
    index: Rc<Cell<usize>>,
    coming: Side,
    there: Side,
    choices: Segments,
}

pub(crate) struct ClashDialog {
    kit: Kit,
    pub node: NodeId,
    clashes: Clashes,
    /// What happens to each of the files.
    choices: Vec<Choice>,
    /// Today on the user's clock.
    now: i64,
    all: Segments,
    rows: VirtualGrid<Row>,
    bar: Bar,
}

impl ClashDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, clashes: Clashes, now: i64) -> ClashDialog {
        let (all, body, bar) = (Segments::new(3), Slot::default(), Bar::default());
        let (taken, count) = (clashes.files.len(), clashes.count);
        let head = match (taken, count) {
            (1, _) => tr!("1 item is already in {place}", place = clashes.to),
            _ => tr!(
                "{taken} of {count} item is already in {place}",
                "{taken} of {count} items are already in {place}",
                count = count,
                taken = format::number(taken),
                place = clashes.to,
            ),
        };
        let hint = match count - taken {
            0 => tr!("Choose what happens to each one.").into(),
            free if clashes.moves => tr!(
                "Choose what happens to each one. The other one will move as usual.",
                "Choose what happens to each one. The other {count} move as usual.",
                count = free,
            ),
            free => tr!(
                "Choose what happens to each one. The other one will copy as usual.",
                "Choose what happens to each one. The other {count} copy as usual.",
                count = free,
            ),
        };
        let choices = CHOICES.map(|(_, choice)| Message::Choose { row: None, choice });
        let head = div()
            .flex_shrink_0()
            .flex_row()
            .items_end()
            .gap(20.)
            .px(24.)
            .pt(22.)
            .pb(16.)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap(4.)
                    .child(title(&head))
                    .child(line(hint).text_color(kit.colors.muted)),
            )
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .gap(12.)
                    .child(text(tr!("For all")).text_color(kit.colors.muted))
                    .child(all.el(kit, tr!("For all files"), choices)),
            );
        let half = |words: String| div().flex_1().min_w_0().child(note(kit, &words));
        let columns = div()
            .h(30.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(16.)
            .pl(24.)
            // The rows end before the scroll bar, which is 8 wide.
            .pr(32.)
            .child(half(tr!("Coming from {place}", place = clashes.from)))
            .child(half(tr!("Already in {place}", place = clashes.to)))
            .child(div().w(CHOOSE).flex_shrink_0());
        let height = (ROW * taken as f32).min(ROWS);
        let content = div().flex_col().child(head).child(columns).child(
            kit.widgets
                .scroll_area(div().slot(&body).relative())
                .h(height)
                .min_h_0(),
        );
        let label = tr!("Files with the same name");
        let node = dialog::open(ui, kit, label, (960., None), content, &bar);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(24., 0., 0.));
        let mut dialog = ClashDialog {
            kit: kit.clone(),
            node,
            choices: vec![Choice::default(); taken],
            clashes,
            now,
            all,
            rows,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    /// Chooses for the file in `row`, or for all of them.
    pub fn choose(&mut self, ui: &mut Ui, row: Option<usize>, choice: Choice) {
        match row {
            Some(row) => {
                if let Some(chosen) = self.choices.get_mut(row) {
                    *chosen = choice;
                }
            }
            None => self.choices.fill(choice),
        }
        self.show(ui);
    }

    fn show(&mut self, ui: &mut Ui) {
        self.rows.set_count(self.choices.len());
        let same = |choice| self.choices.iter().all(|&chosen| chosen == choice);
        let words = CHOICES.map(|(label, choice)| (translated(label).into(), same(choice)));
        self.all.show(ui, &self.kit, words);
        let skipped = self.choices.iter().filter(|c| **c == Choice::Skip).count();
        let go = match self.clashes.count - skipped {
            0 => tr!("Skip all").into(),
            count if self.clashes.moves => {
                tr!("Move {count} item", "Move {count} items", count = count)
            }
            count => tr!("Copy {count} item", "Copy {count} items", count = count),
        };
        let note = if self.choices.contains(&Choice::Replace) {
            tr!("What is replaced goes to the {trash}.", trash = trash())
        } else {
            tr!("Keep both adds a number to the new name.").into()
        };
        self.bar.show(ui, &self.kit, &go, true, &note, false);
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        let (kit, now) = (&self.kit, self.now);
        let (files, choices) = (&self.clashes.files, &self.choices);
        self.rows.update(ui, &mut |_| row(kit), &mut |ui, cell| {
            if let (Some(clash), Some(&choice)) = (files.get(cell.index), choices.get(cell.index)) {
                fill(ui, cell, kit, clash, choice, now);
            }
        });
    }

    pub fn work(&self) -> Work {
        Work::Settle(Some(self.choices.clone()))
    }
}

impl Side {
    fn el(&self, kit: &Kit) -> El {
        let facts = div()
            .flex_row()
            .gap(6.)
            .text_size(SMALL)
            .child(line("").slot(&self.facts).text_color(kit.colors.dim))
            .child(
                text("")
                    .slot(&self.newer)
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .font_weight(FONT_SEMIBOLD)
                    .text_color(kit.colors.good),
            );
        let words = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .child(line("").slot(&self.name).font_weight(FONT_SEMIBOLD))
            .child(facts);
        div()
            .slot(&self.whole)
            .flex_1()
            .min_w_0()
            .flex_row()
            .items_center()
            .gap(12.)
            .child(self.symbol.el(kit, SIDE))
            .child(words)
    }

    fn show(&self, ui: &mut Ui, name: &str, facts: Facts, newer: bool, gone: bool, now: i64) {
        self.symbol.show(ui, &kind(name, facts.folder), None);
        ui.set_text(at(&self.name), name);
        let mut words = format::date(local_time(facts.modified), now);
        if !facts.folder {
            words = format!("{words}, {}", format::size(facts.size));
        }
        ui.set_text(at(&self.facts), &words);
        ui.set_text(at(&self.newer), if newer { tr!("Newer") } else { "" });
        ui.set_opacity(at(&self.whole), if gone { GONE } else { 1. });
    }
}

fn row(kit: &Kit) -> (El, Row) {
    let row = Row {
        index: Rc::default(),
        coming: Side::default(),
        there: Side::default(),
        choices: Segments::new(3),
    };
    let choices = CHOICES.map(|(_, choice)| Message::Choose {
        row: Some(row.index.clone()),
        choice,
    });
    let el = div()
        .flex_row()
        .items_center()
        .gap(16.)
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(row.coming.el(kit))
        .child(row.there.el(kit))
        .child(
            div()
                .w(CHOOSE)
                .flex_shrink_0()
                .flex_row()
                .justify_end()
                .child(row.choices.el(kit, tr!("What to do"), choices)),
        );
    (el, row)
}

fn fill(ui: &mut Ui, cell: &GridCell<Row>, kit: &Kit, clash: &Clash, choice: Choice, now: i64) {
    let row = &cell.state;
    row.index.set(cell.index);
    let (coming, there) = (clash.coming, clash.there);
    let newer = coming.modified > there.modified;
    let older = coming.modified < there.modified;
    let name = clash.name.as_str();
    let skipped = choice == Choice::Skip;
    row.coming.show(ui, name, coming, newer, skipped, now);
    let replaced = choice == Choice::Replace;
    row.there.show(ui, name, there, older, replaced, now);
    let words = CHOICES.map(|(label, c)| (translated(label).into(), c == choice));
    row.choices.show(ui, kit, words);
    ui.set_access(cell.node, |a| a.label = Some(name.into()));
}
