use std::path::PathBuf;

use organza::style::{Dimension, Display};
use organza::{El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::format;
use crate::icons::Glyph;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, at, enable, line, show};
use crate::message::Message;
use crate::symbol::{Frame, Symbol};
use crate::utility::{Finding, Job, Portion, Press, Row, Space, Then, Utility};

const WIDTH: f32 = 760.;
const ROW: f32 = 46.;
const ROWS: f32 = 9. * ROW;
const SYMBOL: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 3.,
};

struct Cells {
    index: Row,
    symbol: Symbol,
    name: Slot,
    note: Slot,
    share: Slot,
    size: Slot,
    percent: Slot,
}

pub(crate) struct SpaceDialog {
    kit: Kit,
    node: NodeId,
    start: PathBuf,
    folder: PathBuf,
    space: Space,
    up: Slot,
    place: Slot,
    summary: Slot,
    empty: Slot,
    rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl SpaceDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, folder: PathBuf) -> (SpaceDialog, Job) {
        let [up, place, summary, body, empty] = <[Slot; 5]>::default();
        let bar = Bar::default();
        let back = Message::InUtility(Press::Leave);
        let way = div()
            .flex_row()
            .items_center()
            .gap(6.)
            .child(
                kit.icon_button(Glyph::Back, 15., tr!("Back"), back)
                    .slot(&up),
            )
            .child(line("").slot(&place).flex_1());
        let words = tr!("Disk space");
        let head = div()
            .flex_shrink_0()
            .flex_col()
            .gap(4.)
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(words))
            .child(way)
            .child(
                text("")
                    .slot(&summary)
                    .role(Role::Status)
                    .text_color(kit.colors.muted),
            );
        let nothing = text(tr!("This folder is empty"))
            .slot(&empty)
            .px(22.)
            .py(14.)
            .text_color(kit.colors.muted)
            .hidden();
        let list = div().slot(&body).relative().child(nothing);
        let list = kit.widgets.scroll_area(list).h(ROWS).min_h_0();
        let content = div().flex_col().child(head).child(list);
        let node = dialog::open(ui, kit, words, (WIDTH, None), content, &bar);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(12., 0., 0.));
        let mut dialog = SpaceDialog {
            kit: kit.clone(),
            node,
            start: folder.clone(),
            folder: PathBuf::new(),
            space: Space::default(),
            up,
            place,
            summary,
            empty,
            rows,
            bar,
        };
        let job = dialog.enter(ui, folder);
        (dialog, job)
    }

    fn enter(&mut self, ui: &mut Ui, folder: PathBuf) -> Job {
        self.space = Space::default();
        self.rows.set_count(0);
        let below = folder != self.start;
        enable(ui, at(&self.up), below);
        ui.set_text(at(&self.place), &folder.to_string_lossy());
        ui.set_text(at(&self.summary), tr!("Looking"));
        show(ui, at(&self.empty), Display::Block, false);
        self.bar.offer_cancel(ui, below);
        self.folder = folder.clone();
        self.show_bar(ui, "");
        Job::Weigh(folder)
    }

    fn show_bar(&self, ui: &mut Ui, trouble: &str) {
        let go = match self.folder == self.start {
            true => tr!("Close"),
            false => tr!("Open this folder"),
        };
        let bad = !trouble.is_empty();
        self.bar.show(ui, &self.kit, go, true, trouble, bad);
        self.bar.focus(ui);
    }

    fn take(&mut self, ui: &mut Ui, space: Space) {
        let whole = space.whole;
        let mut words = tr!(
            "{size} in {count} file",
            "{size} in {count} files",
            count = whole.files as usize,
            size = whole.words(),
        );
        if let Some(disk) = space.disk {
            words += ". ";
            words += &tr!(
                "{free} of {total} on the disk are free",
                free = format::size(disk.free),
                total = format::size(disk.total),
            );
        }
        if whole.partial {
            words += ". ";
            words += tr!("Not all of it could be read");
        }
        ui.set_text(at(&self.summary), &words);
        let empty = space.portions.is_empty();
        show(ui, at(&self.empty), Display::Block, empty);
        self.rows.set_count(space.portions.len());
        self.space = space;
    }
}

