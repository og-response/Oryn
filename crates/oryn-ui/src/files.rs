//! The file area: the files of a folder as a list or as a grid. Only the tiles
//! in view are nodes.

use std::cell::Cell;
use std::rc::Rc;

use organza::style::{Dimension, Display, LengthPercentage, LengthPercentageAuto};
use organza::{
    AccessValue, Color, Corners, El, FONT_SEMIBOLD, GridCell, GridShape, Key, KeyModifiers, NodeId,
    Point, PointerButton, PressEvent, Role, Slot, Ui, VirtualGrid, div, text,
};
use organza_files::SortKey;
use oryn_words::{later, tr, translated};

use crate::carry::{Goal, Grip, takes_files};
use crate::folder::Open;
use crate::format;
use crate::header::Look;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, at, line, show};
use crate::message::{Message, Step};
use crate::pictures::Pictures;
use crate::symbol::{Frame, Symbol};
use crate::tags::{Dots, Tag, Tags};
use crate::theme::HIDDEN_OPACITY;
use crate::toolbar::{PathBar, Side};
use crate::view::{FileView, Mode, sort_arrow};

/// How the file area stands in the window.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stand {
    Hidden,
    Alone,
    /// Next to another one.
    Beside {
        right: bool,
        active: bool,
    },
}

/// The widths of the date and the size in the list, and the gap before each.
/// The date is narrower beside another pane, where the names have less room.
/// The longest one, such as "30 May 2044, 00:00", is 124 wide on macOS.
const DATE: [f32; 2] = [160., 136.];
const SIZE: f32 = 76.;
/// The height of the line under a name in the grid that says where a result is.
const PLACE: f32 = 16.;
const GAP: f32 = 14.;
/// The most dots of tags in the grid, where they would take the room of the name.
const DOTS: usize = 4;
const COLUMNS: [(&str, SortKey); 3] = [
    (later!("Name"), SortKey::Name),
    (later!("Modified"), SortKey::Modified),
    (later!("Size"), SortKey::Size),
];

pub(crate) struct Files {
    kit: Kit,
    slots: Slots,
    /// The tiles. A tile that leaves the view is used for the next file.
    grid: VirtualGrid<Tile>,
    /// The fill of a selected tile, which is grey in the pane that is not active.
    selected: Color,
    /// The width of the dates.
    date: f32,
    /// Whether the files say where they are, as results of a search and the files
    /// with a tag do.
    places: bool,
    /// Whether there is room for that and for the dates.
    roomy: bool,
    /// The path above the files, when each pane has its own. It has their side.
    pub path: PathBar,
}

#[derive(Default)]
struct Slots {
    root: Slot,
    /// The line over the active one of two panes.
    edge: Slot,
    /// The box of the path, and what it stands in.
    path: Slot,
    path_row: Slot,
    /// Whether it stands beside another one, for the handlers.
    beside: Rc<Cell<bool>>,
    header: Slot,
    titles: [Slot; 3],
    /// What the title of the dates stands in.
    date: Slot,
    /// The title over the folders of the files.
    place: Slot,
    /// What the tiles lie in. Its parent scrolls.
    body: Slot,
    empty: Slot,
    empty_title: Slot,
    empty_hint: Slot,
}

/// What a tile shows.
struct Tile {
    /// Its fill, which says whether it is selected.
    fill: Color,
    /// Whether its file is one that the system hides.
    faint: bool,
    symbol: Symbol,
    icon: Slot,
    name: Slot,
    dots: Dots,
    /// Where it is, in a list of files from many folders.
    place: Option<Slot>,
    /// The date and the size, in the list.
    facts: Option<[Slot; 2]>,
}

