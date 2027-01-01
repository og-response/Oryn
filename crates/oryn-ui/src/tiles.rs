use std::cell::Cell;
use std::rc::Rc;

use organza::style::{Dimension, Display, LengthPercentage, LengthPercentageAuto};
use organza::{
    Color, El, FONT_SEMIBOLD, GridCell, GridShape, Key, KeyModifiers, NodeId, Point, PointerButton,
    PressEvent, Ring, Role, Slot, Ui, VirtualGrid, div, text,
};
use oryn_words::tr;

use crate::carry::{Goal, Grip, takes_files};
use crate::folder::Open;
use crate::format;
use crate::git::Letter;
use crate::icons::Glyph;
use crate::kind::{is_app, kind};
use crate::kit::{Kit, SMALL, at, line, show};
use crate::measures::{Fact, FactSet};
use crate::message::{Message, Step};
use crate::pictures::Pictures;
use crate::symbol::{Frame, Symbol};
use crate::tags::{Dots, Tag, Tags};
use crate::theme::HIDDEN_OPACITY;
use crate::view::{FileView, Mode};

pub(crate) const DATE: [f32; 2] = [160., 136.];
pub(crate) const SIZE: f32 = 76.;
pub(crate) const GAP: f32 = 14.;
pub(crate) const COLUMN: f32 = 240.;
pub(crate) const PIXELS: f32 = 92.;
pub(crate) const LENGTH: f32 = 92.;
const PLACE: f32 = 16.;
const DOTS: usize = 4;

pub(crate) struct Tiles {
    kit: Kit,
    slots: Slots,
    grip: Grip,
    grid: VirtualGrid<Tile>,
    layout: Mode,
    selected: Color,
    date: f32,
    places: bool,
    /// Whether the folder is on a server. Columns would list too many folders there.
    far: bool,
    roomy: bool,
    facts: FactSet,
}

#[derive(Default)]
struct Slots {
    root: Slot,
    body: Slot,
    empty: Slot,
    empty_title: Slot,
    empty_hint: Slot,
}

struct Tile {
    cursor: bool,
    fill: Color,
    faint: bool,
    symbol: Symbol,
    icon: Slot,
    name: Slot,
    dots: Dots,
    letter: Letter,
    place: Option<Slot>,
    facts: Option<[Slot; Fact::ALL.len()]>,
    leads: Option<Slot>,
}

impl Tiles {
    pub fn mount(
        ui: &mut Ui,
        kit: Kit,
        parent: NodeId,
        index: usize,
        beside: &Rc<Cell<bool>>,
        grip: &Grip,
    ) -> Tiles {
        let slots = Slots::default();
        ui.insert(parent, index, Tiles::el(&kit, &slots, beside));
        let grid = VirtualGrid::new(at(&slots.body), GridShape::rows(1.));
        Tiles {
            selected: kit.colors.resting,
            layout: Mode::List,
            date: DATE[0],
            places: false,
            far: false,
            roomy: true,
            facts: FactSet::default(),
            kit,
            slots,
            grip: grip.clone(),
            grid,
        }
    }

    fn el(kit: &Kit, slots: &Slots, beside: &Rc<Cell<bool>>) -> El {
        let empty = div()
            .slot(&slots.empty)
            .absolute()
            .left(0.)
            .right(0.)
            .top(72.)
            .flex_col()
            .items_center()
            .gap(4.)
            .px(12.)
            .text_center()
            .text_color(kit.colors.muted)
            .child(
                text("")
                    .slot(&slots.empty_title)
                    .font_weight(FONT_SEMIBOLD)
                    .text_color(kit.colors.text),
            )
            .child(text("").slot(&slots.empty_hint))
            .hidden();
        let (keys, beside) = (kit.inbox.clone(), beside.clone());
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
        let root = kit
            .widgets
            .scroll_area(body)
            .slot(&slots.root)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .border_color(kit.colors.line);
        let taker = slots.body.clone();
        takes_files(root, &kit.inbox, move |_, _| Goal::Files {
            list: at(&taker),
            tile: None,
        })
    }

    pub fn remove(self, ui: &mut Ui) {
        ui.remove(self.root());
    }

    pub fn root(&self) -> NodeId {
        at(&self.slots.root)
    }

    pub fn list(&self) -> NodeId {
        self.grid.body()
    }

    pub fn layout(&self) -> Mode {
        self.layout
    }

    pub fn stand_as(&mut self, ui: &mut Ui, other: &Tiles) {
        self.selected = other.selected;
        self.set_date(ui, other.date);
        self.fit(other.roomy);
        self.show_facts(ui, other.facts);
    }

