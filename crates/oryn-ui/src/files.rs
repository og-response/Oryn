//! The file area: the files of a folder as a list or as a grid. Only the tiles
//! near the view are nodes, and a tile that leaves it is used for the next file.

use std::cell::Cell as StdCell;
use std::ops::Range;
use std::rc::Rc;

use organza::taffy::prelude::{Dimension, LengthPercentageAuto};
use organza::taffy::style::Display;
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, NodeId, PointerButton, Role, Size, Slot, Ui, div, text,
};

use crate::folder::Open;
use crate::format;
use crate::kind::{cut, kind};
use crate::kit::{Kit, SMALL, at, line, show};
use crate::message::{Message, Step};
use crate::order::SortKey;
use crate::pictures::Pictures;
use crate::symbol::{Frame, Symbol};
use crate::tiles::Tiles;
use crate::view::{Mode, View};

/// The widths of the date and the size in the list, and the gap before each.
const DATE: f32 = 160.;
const SIZE: f32 = 76.;
const GAP: f32 = 14.;
const COLUMNS: [(&str, SortKey); 3] = [
    ("Name", SortKey::Name),
    ("Modified", SortKey::Modified),
    ("Size", SortKey::Size),
];

pub(crate) struct Files {
    kit: Kit,
    header: Slot,
    titles: [Slot; 3],
    /// What the tiles lie in. Its parent scrolls.
    body: Slot,
    empty: Slot,
    empty_title: Slot,
    empty_hint: Slot,
    cells: Vec<Cell>,
    tiles: Tiles,
    /// The size of the view that `tiles` was made for.
    view: Size,
    /// Whether the mouse pressed a tile and the click of its release is still to come.
    pressed: Rc<StdCell<bool>>,
    /// The tiles that are nodes.
    range: Range<usize>,
    /// What has to be done at the next [`Files::settle`] whatever the scroll is.
    due: Due,
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Due {
    Nothing,
    /// The files or their order changed.
    Fill,
    /// The tiles look different.
    Build,
}

/// The node of one tile and what it shows.
struct Cell {
    node: NodeId,
    /// The tile it stands at, and the entry there.
    at: Option<(usize, u32)>,
    on: bool,
    symbol: Symbol,
    head: Slot,
    tail: Slot,
    /// The date and the size, in the list.
    facts: Option<[Slot; 2]>,
}

impl Files {
    pub fn new(kit: Kit) -> Files {
        Files {
            kit,
            header: Slot::default(),
            titles: Default::default(),
            body: Slot::default(),
            empty: Slot::default(),
            empty_title: Slot::default(),
            empty_hint: Slot::default(),
            cells: Vec::new(),
            tiles: Tiles::list(0., 0.),
            view: Size::default(),
            pressed: Rc::default(),
            range: 0..0,
            due: Due::Build,
        }
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let titles =
            COLUMNS
                .iter()
                .zip(&self.titles)
                .enumerate()
                .map(|(i, (&(label, key), slot))| {
                    let el = kit
                        .control(label, Some(Message::Sort(key)))
                        .hover_bg(Color::TRANSPARENT)
                        .h(24.)
                        .child(text(label).slot(slot).whitespace_nowrap());
                    match i {
                        0 => div().flex_1().min_w_0().flex_row().child(el),
                        1 => div().w(DATE).flex_shrink_0().flex_row().child(el),
                        _ => div()
                            .w(SIZE)
                            .flex_shrink_0()
                            .flex_row()
                            .justify_end()
                            .child(el),
                    }
                });
        let header = div()
            .slot(&self.header)
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap(GAP)
            .h(32.)
            .pl(20.)
            // The rows end before the scroll bar, which is 8 wide.
            .pr(28.)
            .text_size(SMALL)
            .children(titles);
        let empty = div()
            .slot(&self.empty)
            .absolute()
            .left(0.)
            .right(0.)
            .top(72.)
            .flex_col()
            .items_center()
            .gap(4.)
            .text_color(kit.colors.muted)
            .child(
                text("")
                    .slot(&self.empty_title)
                    .font_weight(FONT_SEMIBOLD)
                    .text_color(kit.colors.text),
            )
            .child(text("").slot(&self.empty_hint))
            .hidden();
        let (inbox, pressed) = (kit.inbox.clone(), self.pressed.clone());
        let body = div()
            .slot(&self.body)
            .relative()
            .role(Role::Group)
            .access_label("Files")
            .focusable()
            .child(empty)
            .on_press(move |ui, _, press| {
                let mine = matches!(
                    press.button,
                    PointerButton::Primary | PointerButton::Secondary
                );
                if mine {
                    pressed.set(press.button == PointerButton::Primary);
                    inbox.send(ui, Message::Press(press));
                }
                mine
            });
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_col()
            .child(header)
            .child(kit.widgets.scroll_area(body).flex_1().min_h_0())
    }