impl Files {
    /// Puts the file area into `parent`, as its child at `index`.
    pub fn mount(ui: &mut Ui, kit: Kit, parent: NodeId, index: usize) -> Files {
        let slots = Slots::default();
        let path = PathBar::new(kit.clone(), 7.);
        ui.insert(parent, index, Files::el(&kit, &slots, &path));
        let grid = VirtualGrid::new(at(&slots.body), GridShape::rows(1.));
        Files {
            selected: kit.colors.selected,
            date: DATE[0],
            places: false,
            roomy: true,
            path,
            kit,
            slots,
            grid,
        }
    }

    fn el(kit: &Kit, slots: &Slots, path: &PathBar) -> El {
        let mut titles: Vec<El> = COLUMNS
            .iter()
            .zip(&slots.titles)
            .enumerate()
            .map(|(i, (&(label, key), slot))| {
                let label = translated(label);
                let (inbox, list) = (kit.inbox.clone(), slots.body.clone());
                let el = kit
                    .button(label, move |ui, _| {
                        inbox.send(ui, Message::Sort(key).in_pane(at(&list)));
                    })
                    .hover_bg(Color::TRANSPARENT)
                    .h(24.)
                    .child(text(label).slot(slot).whitespace_nowrap());
                match i {
                    0 => div().flex_1().min_w_0().flex_row().child(el),
                    1 => div()
                        .slot(&slots.date)
                        .w(DATE[0])
                        .flex_shrink_0()
                        .flex_row()
                        .child(el),
                    _ => div()
                        .w(SIZE)
                        .flex_shrink_0()
                        .flex_row()
                        .justify_end()
                        .child(el),
                }
            })
            .collect();
        let place = text(tr!("Where"))
            .text_color(kit.colors.dim)
            .flex_1()
            .min_w_0();
        titles.insert(1, place.slot(&slots.place).hidden());
        let header = div()
            .slot(&slots.header)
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
        let path = div()
            .slot(&slots.path)
            .h(34.)
            .flex_1()
            .min_w_0()
            .flex_row()
            .items_center()
            .px(3.)
            .border(1.)
            .child(path.el());
        let path = div()
            .slot(&slots.path_row)
            .flex_shrink_0()
            .flex_row()
            .pt(10.)
            .px(12.)
            .child(path)
            .hidden();
        let empty = div()
            .slot(&slots.empty)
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
                    .slot(&slots.empty_title)
                    .font_weight(FONT_SEMIBOLD)
                    .text_color(kit.colors.text),
            )
            .child(text("").slot(&slots.empty_hint))
            .hidden();
        let (keys, beside) = (kit.inbox.clone(), slots.beside.clone());
        let body = div()
            .slot(&slots.body)
            .relative()
            .role(Role::List)
            .access_label(tr!("Files"))
            .focusable()
            .child(empty)
            .on_key(move |ui, _, key| {
                let switches = is_plain_tab(key) && beside.get();
                if switches {
                    keys.send(ui, Message::SwitchPane);
                }
                switches
            })
            .on_press(presses(kit, Grip::default(), |_, list| (list, None)));
        let edge = div()
            .slot(&slots.edge)
            .absolute()
            .left(0.)
            .right(0.)
            .top(0.)
            .h(2.)
            .bg(kit.colors.accent)
            .hidden();
        let (inbox, list, beside) = (kit.inbox.clone(), slots.body.clone(), slots.beside.clone());
        let taker = slots.body.clone();
        // Of the path above them only its folders take files.
        let files = div()
            .flex_1()
            .min_h_0()
            .flex_col()
            .child(header)
            .child(kit.widgets.scroll_area(body).flex_1().min_h_0());
        let files = takes_files(files, &kit.inbox, move |_, _| Goal::Files {
            list: at(&taker),
            tile: None,
        });
        div()
            .slot(&slots.root)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_col()
            .border_color(kit.colors.line)
            .child(path)
            .child(files)
            .child(edge)
            // What no tile takes, as a press beside the titles.
            .on_press(move |ui, _, _| {
                if beside.get() {
                    inbox.send(ui, Message::Activate(at(&list)));
                }
                false
            })
    }

    /// Shows the file area alone or beside another one, or hides it.
    /// [`Files::mark`] and [`Files::name`] have to follow.
    pub fn stand(&mut self, ui: &mut Ui, stand: Stand) {
        let root = self.root();
        show(ui, root, Display::Flex, stand != Stand::Hidden);
        let right = matches!(stand, Stand::Beside { right: true, .. });
        ui.set_style(root, |s| {
            s.border.left = LengthPercentage::Length(if right { 1. } else { 0. });
        });
        let beside = matches!(stand, Stand::Beside { .. });
        self.slots.beside.set(beside);
        let side = beside.then_some(if right { Side::Right } else { Side::Left });
        self.path.stand(ui, side);
        self.date = DATE[usize::from(beside)];
        for date in self.dates() {
            ui.set_style(at(date), |s| s.size.width = Dimension::Length(self.date));
        }
        let active = matches!(stand, Stand::Beside { active: true, .. });
        show(ui, at(&self.slots.edge), Display::Block, active);
        self.selected = match stand {
            Stand::Beside { active: false, .. } => self.kit.colors.resting,
            _ => self.kit.colors.selected,
        };
        ui.set_access(root, |a| {
            a.role = side.map(|_| Role::Group);
            let label = side.map(|side| match (side, active) {
                (Side::Left, false) => tr!("The left pane"),
                (Side::Left, true) => tr!("The left pane, active"),
                (Side::Right, false) => tr!("The right pane"),
                (Side::Right, true) => tr!("The right pane, active"),
            });
            a.label = label.map(Into::into);
        });
    }

    /// The title of the dates and the dates that are nodes now.
    fn dates(&self) -> impl Iterator<Item = &Slot> {
        let tiles = self.grid.cells().iter();
        let dates = tiles.filter_map(|cell| Some(&cell.state.facts.as_ref()?[0]));
        dates.chain([&self.slots.date])
    }

    /// Leaves out the dates when there is no room for them beside the names and
    /// the folders.
    pub fn fit(&mut self, ui: &mut Ui, roomy: bool) {
        self.roomy = roomy;
        for date in self.dates() {
            // The title is a row with a button in it.
            let shown = if date.get() == self.slots.date.get() {
                Display::Flex
            } else {
                Display::Block
            };
            show(ui, at(date), shown, self.has_dates());
        }
    }

    fn has_dates(&self) -> bool {
        self.roomy || !self.places
    }

    /// Says of each file where it is, for files of many folders, or not.
    pub fn show_places(&mut self, ui: &mut Ui, view: &FileView, places: bool) {
        if self.places != places {
            self.places = places;
            show(ui, at(&self.slots.place), Display::Block, places);
            self.fit(ui, self.roomy);
            self.restyle(ui, view);
        }
    }

    /// Shows the path above the files, or none. Its box looks as the one at the top.
    pub fn offer_path(&mut self, ui: &mut Ui, shown: bool, look: Look) {
        show(ui, at(&self.slots.path_row), Display::Flex, shown);
        self.path.offer(ui, shown);
        self.path.round(ui, look.round(7.));
        let colors = &self.kit.colors;
        let (radius, fill, line) = match look {
            Look::Plain => (9., colors.field, colors.field),
            Look::Capsules => (17., colors.side, colors.line),
        };
        ui.set_paint(at(&self.slots.path), |p| {
            (p.radius, p.bg, p.border_color) = (Corners::all(radius), fill, line);
        });
    }

    /// Says to a screen reader what the list holds: the files of the folder
    /// `label`, which is empty before one has come.
    pub fn name(&self, ui: &mut Ui, label: &str) {
        let name = match self.path.side {
            None => tr!("Files").into(),
            Some(side) if label.is_empty() => side.of(tr!("Files")),
            Some(Side::Left) => tr!("{folder}, files on the left", folder = label),
            Some(Side::Right) => tr!("{folder}, files on the right", folder = label),
        };
        ui.set_access(self.list(), |a| a.label = Some(name));
    }

    /// The files or their order changed.
    pub fn refill(&mut self, ui: &mut Ui, open: &Open) {
        self.grid.set_count(open.order.len());
        let empty = open.is_here() && open.order.is_empty();
        show(ui, at(&self.slots.empty), Display::Flex, empty);
        if empty {
            let hint: String;
            let (title, hint) = if let Some(why) = &open.gone {
                (
                    tr!("This folder cannot be read any more").into(),
                    why.as_str(),
                )
            } else if let (Some(results), true) = (&open.results, open.entries.is_empty()) {
                (results.says_empty().into(), "")
            } else if !open.filter.is_empty() {
                (
                    tr!("Nothing here matches “{search}”", search = open.filter),
                    tr!("Press Escape to clear the search."),
                )
            } else if open.entries.is_empty() {
                let title = match open.is_folder() {
                    true => tr!("This folder is empty"),
                    false => tr!("No files have this tag"),
                };
                (title.into(), "")
            } else {
                let key = self.kit.keys.label(&Message::ToggleHidden);
                hint = match &key[..] {
                    "" => String::new(),
                    key => tr!("Press {key} to show them.", key = key),
                };
                let title = match open.is_folder() {
                    true => tr!("All files in this folder are hidden"),
                    false => tr!("All files with this tag are hidden"),
                };
                (title.into(), &hint[..])
            };
            ui.set_text(at(&self.slots.empty_title), &title);
            ui.set_text(at(&self.slots.empty_hint), hint);
        }
    }

    /// The view changed: other tiles, or another sort.
    pub fn restyle(&mut self, ui: &mut Ui, view: &FileView) {
        self.grid.clear(ui);
        self.grid.set_shape(match view.mode {
            Mode::List => GridShape::rows(view.row.sizes().0)
                .gap(1.)
                .padding(8., 0., 12.),
            Mode::Grid => {
                let place = if self.places { PLACE } else { 0. };
                let height = 12. + thumb(view.icon).height + 9. + 18. + place + 10.;
                GridShape::columns(view.icon + 18., height)
                    .gap(6.)
                    .padding(14., 14., 14.)
            }
        });
        self.show_titles(ui, view);
    }

    /// Shows by which column the files are sorted.
    pub fn show_titles(&self, ui: &mut Ui, view: &FileView) {
        show(
            ui,
            at(&self.slots.header),
            Display::Flex,
            view.mode == Mode::List,
        );
        for (&(label, key), slot) in COLUMNS.iter().zip(&self.slots.titles) {
            let on = view.sort.key == key;
            let label = if on {
                format!("{} {}", translated(label), sort_arrow(view.sort))
            } else {
                translated(label).into()
            };
            ui.set_text(at(slot), &label);
            if let Some(button) = ui.parent(at(slot)) {
                let order = if view.sort.descending {
                    tr!("Descending")
                } else {
                    tr!("Ascending")
                };
                ui.set_access(button, |a| {
                    a.value = AccessValue::Toggled(on);
                    a.help = on.then(|| order.into());
                });
            }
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

    /// The node that holds the titles and the files.
    pub fn root(&self) -> NodeId {
        at(&self.slots.root)
    }

    /// Whether the focus is on the files or on a title.
    pub fn has_focus(&self, ui: &Ui) -> bool {
        let mut up = std::iter::successors(ui.focused(), |&node| ui.parent(node));
        up.any(|node| node == self.root())
    }

    /// The node that takes the keyboard.
    pub fn list(&self) -> NodeId {
        self.grid.body()
    }

    pub fn focus(&self, ui: &mut Ui) {
        ui.focus(self.list());
    }

    /// How far the files are scrolled.
    pub fn offset(&self, ui: &Ui) -> f32 {
        self.grid.offset(ui)
    }

    pub fn scroll_to(&mut self, ui: &mut Ui, offset: f32) {
        self.grid.scroll_to(ui, offset);
    }

    /// Scrolls as little as shows the tile at `index` whole.
    pub fn reveal(&mut self, ui: &mut Ui, index: usize) {
        self.grid.reveal(ui, index);
    }

    /// How far the top of the tile at `index` is below that of the view.
    pub fn depth(&self, ui: &Ui, index: usize) -> f32 {
        self.grid.place(index).y - self.offset(ui)
    }

    /// Scrolls so that the tile at `index` is that far below it.
    pub fn sink(&mut self, ui: &mut Ui, index: usize, depth: f32) {
        self.scroll_to(ui, self.grid.place(index).y - depth);
    }

    /// The index of the tile that `node` is, or else of the one at `local`: the
    /// line between two rows of the list is the upper one's.
    pub fn tile_at(&self, node: Option<NodeId>, local: Point) -> Option<usize> {
        let Some(node) = node else {
            return self.grid.item_at(local);
        };
        let mut cells = self.grid.cells().iter();
        cells.find(|cell| cell.node == node).map(|cell| cell.index)
    }

    /// Whether a part of the tile at `index` is in view.
    pub fn shows(&self, ui: &Ui, index: usize) -> bool {
        let Some(view) = ui.parent(self.grid.body()).and_then(|view| ui.bounds(view)) else {
            return false;
        };
        let (tile, offset) = (self.grid.place(index), self.offset(ui));
        tile.bottom() > offset && tile.y < offset + view.h
    }

    /// The tile that is `step` away from the tile at `from`.
    pub fn stepped(&self, from: Option<usize>, step: Step) -> Option<usize> {
        let last = self.grid.count().checked_sub(1)?;
        let Some(from) = from else {
            return Some(if matches!(step, Step::Up | Step::Last | Step::PageUp) {
                last
            } else {
                0
            });
        };
        let columns = self.grid.columns();
        let page = self.grid.rows_in_view() * columns;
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

    /// Brings the tiles in line with the scroll, the size of the view and the
    /// files. Does next to nothing when none of them changed, so it runs in
    /// every frame. Returns whether the files in view may be others.
    pub fn settle(
        &mut self,
        ui: &mut Ui,
        open: &Open,
        view: &FileView,
        pictures: &Pictures,
        tags: &Tags,
    ) -> bool {
        let date = self.has_dates().then_some(self.date);
        let (kit, selected, places) = (&self.kit, self.selected, self.places);
        let filled = self.grid.update(
            ui,
            &mut |_| Tile::new(kit, view, date, places),
            &mut |ui, cell| {
                fill(ui, cell, kit, open, pictures);
                show_tags(ui, cell, open, tags);
                mark(ui, cell, kit, selected, open);
            },
        );
        filled || open.order.is_empty()
    }

    /// The entries that are nodes now.
    pub fn near<'a>(&self, open: &'a Open) -> &'a [u32] {
        open.order.get(self.grid.range()).unwrap_or_default()
    }

    /// Shows what is selected on the tiles whose state changed.
    pub fn mark(&mut self, ui: &mut Ui, open: &Open) {
        for cell in self.grid.cells_mut() {
            mark(ui, cell, &self.kit, self.selected, open);
        }
    }

    /// Shows other tags on the tiles.
    pub fn show_tags(&self, ui: &mut Ui, open: &Open, tags: &Tags) {
        for cell in self.grid.cells() {
            show_tags(ui, cell, open, tags);
        }
    }

    /// Shows the picture of `entry`, which has just come.
    pub fn show_picture(&self, ui: &mut Ui, open: &Open, entry: u32, pictures: &Pictures) {
        let mut cells = self.grid.cells().iter();
        if let Some(cell) = cells.find(|cell| open.order.get(cell.index) == Some(&entry)) {
            let file = open.entries.get(entry as usize);
            let kind = kind(file.name, file.folder);
            cell.state.symbol.show(ui, &kind, pictures.get(entry));
        }
    }
}