    pub fn select_with(&mut self, color: Color) {
        self.selected = color;
    }

    pub fn has_places(&self) -> bool {
        self.places
    }

    pub fn is_far(&self) -> bool {
        self.far
    }

    pub fn has_dates(&self) -> bool {
        self.roomy || !self.places
    }

    pub fn facts(&self) -> FactSet {
        match self.layout {
            Mode::List => self.facts,
            Mode::Grid | Mode::Columns => FactSet::none(),
        }
    }

    pub fn set_date(&mut self, ui: &mut Ui, width: f32) {
        self.date = width;
        for cell in self.grid.cells() {
            if let Some([date, ..]) = &cell.state.facts {
                ui.set_style(at(date), |s| s.size.width = Dimension::Length(width));
            }
        }
    }

    pub fn fit(&mut self, roomy: bool) {
        self.roomy = roomy;
    }

    pub fn show_facts(&mut self, ui: &mut Ui, facts: FactSet) -> bool {
        let other = std::mem::replace(&mut self.facts, facts) != facts;
        if other {
            for slots in self
                .grid
                .cells()
                .iter()
                .filter_map(|c| c.state.facts.as_ref())
            {
                for (fact, slot) in Fact::ALL.into_iter().zip(slots) {
                    show(ui, at(slot), Display::Block, facts.has(fact));
                }
            }
            self.grid.set_count(self.grid.count());
        }
        other
    }

    pub fn width_of(&self, fact: Fact) -> f32 {
        match fact {
            Fact::Modified => self.date,
            Fact::Pixels => PIXELS,
            Fact::Length => LENGTH,
            Fact::Size => SIZE,
        }
    }

    pub fn show_places(&mut self, places: bool, far: bool) {
        (self.places, self.far) = (places, far);
    }

    pub fn name(&self, ui: &mut Ui, name: String) {
        ui.set_access(self.list(), |a| a.label = Some(name));
    }

    pub fn renew(&mut self, count: usize) {
        self.grid.set_count(count);
    }

    pub fn refill(&mut self, ui: &mut Ui, open: &Open) {
        self.grid.set_count(open.order.len());
        let empty = open.is_here() && open.order.is_empty();
        show(ui, at(&self.slots.empty), Display::Flex, empty);
        if empty {
            let hint: String;
            let (title, hint) = if let Some(why) = &open.gone {
                let title = match self.layout {
                    Mode::Columns => tr!("This folder cannot be read"),
                    Mode::List | Mode::Grid => tr!("This folder cannot be read any more"),
                };
                (title.into(), why.as_str())
            } else if let (Some(results), true) = (&open.results, open.entries.is_empty()) {
                (results.says_empty().into(), "")
            } else if !open.filter.is_empty() {
                (
                    tr!("Nothing here matches “{search}”", search = open.filter),
                    tr!("Press Escape to clear the search."),
                )
            } else if !open.groups.is_empty() && !open.entries.is_empty() {
                (
                    tr!("No files of these types are here").into(),
                    tr!("Press a chosen type again to show the others."),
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

    pub fn restyle(&mut self, ui: &mut Ui, view: &FileView) {
        self.layout = match view.mode {
            Mode::Columns if self.places || self.far => Mode::List,
            mode => mode,
        };
        self.grid.clear(ui);
        let height = view.row.sizes().0;
        self.grid.set_shape(match self.layout {
            Mode::List => GridShape::rows(height).gap(1.).padding(8., 0., 12.),
            Mode::Columns => GridShape::rows(height).gap(1.).padding(6., 6., 12.),
            Mode::Grid => {
                let place = if self.places { PLACE } else { 0. };
                let height = 12. + thumb(view.icon).height + 9. + 18. + place + 10.;
                GridShape::columns(view.icon + 18., height)
                    .gap(6.)
                    .padding(14., 14., 14.)
            }
        });
        let (grow, basis, edge) = match self.layout {
            Mode::Columns => (0., Dimension::Length(COLUMN), 1.),
            Mode::List | Mode::Grid => (1., Dimension::Percent(0.), 0.),
        };
        ui.set_style(self.root(), |s| {
            (s.flex_grow, s.flex_shrink, s.flex_basis) = (grow, grow, basis);
            s.border.right = LengthPercentage::Length(edge);
        });
    }

    pub fn offset(&self, ui: &Ui) -> f32 {
        self.grid.offset(ui)
    }

    pub fn scroll_to(&mut self, ui: &mut Ui, offset: f32) {
        self.grid.scroll_to(ui, offset);
    }

    pub fn reveal(&mut self, ui: &mut Ui, index: usize) {
        self.grid.reveal(ui, index);
    }

    pub fn depth(&self, ui: &Ui, index: usize) -> f32 {
        self.grid.place(index).y - self.offset(ui)
    }

    pub fn sink(&mut self, ui: &mut Ui, index: usize, depth: f32) {
        self.scroll_to(ui, self.grid.place(index).y - depth);
    }

    pub fn tile_at(&self, node: Option<NodeId>, local: Point) -> Option<usize> {
        let Some(node) = node else {
            return self.grid.item_at(local);
        };
        let mut cells = self.grid.cells().iter();
        cells.find(|cell| cell.node == node).map(|cell| cell.index)
    }

    pub fn shows(&self, ui: &Ui, index: usize) -> bool {
        let Some(view) = ui.parent(self.grid.body()).and_then(|view| ui.bounds(view)) else {
            return false;
        };
        let (tile, offset) = (self.grid.place(index), self.offset(ui));
        tile.bottom() > offset && tile.y < offset + view.h
    }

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
            Step::Down if from + columns > last && from / columns < last / columns => last,
            Step::Down => from + columns,
            Step::PageUp => from.saturating_sub(page),
            Step::PageDown => (from + page).min(last),
            Step::First => 0,
            Step::Last => last,
        };
        (to <= last).then_some(to)
    }

    pub fn settle(
        &mut self,
        ui: &mut Ui,
        open: &Open,
        view: &FileView,
        pictures: &Pictures,
        tags: &Tags,
    ) -> bool {
        let facts = (self.facts, self.date);
        let (kit, selected, places) = (&self.kit, self.selected, self.places);
        let grip = &self.grip;
        let layout = self.layout;
        let filled = self.grid.update(
            ui,
            &mut |_| Tile::new((kit, grip), view, layout, facts, places),
            &mut |ui, cell| {
                fill(ui, cell, kit, open, pictures);
                show_tags(ui, cell, kit, open, tags);
                mark(ui, cell, kit, selected, open);
            },
        );
        filled || open.order.is_empty()
    }

    pub fn near<'a>(&self, open: &'a Open) -> &'a [u32] {
        open.order.get(self.grid.range()).unwrap_or_default()
    }

