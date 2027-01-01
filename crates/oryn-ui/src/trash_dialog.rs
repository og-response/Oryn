use organza::style::Display;
use organza::{El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use organza_files::local_time;
use oryn_words::tr;

use crate::dialog::{self, Bar, button, title};
use crate::format;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, Tick, Ticked, at, enable, line, show};
use crate::message::Message;
use crate::symbol::{Frame, Symbol};
use crate::system::{MAC, trash};
use crate::utility::{Finding, Job, Press, Row, Then, Thrown, Utility};
use crate::work::Work;

const WIDTH: f32 = 760.;
const ROW: f32 = 46.;
const ROWS: f32 = 9. * ROW;
const SYMBOL: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 3.,
};

struct Item {
    thrown: Thrown,
    ticked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    Ticked,
    All,
}

#[derive(Default)]
struct Cells {
    index: Row,
    tick: Tick,
    symbol: Symbol,
    name: Slot,
    place: Slot,
    size: Slot,
}

pub(crate) struct TrashDialog {
    kit: Kit,
    node: NodeId,
    now: i64,
    items: Vec<Item>,
    ended: bool,
    asks: Option<Asks>,
    summary: Slot,
    unseen: Slot,
    tools: Slot,
    all: Tick,
    purge: Slot,
    empty: Slot,
    rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl TrashDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, now: i64) -> (TrashDialog, Job) {
        let [summary, unseen, tools, purge, empty, body] = <[Slot; 6]>::default();
        let (all, bar) = (Tick::default(), Bar::default());
        let send = Message::InUtility;
        let words = match MAC {
            true => tr!(
                "macOS shows only what Oryn put here. Full Disk Access for Oryn in System Settings shows the rest"
            ),
            false => tr!("The system does not let Oryn see all that is here"),
        };
        let row = div()
            .slot(&tools)
            .flex_row()
            .items_center()
            .gap(10.)
            .pt(8.)
            .child(all.el(kit, tr!("Tick all"), send(Press::TickAll)))
            .child(div().flex_1())
            .child(button(kit, tr!("Delete permanently…"), send(Press::Purge)).slot(&purge))
            .child(
                button(
                    kit,
                    &tr!("Empty the {trash}…", trash = trash()),
                    send(Press::Empty),
                )
                .slot(&empty),
            )
            .hidden();
        let head = div()
            .flex_shrink_0()
            .flex_col()
            .gap(4.)
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(trash()))
            .child(
                text("")
                    .slot(&summary)
                    .role(Role::Status)
                    .text_color(kit.colors.muted),
            )
            .child(
                text(words)
                    .slot(&unseen)
                    .text_size(SMALL)
                    .text_color(kit.colors.dim)
                    .hidden(),
            )
            .child(row);
        let content = div().flex_col().child(head).child(
            kit.widgets
                .scroll_area(div().slot(&body).relative())
                .h(ROWS)
                .min_h_0(),
        );
        let node = dialog::open(ui, kit, trash(), (WIDTH, None), content, &bar);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(22., 0., 0.));
        let mut dialog = TrashDialog {
            kit: kit.clone(),
            node,
            now,
            items: Vec::new(),
            ended: false,
            asks: None,
            summary,
            unseen,
            tools,
            all,
            purge,
            empty,
            rows,
            bar,
        };
        dialog.say(ui, tr!("Looking"));
        dialog.fill(ui, "", false);
        (dialog, Job::ListTrash)
    }

    fn say(&self, ui: &mut Ui, words: &str) {
        ui.set_text(at(&self.summary), words);
    }

    fn end(&mut self, ui: &mut Ui) {
        self.ended = true;
        let files = self.items.iter().filter(|item| !item.thrown.folder);
        let size: u64 = files.map(|item| item.thrown.size).sum();
        let count = format::items(self.items.len());
        let words = match self.items.is_empty() {
            true => tr!("Nothing is here").into(),
            false => tr!(
                "{items}, the files take {size}",
                items = count,
                size = format::size(size)
            ),
        };
        self.say(ui, &words);
        show(ui, at(&self.tools), Display::Flex, !self.items.is_empty());
        self.fill(ui, "", false);
        if self.asks.is_none() {
            self.bar.focus(ui);
        }
    }

    fn ticked(&self) -> impl Iterator<Item = &Thrown> {
        let ticked = self.items.iter().filter(|item| item.ticked);
        ticked.map(|item| &item.thrown)
    }

    fn fill(&mut self, ui: &mut Ui, trouble: &str, bad: bool) {
        self.rows.set_count(self.items.len());
        let kit = &self.kit;
        let count = self.ticked().count();
        let lost = self.ticked().filter(|item| item.place.is_none()).count();
        self.all.show(
            ui,
            kit,
            match count {
                0 => Ticked::No,
                _ if count == self.items.len() => Ticked::Yes,
                _ => Ticked::Partly,
            },
        );
        enable(ui, at(&self.purge), count > 0 && self.asks.is_none());
        enable(ui, at(&self.empty), self.asks.is_none());
        if let Some(asks) = self.asks {
            let count = match asks {
                Asks::Ticked => count,
                Asks::All => self.items.len(),
            };
            let note = tr!(
                "Delete {count} item permanently? Nothing brings it back",
                "Delete {count} items permanently? Nothing brings them back",
                count = count,
            );
            self.bar.warn(ui);
            return self.bar.show(ui, kit, tr!("Delete"), true, &note, true);
        }
        self.bar.calm(ui, kit);
        if self.ended && self.items.is_empty() {
            self.bar.offer_cancel(ui, false);
            return self.bar.show(ui, kit, tr!("Close"), true, trouble, bad);
        }
        let note = match (trouble, count, lost) {
            ("", 0, _) if self.ended => tr!("Tick what you want to put back").into(),
            ("", _, 1..) => tr!(
                "{count} item stays here, as its old place is unknown",
                "{count} items stay here, as their old places are unknown",
                count = lost,
            ),
            _ => String::from(trouble),
        };
        let words = match count - lost {
            0 => tr!("Restore").into(),
            back => tr!(
                "Restore {count} item",
                "Restore {count} items",
                count = back
            ),
        };
        self.bar.show(ui, kit, &words, count > lost, &note, bad);
    }

    fn ask(&mut self, ui: &mut Ui, asks: Asks) {
        self.asks = Some(asks);
        self.fill(ui, "", false);
        self.bar.focus_cancel(ui);
    }

    fn confirm(&self) -> Then {
        let all = |item: &Item| item.ticked || self.asks == Some(Asks::All);
        let items = self.items.iter().filter(|item| all(item));
        let items = items.map(|item| item.thrown.clone());
        let work = match self.asks {
            Some(_) => Work::Purge(items.collect()),
            None => Work::Restore(items.filter(|item| item.place.is_some()).collect()),
        };
        match &work {
            Work::Restore(items) if items.is_empty() => match self.items.is_empty() {
                true if self.ended => Then::Close(None),
                _ => Then::Stay,
            },
            _ => Then::Close(Some(work)),
        }
    }
}

