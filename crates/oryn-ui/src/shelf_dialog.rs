use std::collections::HashMap;
use std::path::{Path, PathBuf};

use organza::{Color, El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, button, title};
use crate::folder::Place;
use crate::format;
use crate::icons::Glyph;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, at, enable, line};
use crate::message::Message;
use crate::shelf::Shelf;
use crate::symbol::{Frame, Symbol};
use crate::utility::{Finding, Job, Press, Row, Then, Utility};
use crate::work::{Selected, Work};

const WIDTH: f32 = 700.;
const ROW: f32 = 46.;
const ROWS: f32 = 8. * ROW;
const SYMBOL: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 3.,
};

struct Item {
    path: PathBuf,
    there: Option<bool>,
}

#[derive(Default)]
struct Cells {
    index: Row,
    press: Slot,
    symbol: Symbol,
    name: Slot,
    place: Slot,
    locate: Slot,
    discard: Slot,
}

pub(crate) struct ShelfDialog {
    kit: Kit,
    node: NodeId,
    shelf: Shelf,
    /// What the folder to put them into is called and where it is, or why there is none.
    to: Result<(String, PathBuf), &'static str>,
    items: Vec<Item>,
    looked: bool,
    summary: Slot,
    clear: Slot,
    rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl ShelfDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        shelf: Shelf,
        to: Result<(String, PathBuf), &'static str>,
    ) -> (ShelfDialog, Job) {
        let [summary, clear, body] = <[Slot; 3]>::default();
        let moves = Message::InUtility(Press::Bring);
        let bar = Bar::with(tr!("Move here"), moves);
        let head = div()
            .flex_row()
            .items_center()
            .gap(12.)
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(tr!("Shelf")))
            .child(
                text("")
                    .slot(&summary)
                    .role(Role::Status)
                    .text_color(kit.colors.muted),
            )
            .child(div().flex_1())
            .child(
                button(
                    kit,
                    tr!("Clear the shelf"),
                    Message::InUtility(Press::Empty),
                )
                .slot(&clear),
            );
        let content = div().flex_col().child(head).child(
            kit.widgets
                .scroll_area(div().slot(&body).relative())
                .h(ROWS)
                .min_h_0(),
        );
        let node = dialog::open(ui, kit, tr!("Shelf"), (WIDTH, None), content, &bar);
        bar.call_cancel(ui, tr!("Close"));
        let items = shelf.items();
        let job = Job::LookFor(items.clone());
        let mut dialog = ShelfDialog {
            kit: kit.clone(),
            node,
            shelf,
            to,
            items: unseen(items),
            looked: false,
            summary,
            clear,
            rows: VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(10., 0., 0.)),
            bar,
        };
        dialog.fill(ui);
        dialog.bar.focus(ui);
        (dialog, job)
    }

    fn there(&self) -> Vec<PathBuf> {
        let there = self.items.iter().filter(|item| item.there.is_some());
        there.map(|item| item.path.clone()).collect()
    }

    fn fill(&mut self, ui: &mut Ui) {
        self.rows.set_count(self.items.len());
        let (all, there) = (self.items.len(), self.there().len());
        let summary = match all {
            0 => tr!("Nothing is here").into(),
            _ => format::items(all),
        };
        ui.set_text(at(&self.summary), &summary);
        enable(ui, at(&self.clear), all > 0);
        let note = match &self.to {
            _ if all == 0 => tr!("Put files here with Add to the shelf in their menu").into(),
            Err(why) => (*why).into(),
            Ok(_) if !self.looked => String::new(),
            Ok((label, _)) => tr!("They go to “{folder}”", folder = label),
        };
        let can = there > 0 && self.to.is_ok();
        self.bar
            .show(ui, &self.kit, tr!("Copy here"), can, &note, false);
        self.bar.offer_other(ui, can);
    }

    fn bring(&self, moves: bool) -> Then {
        let files = self.there();
        let Ok((_, to)) = &self.to else {
            return Then::Stay;
        };
        if files.is_empty() {
            return Then::Stay;
        }
        if moves {
            self.shelf.let_go(&files, to);
        }
        let to = Place::At(to.as_path().into());
        Then::Close(Some(Work::Put { files, to, moves }))
    }
}

fn unseen(files: Vec<PathBuf>) -> Vec<Item> {
    let item = |path| Item { path, there: None };
    files.into_iter().map(item).collect()
}

fn show_in_folder(path: &Path) -> Option<Then> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(Then::Show {
        folder: path.parent()?.into(),
        name: Some(name),
    })
}