    /// The files or their order changed.
    pub fn refill(&mut self) {
        self.due = Due::Fill;
    }

    /// The view changed: other tiles, or another sort.
    pub fn restyle(&mut self, ui: &mut Ui, view: &View) {
        self.due = Due::Build;
        self.show_titles(ui, view);
    }

    /// Shows by which column the files are sorted.
    pub fn show_titles(&self, ui: &mut Ui, view: &View) {
        show(ui, at(&self.header), Display::Flex, view.mode == Mode::List);
        for (&(label, key), slot) in COLUMNS.iter().zip(&self.titles) {
            let on = view.sort.key == key;
            let label = if on {
                format!("{label} {}", view.sort.arrow())
            } else {
                label.into()
            };
            ui.set_text(at(slot), &label);
            ui.set_text_color(
                at(slot),
                if on {
                    self.kit.colors.text
                } else {
                    self.kit.colors.dim
                },
            );
        }
    }

    /// The node that scrolls.
    fn scroller(&self, ui: &Ui) -> Option<NodeId> {
        ui.parent(at(&self.body))
    }

    pub fn focus(&self, ui: &mut Ui) {
        ui.focus(at(&self.body));
    }

    /// How far the files are scrolled.
    pub fn offset(&self, ui: &Ui) -> f32 {
        self.scroller(ui).and_then(|s| ui.scroll_y(s)).unwrap_or(0.)
    }

    /// Scrolls to `offset`, once the files of the folder are in place.
    pub fn scroll_to(&mut self, ui: &mut Ui, open: &Open, view: &View, offset: f32) {
        self.lay_out(ui, open, view);
        if let Some(scroller) = self.scroller(ui) {
            ui.layout();
            ui.scroll_to(scroller, offset);
        }
    }

    /// Scrolls as little as shows the tile at `index` whole.
    pub fn reveal(&mut self, ui: &mut Ui, open: &Open, view: &View, index: usize) {
        self.lay_out(ui, open, view);
        let offset = self.tiles.reveal(index, self.offset(ui), self.view.h);
        self.scroll_to(ui, open, view, offset);
    }

    /// The tile under a press.
    pub fn tile_at(&self, local: organza::Point, count: usize) -> Option<usize> {
        self.tiles.at(local).filter(|&i| i < count)
    }

    /// The tile that `node` shows.
    pub fn tile_of(&self, node: NodeId) -> Option<usize> {
        self.cells
            .iter()
            .find(|c| c.node == node)?
            .at
            .map(|(index, _)| index)
    }

    /// The tile that is `step` away from the tile at `from`.
    pub fn stepped(&self, from: Option<usize>, step: Step, count: usize) -> Option<usize> {
        let last = count.checked_sub(1)?;
        let Some(from) = from else {
            return Some(if matches!(step, Step::Up | Step::Last | Step::PageUp) {
                last
            } else {
                0
            });
        };
        let columns = self.tiles.columns;
        let page = (self.tiles.capacity(self.view.h).saturating_sub(2 * columns)).max(columns);
        let to = match step {
            Step::Left | Step::Right if columns == 1 => return None,
            Step::Left => from.checked_sub(1)?,
            Step::Right => from + 1,
            Step::Up => from.checked_sub(columns)?,
            // From above a last row that is not full, down goes to its end.
            Step::Down if from + columns > last && from / columns < last / columns => last,
            Step::Down => from + columns,
            Step::PageUp => from.saturating_sub(page),
            Step::PageDown => (from + page).min(last),
            Step::First => 0,
            Step::Last => last,
        };
        (to <= last).then_some(to)
    }