impl Utility for TrashDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Trash { items, whole } => {
                let item = |thrown| Item {
                    thrown,
                    ticked: false,
                };
                self.items = items.into_iter().map(item).collect();
                show(ui, at(&self.unseen), Display::Block, !whole);
            }
            Finding::Done { .. } => self.end(ui),
            Finding::Failed(why) => {
                self.ended = true;
                self.say(ui, "");
                self.fill(ui, &why, true);
            }
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Tick(row) if self.asks.is_none() => {
                if let Some(item) = self.items.get_mut(row.get()) {
                    item.ticked = !item.ticked;
                }
            }
            Press::TickAll if self.asks.is_none() => {
                let on = !self.items.iter().all(|item| item.ticked);
                self.items.iter_mut().for_each(|item| item.ticked = on);
            }
            Press::Purge if self.ticked().next().is_some() => self.ask(ui, Asks::Ticked),
            Press::Empty if !self.items.is_empty() => self.ask(ui, Asks::All),
            Press::Confirm => return self.confirm(),
            _ => return Then::Stay,
        }
        self.fill(ui, "", false);
        Then::Stay
    }

    fn goes_back(&mut self, ui: &mut Ui) -> bool {
        let Some(asked) = self.asks.take() else {
            return false;
        };
        self.fill(ui, "", false);
        // Not Cancel, where one more Enter would close the dialog and lose the ticks.
        ui.focus_visible(at(match asked {
            Asks::Ticked => &self.purge,
            Asks::All => &self.empty,
        }));
        true
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, items, now) = (&self.kit, &self.items, self.now);
        self.rows.update(ui, &mut |_| cells(kit), &mut |ui, cell| {
            let Some(Item { thrown, ticked }) = items.get(cell.index) else {
                return;
            };
            let row = &cell.state;
            row.index.set(cell.index);
            row.tick.label(ui, &thrown.name);
            let ticked = if *ticked { Ticked::Yes } else { Ticked::No };
            row.tick.show(ui, kit, ticked);
            row.symbol
                .show(ui, kit, &kind(&thrown.name, thrown.folder), None);
            ui.set_text(at(&row.name), &thrown.name);
            ui.set_text(at(&row.place), &place_of(thrown, now));
            let size = match thrown.folder {
                true => thrown.inside.map(format::items).unwrap_or_default(),
                false => format::size(thrown.size),
            };
            ui.set_text(at(&row.size), &size);
            ui.set_access(cell.node, |a| a.label = Some(thrown.name.clone()));
        });
    }
}

fn place_of(thrown: &Thrown, now: i64) -> String {
    let place = thrown.place.as_deref().and_then(|place| place.parent());
    let place = place.map_or_else(
        || tr!("Unknown place").into(),
        |place| place.to_string_lossy().into_owned(),
    );
    match thrown.gone {
        ..=0 => place,
        gone => format!("{} · {place}", format::date(local_time(gone), now)),
    }
}

fn cells(kit: &Kit) -> (El, Cells) {
    let cells = Cells::default();
    let tick = Message::InUtility(Press::Tick(cells.index.clone()));
    let names = div()
        .flex_1()
        .min_w_0()
        .flex_col()
        .child(line("").slot(&cells.name))
        .child(
            line("")
                .slot(&cells.place)
                .text_size(SMALL)
                .text_color(kit.colors.dim),
        );
    let size = text("").slot(&cells.size).whitespace_nowrap();
    let el = div()
        .flex_row()
        .items_center()
        .gap(12.)
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(cells.tick.el(kit, "", tick).flex_shrink_0())
        .child(cells.symbol.el(kit, SYMBOL))
        .child(names)
        .child(size.flex_shrink_0().text_color(kit.colors.muted));
    (el, cells)
}