fn is_plain_tab(key: &Key) -> bool {
    key.name == "tab" && key.modifiers() == KeyModifiers::default()
}

/// The width and the height of the pictures to make for tiles whose symbols are
/// `size` wide. They grow in steps, one of which is the size a view starts
/// with, so that a drag of the slider has few of them made again.
pub(crate) fn picture(size: f32) -> (f32, f32) {
    const STEP: f32 = 28.;
    let frame = thumb((size / STEP).ceil() * STEP);
    (frame.width, frame.height)
}

/// The box of a symbol in the grid, for a picture `size` wide.
fn thumb(size: f32) -> Frame {
    Frame {
        width: size,
        height: (size * 0.68).round(),
        folder: (size * 0.72).round(),
        radius: 8.,
    }
}

impl Tile {
    /// A tile whose date is this wide, if the tile is a row and shows it.
    fn new(kit: &Kit, view: &FileView, date_width: Option<f32>, places: bool) -> (El, Tile) {
        let tile = Tile {
            fill: Color::TRANSPARENT,
            faint: false,
            symbol: Symbol::default(),
            icon: Slot::default(),
            name: Slot::default(),
            dots: Dots::default(),
            place: places.then(Slot::default),
            facts: (view.mode == Mode::List).then(Default::default),
        };
        // The start and the ending of a long name both stay in sight.
        let name = text("").slot(&tile.name).truncate_middle().min_w_0();
        let name = div()
            .flex_row()
            .items_center()
            .gap(6.)
            .min_w_0()
            .child(name.when(view.mode == Mode::Grid, El::text_center))
            .child(tile.dots.el());
        let place = tile.place.as_ref().map(|place| {
            let el = text("").slot(place).truncate_middle().min_w_0();
            el.text_color(kit.colors.muted)
        });
        let el = div()
            .role(Role::ListItem)
            .rounded(if view.mode == Mode::List { 6. } else { 12. })
            .hover_bg(kit.colors.hover);
        let el = match &tile.facts {
            Some([date, size]) => {
                let side = view.row.sizes().1;
                let frame = Frame {
                    width: side,
                    height: side,
                    folder: side,
                    radius: 4.,
                };
                el.flex_row()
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
                            .child(tile.symbol.el(kit, frame).slot(&tile.icon))
                            .child(name),
                    )
                    .children(place.map(|el| el.flex_1()))
                    .child(
                        line("")
                            .slot(date)
                            .w(date_width.unwrap_or(DATE[0]))
                            .flex_shrink_0()
                            .text_color(kit.colors.muted)
                            .when(date_width.is_none(), El::hidden),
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
            None => el
                .flex_col()
                .items_center()
                .gap(9.)
                .pt(12.)
                .px(8.)
                .child(tile.symbol.el(kit, thumb(view.icon)).slot(&tile.icon))
                .child(match place {
                    None => in_tile(name),
                    Some(place) => in_tile(div().flex_col().items_center())
                        .child(in_tile(name))
                        .child(in_tile(place).text_size(SMALL).line_height(PLACE)),
                }),
        };
        let grip = Grip::default();
        let el = grip.on(el, &kit.inbox);
        let el = takes_files(el, &kit.inbox, |ui, tile| Goal::Files {
            list: list_of(ui, tile),
            tile: Some(tile),
        });
        let el = el.on_press(presses(kit, grip, |ui, tile| {
            (list_of(ui, tile), Some(tile))
        }));
        (el, tile)
    }
}

/// The list that a tile lies in.
fn list_of(ui: &Ui, tile: NodeId) -> NodeId {
    ui.parent(tile).unwrap_or(tile)
}

/// What stands in the middle of a tile of the grid, and is no wider.
fn in_tile(el: El) -> El {
    el.text_center()
        .style(|s| s.max_size.width = LengthPercentageAuto::Percent(1.))
}

/// Sends the presses that are for the files. `place` says in which list and on
/// which tile they are, from the node that is pressed, and `grip` whether the
/// pointer holds it.
fn presses(
    kit: &Kit,
    grip: Grip,
    place: fn(&Ui, NodeId) -> (NodeId, Option<NodeId>),
) -> impl FnMut(&mut Ui, NodeId, PressEvent) -> bool + 'static {
    let inbox = kit.inbox.clone();
    move |ui, id, press| {
        let mine = matches!(
            press.button,
            PointerButton::Primary | PointerButton::Secondary
        );
        if mine {
            let (list, tile) = place(ui, id);
            let held = grip.holds();
            inbox.send(ui, Message::Press { tile, press, held }.in_pane(list));
        }
        mine
    }
}