    /// Works the tiles out for the size the view has now.
    fn lay_out(&mut self, ui: &mut Ui, open: &Open, view: &View) {
        ui.layout();
        let Some(size) = self.scroller(ui).and_then(|s| ui.layout_size(s)) else {
            return;
        };
        if size == self.view && self.due == Due::Nothing {
            return;
        }
        let count = open.order.len();
        let tiles = match view.mode {
            Mode::List => Tiles::list(size.w, view.row.sizes().0),
            Mode::Grid => Tiles::grid(
                size.w,
                view.icon + 18.,
                12. + thumb(view.icon).height + 9. + 18. + 10.,
            ),
        };
        if self.due == Due::Build {
            for cell in self.cells.drain(..) {
                ui.remove(cell.node);
            }
        }
        if self.due == Due::Build || tiles != self.tiles {
            self.cells.iter_mut().for_each(|c| c.at = None);
            self.due = Due::Fill;
        }
        (self.tiles, self.view) = (tiles, size);
        // The body fills the view, so a press below the last file is one on the folder.
        let height = tiles.height(count).max(size.h);
        ui.set_style(at(&self.body), |s| {
            s.size.height = Dimension::length(height)
        });
        let wanted = tiles.capacity(size.h).min(count);
        while self.cells.len() < wanted {
            let cell = Cell::mount(ui, &self.kit, at(&self.body), view, self.pressed.clone());
            self.cells.extend(cell);
        }
        for cell in self.cells.drain(wanted..) {
            ui.remove(cell.node);
        }
        self.show_empty(ui, open);
    }

    fn show_empty(&self, ui: &mut Ui, open: &Open) {
        let empty = open.is_here() && open.order.is_empty();
        show(ui, at(&self.empty), Display::Flex, empty);
        if empty {
            let (title, hint) = if open.filter.is_empty() {
                ("This folder is empty".into(), "")
            } else {
                (
                    format!("Nothing here matches “{}”", open.filter),
                    "Press Escape to clear the search.",
                )
            };
            ui.set_text(at(&self.empty_title), &title);
            ui.set_text(at(&self.empty_hint), hint);
        }
    }

    /// Brings the tiles in line with the scroll, the size of the view and the
    /// files. Does nothing when none of them changed, so it runs in every frame.
    /// Returns whether other files are in view.
    pub fn settle(&mut self, ui: &mut Ui, open: &Open, view: &View, pictures: &Pictures) -> bool {
        self.lay_out(ui, open, view);
        let count = open.order.len();
        let range = self.tiles.near(self.offset(ui), self.view.h, count);
        if range == self.range && self.due == Due::Nothing {
            return false;
        }
        let pool = self.cells.len();
        for index in range.clone() {
            let entry = open.order[index];
            let cell = &mut self.cells[index % pool];
            if cell.at == Some((index, entry)) && self.due == Due::Nothing {
                continue;
            }
            if cell.at.is_none_or(|(i, _)| i != index) {
                cell.place(ui, &self.tiles, index);
            }
            cell.at = Some((index, entry));
            cell.fill(ui, open, entry, pictures);
            cell.mark(ui, &self.kit, open.selection.contains(entry));
        }
        (self.range, self.due) = (range, Due::Nothing);
        true
    }

    /// The entries that are nodes now.
    pub fn near<'a>(&self, open: &'a Open) -> &'a [u32] {
        open.order.get(self.range.clone()).unwrap_or_default()
    }

    /// Shows what is selected on the tiles whose state changed.
    pub fn mark(&mut self, ui: &mut Ui, open: &Open) {
        for cell in &mut self.cells {
            if let Some((_, entry)) = cell.at {
                cell.mark(ui, &self.kit, open.selection.contains(entry));
            }
        }
        let cursor = open
            .selection
            .cursor
            .map(|i| open.entries.get(i as usize).name.to_string());
        ui.set_access(at(&self.body), |a| {
            a.value = cursor.map_or(AccessValue::None, AccessValue::Text);
        });
    }

    /// Shows the picture of `entry`, which has just come.
    pub fn show_picture(&self, ui: &mut Ui, open: &Open, entry: u32, pictures: &Pictures) {
        if let Some(cell) = self
            .cells
            .iter()
            .find(|c| c.at.is_some_and(|(_, e)| e == entry))
        {
            let file = open.entries.get(entry as usize);
            cell.symbol
                .show(ui, &kind(file.name, file.folder), pictures.get(entry));
        }
    }
}