impl Utility for ShelfDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        if let Finding::LookedFor(there) = finding {
            let there: HashMap<PathBuf, Option<bool>> = there.into_iter().collect();
            for item in &mut self.items {
                item.there = there.get(&item.path).copied().flatten();
            }
            self.looked = true;
            self.fill(ui);
            self.bar.focus(ui);
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Open(row) => {
                let Some(Item { path, there }) = self.items.get(row.get()) else {
                    return Then::Stay;
                };
                let folder = path.parent().unwrap_or(path);
                let name = path.file_name().unwrap_or_default();
                return match there {
                    Some(true) => Then::Show {
                        folder: path.clone(),
                        name: None,
                    },
                    Some(false) => Then::Close(Some(Work::Open(Selected {
                        folder: folder.into(),
                        names: vec![name.to_string_lossy().into()],
                    }))),
                    None => Then::Stay,
                };
            }
            Press::Locate(row) => {
                let item = self.items.get(row.get());
                let then = item.and_then(|item| show_in_folder(&item.path));
                return then.unwrap_or(Then::Stay);
            }
            Press::Discard(row) if row.get() < self.items.len() => {
                let item = self.items.remove(row.get());
                self.shelf.remove(&item.path);
            }
            Press::Empty => {
                self.items.clear();
                self.shelf.clear();
            }
            Press::Confirm => return self.bring(false),
            Press::Bring => return self.bring(true),
            _ => return Then::Stay,
        }
        self.fill(ui);
        self.bar.focus(ui);
        Then::Stay
    }

    fn renew(&mut self, ui: &mut Ui) -> Then {
        let files = self.shelf.items();
        if self.items.iter().map(|item| &item.path).eq(&files) {
            return Then::Stay;
        }
        self.items = unseen(files.clone());
        self.looked = false;
        self.fill(ui);
        self.bar.focus(ui);
        Then::Run(Job::LookFor(files))
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, items, looked) = (&self.kit, &self.items, self.looked);
        self.rows.update(ui, &mut |_| cells(kit), &mut |ui, cell| {
            if let Some(item) = items.get(cell.index) {
                cell.state.index.set(cell.index);
                cell.state
                    .show(ui, kit, item, looked && item.there.is_none());
            }
        });
    }
}

impl Cells {
    fn show(&self, ui: &mut Ui, kit: &Kit, item: &Item, gone: bool) {
        let path = &item.path;
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = name.to_string_lossy();
        let place = path.parent().unwrap_or(path).to_string_lossy();
        let below = match gone {
            true => tr!("No longer in {folder}", folder = place),
            false => place.into_owned(),
        };
        let colors = &kit.colors;
        self.symbol
            .show(ui, kit, &kind(&name, item.there == Some(true)), None);
        ui.set_text(at(&self.name), &name);
        ui.set_text(at(&self.place), &below);
        let color = if gone { colors.danger } else { colors.dim };
        ui.set_text_color(at(&self.place), color);
        ui.set_access(at(&self.press), |a| {
            a.label = Some(name.to_string());
            a.help = Some(below.clone());
        });
        let labels = [
            (&self.locate, tr!("Show {name} in its folder", name = name)),
            (&self.discard, tr!("Take {name} off the shelf", name = name)),
        ];
        for (slot, words) in labels {
            ui.set_access(at(slot), |a| a.label = Some(words.clone()));
        }
    }
}

fn cells(kit: &Kit) -> (El, Cells) {
    let cells = Cells::default();
    let send = |press: fn(Row) -> Press| Message::InUtility(press(cells.index.clone()));
    let names = div()
        .flex_1()
        .min_w_0()
        .flex_col()
        .child(line("").slot(&cells.name).access_hidden())
        .child(line("").slot(&cells.place).text_size(SMALL).access_hidden());
    let press = kit
        .control("", send(Press::Open))
        .slot(&cells.press)
        .flex_1()
        .min_w_0()
        .h_full()
        .gap(12.)
        .hover_bg(Color::TRANSPARENT)
        .child(cells.symbol.el(kit, SYMBOL))
        .child(names);
    let icon = |glyph, press, slot| kit.icon_button(glyph, 15., "", send(press)).slot(slot);
    let el = div()
        .flex_row()
        .items_center()
        .gap(4.)
        .px(12.)
        .rounded(8.)
        .hover_bg(kit.colors.hover)
        .child(press)
        .child(icon(Glyph::Folder, Press::Locate, &cells.locate))
        .child(icon(Glyph::Close, Press::Discard, &cells.discard));
    (el, cells)
}