fn fill(ui: &mut Ui, cell: &mut GridCell<Tile>, kit: &Kit, open: &Open, pictures: &Pictures) {
    let Some(&entry) = open.order.get(cell.index) else {
        return;
    };
    let file = open.entries.get(entry as usize);
    let tile = &mut cell.state;
    let kind = kind(file.name, file.folder);
    tile.symbol.show(ui, &kind, pictures.get(entry));
    ui.set_text(at(&tile.name), file.name);
    if let Some([date, size]) = &tile.facts {
        ui.set_text(at(date), &format::modified(file.modified, open.now));
        ui.set_text(at(size), &format::size(file.size));
    }
    if let Some(place) = &tile.place {
        ui.set_text(at(place), &open.place(entry));
    }
    ui.set_access(cell.node, |a| a.label = Some(file.name.into()));
    if std::mem::replace(&mut tile.faint, file.hidden) != file.hidden {
        let (opacity, color) = if file.hidden {
            (HIDDEN_OPACITY, kit.colors.muted)
        } else {
            (1., kit.colors.text)
        };
        ui.set_opacity(at(&tile.icon), opacity);
        ui.set_text_color(at(&tile.name), color);
    }
}

/// Shows the colours of the tags of the file, and says their names to a screen
/// reader, and what else the tile shows beside the name.
fn show_tags(ui: &mut Ui, cell: &GridCell<Tile>, open: &Open, tags: &Tags) {
    let Some(&entry) = open.order.get(cell.index) else {
        return;
    };
    let tags = tags.of(&open.place_of(entry));
    let shown = match cell.state.facts {
        Some(_) => tags.len(),
        None => tags.len().min(DOTS),
    };
    cell.state.dots.show(ui, &tags[..shown]);
    let hidden = open.entries.get(entry as usize).hidden;
    let names: Vec<&str> = tags.iter().map(|tag: &&Tag| &tag.name[..]).collect();
    let help = [
        hidden.then(|| tr!("Hidden").into()),
        (!names.is_empty()).then(|| tr!("Tags: {names}", names = names.join(", "))),
        (!open.is_folder()).then(|| tr!("In {place}", place = open.place(entry))),
    ];
    let help: Vec<String> = help.into_iter().flatten().collect();
    ui.set_access(cell.node, |a| {
        a.help = (!help.is_empty()).then(|| help.join(". "));
    });
}

fn mark(ui: &mut Ui, cell: &mut GridCell<Tile>, kit: &Kit, selected: Color, open: &Open) {
    let entry = open.order.get(cell.index);
    let on = entry.is_some_and(|&entry| open.selection.contains(entry));
    let fill = if on { selected } else { Color::TRANSPARENT };
    if std::mem::replace(&mut cell.state.fill, fill) == fill {
        return;
    }
    ui.set_bg(cell.node, fill);
    ui.set_hover(cell.node, |h| {
        h.bg = Some(if on { fill } else { kit.colors.hover })
    });
    ui.set_access(cell.node, |a| a.selected = on);
}