/// The box of a symbol in the grid, for a picture `size` wide.
pub(crate) fn thumb(size: f32) -> Frame {
    Frame {
        width: size,
        height: (size * 0.68).round(),
        folder: (size * 0.72).round(),
        radius: 8.,
    }
}

impl Cell {
    fn mount(
        ui: &mut Ui,
        kit: &Kit,
        body: NodeId,
        view: &View,
        pressed: Rc<StdCell<bool>>,
    ) -> Option<Cell> {
        let (symbol, head, tail) = (Symbol::default(), Slot::default(), Slot::default());
        let name = div()
            .flex_row()
            .min_w_0()
            .child(line("").slot(&head))
            .child(text("").slot(&tail).whitespace_nowrap().flex_shrink_0());
        let tile = div()
            .role(Role::Button)
            .absolute()
            .rounded(if view.mode == Mode::List { 6. } else { 12. })
            .hover_bg(kit.colors.hover);
        let facts = (view.mode == Mode::List).then(<[Slot; 2]>::default);
        let el = match &facts {
            Some([date, size]) => {
                let side = view.row.sizes().1;
                let frame = Frame {
                    width: side,
                    height: side,
                    folder: side,
                    radius: 4.,
                };
                tile.flex_row()
                    .items_center()
                    .gap(GAP)
                    .px(12.)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex_row()
                            .items_center()
                            .gap(10.)
                            .child(symbol.el(kit, frame))
                            .child(name),
                    )
                    .child(
                        line("")
                            .slot(date)
                            .w(DATE)
                            .flex_shrink_0()
                            .text_color(kit.colors.muted),
                    )
                    .child(
                        line("")
                            .slot(size)
                            .w(SIZE)
                            .flex_shrink_0()
                            .text_right()
                            .tabular_numbers()
                            .text_color(kit.colors.muted),
                    )
            }
            None => tile
                .flex_col()
                .items_center()
                .gap(9.)
                .pt(12.)
                .px(8.)
                .child(symbol.el(kit, thumb(view.icon)))
                .child(name.style(|s| s.max_size.width = LengthPercentageAuto::percent(1.))),
        };
        // The body hears a mouse at its press. A click without one is a screen reader.
        let inbox = kit.inbox.clone();
        let el = el.on_click(move |ui, id| {
            if !pressed.replace(false) {
                inbox.send(ui, Message::PressTile(id));
            }
        });
        let node = ui.append(body, el)?;
        Some(Cell {
            node,
            at: None,
            on: false,
            symbol,
            head,
            tail,
            facts,
        })
    }

    fn place(&self, ui: &mut Ui, tiles: &Tiles, index: usize) {
        let origin = tiles.origin(index);
        ui.set_style(self.node, |s| {
            s.inset.left = LengthPercentageAuto::length(origin.x);
            s.inset.top = LengthPercentageAuto::length(origin.y);
            s.size = organza::taffy::Size {
                width: Dimension::length(tiles.tile.w),
                height: Dimension::length(tiles.tile.h),
            };
        });
    }

    fn fill(&self, ui: &mut Ui, open: &Open, entry: u32, pictures: &Pictures) {
        let file = open.entries.get(entry as usize);
        self.symbol
            .show(ui, &kind(file.name, file.folder), pictures.get(entry));
        let (head, tail) = file.name.split_at(cut(file.name, file.folder));
        ui.set_text(at(&self.head), head);
        ui.set_text(at(&self.tail), tail);
        if let Some([date, size]) = &self.facts {
            ui.set_text(at(date), &format::date(file.modified, open.now));
            let bytes = if file.folder { 0 } else { file.size };
            ui.set_text(at(size), &format::size(bytes));
        }
        ui.set_access(self.node, |a| a.label = Some(file.name.into()));
    }

    fn mark(&mut self, ui: &mut Ui, kit: &Kit, on: bool) {
        if self.on == on {
            return;
        }
        self.on = on;
        let selected = kit.colors.selected;
        ui.set_bg(self.node, if on { selected } else { Color::TRANSPARENT });
        ui.set_hover(self.node, |h| {
            h.bg = Some(if on { selected } else { kit.colors.hover })
        });
        ui.set_access(self.node, |a| a.value = AccessValue::Toggled(on));
    }
}