    pub fn mark(&mut self, ui: &mut Ui, open: &Open) {
        for cell in self.grid.cells_mut() {
            mark(ui, cell, &self.kit, self.selected, open);
        }
    }

    pub fn show_tags(&self, ui: &mut Ui, open: &Open, tags: &Tags) {
        for cell in self.grid.cells() {
            show_tags(ui, cell, &self.kit, open, tags);
        }
    }

    pub fn show_picture(&self, ui: &mut Ui, open: &Open, entry: u32, pictures: &Pictures) {
        let mut cells = self.grid.cells().iter();
        if let Some(cell) = cells.find(|cell| open.order.get(cell.index) == Some(&entry)) {
            let file = open.entries.get(entry as usize);
            let kind = kind(file.name, file.folder);
            cell.state
                .symbol
                .show(ui, &self.kit, &kind, pictures.get(entry));
        }
    }
}

fn is_plain_tab(key: &Key) -> bool {
    key.name == "tab" && key.modifiers() == KeyModifiers::default()
}

pub(crate) fn picture(size: f32) -> (f32, f32) {
    const STEP: f32 = 28.;
    let frame = thumb((size / STEP).ceil() * STEP);
    (frame.width, frame.height)
}

fn thumb(size: f32) -> Frame {
    Frame {
        width: size,
        height: (size * 0.68).round(),
        folder: (size * 0.72).round(),
        radius: 8.,
    }
}