impl Utility for SpaceDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Seen(count) => {
                let words = tr!(
                    "Looking at {count} file",
                    "Looking at {count} files",
                    count = count,
                );
                ui.set_text(at(&self.summary), &words);
            }
            Finding::Space(space) => self.take(ui, space),
            Finding::Failed(why) => {
                ui.set_text(at(&self.summary), "");
                self.show_bar(ui, &why);
            }
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Enter(row) => {
                let Some(portion) = self.space.portions.get(row.get()) else {
                    return Then::Stay;
                };
                if portion.folder {
                    let folder = self.folder.join(&portion.name);
                    return Then::Run(self.enter(ui, folder));
                }
                Then::Show {
                    folder: self.folder.clone(),
                    name: Some(portion.name.to_string_lossy().into()),
                }
            }
            Press::Leave if self.folder != self.start => match self.folder.parent() {
                Some(above) => Then::Run(self.enter(ui, above.into())),
                None => Then::Stay,
            },
            Press::Confirm if self.folder == self.start => Then::Close(None),
            Press::Confirm => Then::Show {
                folder: self.folder.clone(),
                name: None,
            },
            _ => Then::Stay,
        }
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, space) = (&self.kit, &self.space);
        self.rows.update(ui, &mut |_| cells(kit), &mut |ui, cell| {
            let Some(portion) = space.portions.get(cell.index) else {
                return;
            };
            let row = &cell.state;
            row.index.set(cell.index);
            let name = portion.name.to_string_lossy();
            let (share, percent) = share(portion.weight.bytes, space.whole.bytes);
            let note = note(portion);
            row.symbol
                .show(ui, &self.kit, &kind(&name, portion.folder), None);
            ui.set_text(at(&row.name), &name);
            ui.set_text(at(&row.note), &note);
            ui.set_text(at(&row.size), &portion.weight.words());
            ui.set_text(at(&row.percent), &percent);
            ui.set_style(at(&row.share), |s| {
                s.size.width = Dimension::Percent(share);
            });
            let help = format!("{}, {percent}. {note}", portion.weight.words());
            ui.set_access(cell.node, |a| {
                (a.label, a.help) = (Some(name.into()), Some(help));
            });
        });
    }
}

fn share(bytes: u64, whole: u64) -> (f32, String) {
    let share = bytes as f64 / whole.max(1) as f64;
    let words = match share * 100. {
        percent if percent > 0. && percent < 1. => "<1%".into(),
        percent => format!("{percent:.0}%"),
    };
    (share.min(1.) as f32, words)
}

fn note(portion: &Portion) -> String {
    let weight = &portion.weight;
    if !portion.folder {
        return tr!("File").into();
    }
    if weight.elsewhere && weight.files == 0 && weight.folders == 0 {
        return tr!("Has another disk, which is not counted").into();
    }
    let files = tr!(
        "{count} file",
        "{count} files",
        count = weight.files as usize
    );
    match (weight.partial, weight.elsewhere) {
        (true, _) => tr!("{files}, not all could be read", files = files),
        (_, true) => tr!("{files}, without another disk in it", files = files),
        _ => files,
    }
}

fn cells(kit: &Kit) -> (El, Cells) {
    let cells = Cells {
        index: Row::default(),
        symbol: Symbol::default(),
        name: Slot::default(),
        note: Slot::default(),
        share: Slot::default(),
        size: Slot::default(),
        percent: Slot::default(),
    };
    let enter = Message::InUtility(Press::Enter(cells.index.clone()));
    let names = div()
        .flex_1()
        .min_w_0()
        .flex_col()
        .child(line("").slot(&cells.name))
        .child(
            line("")
                .slot(&cells.note)
                .text_size(SMALL)
                .text_color(kit.colors.dim),
        );
    let share = div()
        .w(170.)
        .h(8.)
        .flex_shrink_0()
        .rounded(4.)
        .overflow_hidden()
        .bg(kit.colors.line)
        .child(
            div()
                .slot(&cells.share)
                .h(8.)
                .rounded(4.)
                .bg(kit.colors.fill),
        );
    let fact = |slot: &Slot, width| {
        let words = text("").slot(slot).whitespace_nowrap();
        let fact = div().w(width).flex_shrink_0().flex_row().justify_end();
        fact.child(words)
    };
    let el = kit
        .control("", enter)
        .gap(12.)
        .px(10.)
        .child(cells.symbol.el(kit, SYMBOL))
        .child(names)
        .child(share)
        .child(fact(&cells.size, 76.))
        .child(fact(&cells.percent, 44.).text_color(kit.colors.muted));
    (el, cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_never_more_than_all_and_a_small_one_is_no_nothing() {
        for (bytes, whole, right) in [
            (0, 0, (0., "0%")),
            (0, 10, (0., "0%")),
            (1, 1000, (0.001, "<1%")),
            (5, 10, (0.5, "50%")),
            (20, 10, (1., "200%")),
        ] {
            let (width, words) = share(bytes, whole);
            assert_eq!((width, &words[..]), right);
        }
    }
}