impl Tile {
    fn new(
        (kit, grip): (&Kit, &Grip),
        view: &FileView,
        layout: Mode,
        (shown, date_width): (FactSet, f32),
        places: bool,
    ) -> (El, Tile) {
        let tile = Tile {
            cursor: false,
            fill: Color::TRANSPARENT,
            faint: false,
            symbol: Symbol::default(),
            icon: Slot::default(),
            name: Slot::default(),
            dots: Dots::default(),
            letter: Letter::default(),
            place: places.then(Slot::default),
            facts: (layout == Mode::List).then(Default::default),
            leads: (layout == Mode::Columns).then(Default::default),
        };
        let name = text("").slot(&tile.name).truncate_middle().min_w_0();
        let name = div()
            .flex_row()
            .items_center()
            .gap(6.)
            .min_w_0()
            .child(name.when(layout == Mode::Grid, El::text_center))
            .child(tile.dots.el())
            .child(tile.letter.el());
        let place = tile.place.as_ref().map(|place| {
            let el = text("").slot(place).truncate_middle().min_w_0();
            el.text_color(kit.colors.muted)
        });
        let el = div()
            .role(Role::ListItem)
            .rounded(match (layout == Mode::Grid, kit.soft) {
                (true, false) => 12.,
                (true, true) => 18.,
                (false, false) => 6.,
                (false, true) => 10.,
            })
            .hover_bg(kit.colors.hover);
        let side = view.row.sizes().1;
        let frame = Frame {
            width: side,
            height: side,
            folder: side,
            radius: 4.,
        };
        let el = match (&tile.facts, &tile.leads) {
            (None, Some(leads)) => el
                .flex_row()
                .items_center()
                .gap(8.)
                .px(8.)
                .child(tile.symbol.el(kit, frame).slot(&tile.icon))
                .child(name.flex_1())
                .child(
                    kit.icon(Glyph::Forward, 12.)
                        .slot(leads)
                        .text_color(kit.colors.dim)
                        .hidden(),
                ),
            (Some(slots), _) => el
                .flex_row()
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
                .children(Fact::ALL.into_iter().zip(slots).map(|(fact, slot)| {
                    let width = match fact {
                        Fact::Modified => date_width,
                        Fact::Pixels => PIXELS,
                        Fact::Length => LENGTH,
                        Fact::Size => SIZE,
                    };
                    let number = fact != Fact::Modified;
                    line("")
                        .slot(slot)
                        .w(width)
                        .flex_shrink_0()
                        .text_color(kit.colors.muted)
                        .when(number, |el| el.text_right().tabular_numbers())
                        .when(!shown.has(fact), El::hidden)
                })),
            (None, None) => el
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
        let el = takes_files(el, &kit.inbox, |ui, tile| Goal::Files {
            list: list_of(ui, tile),
            tile: Some(tile),
        });
        let el = el.on_press(presses(kit, grip.clone(), |ui, tile| {
            (list_of(ui, tile), Some(tile))
        }));
        (el, tile)
    }
}

fn list_of(ui: &Ui, tile: NodeId) -> NodeId {
    ui.parent(tile).unwrap_or(tile)
}

fn in_tile(el: El) -> El {
    el.text_center()
        .style(|s| s.max_size.width = LengthPercentageAuto::Percent(1.))
}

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
    tile.symbol.show(ui, kit, &kind, pictures.get(entry));
    ui.set_text(at(&tile.name), file.name);
    if let Some([date, pixels, length, size]) = &tile.facts {
        ui.set_text(at(date), &format::modified(file.modified, open.now));
        ui.set_text(at(pixels), &open.measures.words(entry, Fact::Pixels));
        ui.set_text(at(length), &open.measures.words(entry, Fact::Length));
        ui.set_text(at(size), &open.size(entry));
    }
    if let Some(leads) = &tile.leads {
        let folder = file.folder && !is_app(file.name);
        show(ui, at(leads), Display::Block, folder);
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

fn show_tags(ui: &mut Ui, cell: &GridCell<Tile>, kit: &Kit, open: &Open, tags: &Tags) {
    let Some(&entry) = open.order.get(cell.index) else {
        return;
    };
    let tags = tags.of(&open.place_of(entry));
    let shown = match cell.state.facts {
        Some(_) => tags.len(),
        None => tags.len().min(DOTS),
    };
    cell.state.dots.show(ui, &tags[..shown]);
    let mark = open.git_mark(entry);
    cell.state.letter.show(ui, mark, &kit.colors);
    let file = open.entries.get(entry as usize);
    let names: Vec<&str> = tags.iter().map(|tag: &&Tag| &tag.name[..]).collect();
    let help = [
        file.hidden.then(|| tr!("Hidden").into()),
        mark.map(|mark| mark.words(file.folder).into()),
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
    let at = open
        .selection
        .cursor
        .filter(|_| open.selection.is_marking());
    let here = at.is_some() && at == entry.copied();
    if std::mem::replace(&mut cell.state.cursor, here) != here {
        let ring = here.then_some(Ring {
            color: kit.colors.accent,
            width: 2.,
            gap: -2.,
        });
        ui.set_paint(cell.node, |paint| paint.ring = ring);
    }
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
