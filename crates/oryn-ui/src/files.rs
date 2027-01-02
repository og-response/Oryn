use std::cell::Cell;
use std::rc::Rc;

use organza::style::{Dimension, Display, LengthPercentage};
use organza::{
    AccessValue, Color, Corners, El, NodeId, Point, PointerButton, Role, ScrollMetrics, Slot, Ui,
    div, text,
};
use organza_files::SortKey;
use oryn_words::{later, tr, translated};

use crate::carry::{Goal, Grip, takes_files};
use crate::details::Details;
use crate::group::{Group, Groups};
use crate::header::Look;
use crate::kit::{Kit, SMALL, at, show};
use crate::measures::Fact;
use crate::message::Message;
use crate::tiles::{DATE, GAP, LENGTH, PIXELS, SIZE, Tiles};
use crate::toolbar::{PathBar, Side};
use crate::view::{FileView, Mode, sort_arrow};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stand {
    Hidden,
    Alone,
    Beside { right: bool, active: bool },
}

const NAME: f32 = 150.;
const EDGES: f32 = 48.;

const COLUMNS: [(&str, SortKey); 3] = [
    (later!("Name"), SortKey::Name),
    (later!("Modified"), SortKey::Modified),
    (later!("Size"), SortKey::Size),
];

type Here = Rc<Cell<Option<NodeId>>>;

pub(crate) struct Files {
    kit: Kit,
    slots: Slots,
    here: Here,
    pub tiles: Tiles,
    pub path: PathBar,
    pub facts: Details,
}

#[derive(Default)]
struct Slots {
    root: Slot,
    edge: Slot,
    path: Slot,
    path_row: Slot,
    beside: Rc<Cell<bool>>,
    groups: Slot,
    group: [Slot; Group::ALL.len()],
    header: Slot,
    titles: [Slot; 3],
    facts: [Slot; Fact::ALL.len()],
    place: Slot,
    strip: Slot,
    grip: Grip,
}

impl Files {
    pub fn mount(ui: &mut Ui, kit: Kit, parent: NodeId, index: usize) -> Files {
        let slots = Slots::default();
        let path = PathBar::new(kit.clone(), 7.);
        let (here, facts) = (Here::default(), Details::new(kit.clone()));
        let el = Files::el(&kit, &slots, &here, &path, &facts);
        ui.insert(parent, index, el);
        let mut tiles = Tiles::mount(
            ui,
            kit.clone(),
            at(&slots.strip),
            0,
            &slots.beside,
            &slots.grip,
        );
        tiles.select_with(kit.colors.selected);
        here.set(Some(tiles.list()));
        Files {
            kit,
            slots,
            here,
            tiles,
            path,
            facts,
        }
    }

    fn el(kit: &Kit, slots: &Slots, here: &Here, path: &PathBar, facts: &Details) -> El {
        let mut titles: Vec<El> = COLUMNS
            .iter()
            .zip(&slots.titles)
            .enumerate()
            .map(|(i, (&(label, key), slot))| {
                let label = translated(label);
                let (inbox, list) = (kit.inbox.clone(), here.clone());
                let el = kit
                    .button(label, move |ui, _| {
                        if let Some(list) = list.get() {
                            inbox.send(ui, Message::Sort(key).in_pane(list));
                        }
                    })
                    .hover_bg(Color::TRANSPARENT)
                    .h(24.)
                    .child(text(label).slot(slot).whitespace_nowrap());
                match i {
                    0 => div().flex_1().min_w_0().flex_row().child(el),
                    1 => title(&slots.facts[0], DATE[0]).child(el),
                    _ => title(&slots.facts[3], SIZE).justify_end().child(el),
                }
            })
            .collect();
        for (fact, slot, width) in [
            (Fact::Length, &slots.facts[2], LENGTH),
            (Fact::Pixels, &slots.facts[1], PIXELS),
        ] {
            let words = text(fact.label()).text_color(kit.colors.dim);
            let el = title(slot, width).justify_end().hidden();
            titles.insert(2, el.child(words.whitespace_nowrap()));
        }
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
            .pr(28.)
            .text_size(SMALL)
            .children(titles);
        let (inbox, list) = (kit.inbox.clone(), here.clone());
        let header = header.on_press(move |ui, _, press| {
            let asks = press.button == PointerButton::Secondary;
            if let Some(list) = list.get().filter(|_| asks) {
                inbox.send(ui, Message::AskFacts(Some(press.pos)).in_pane(list));
            }
            asks
        });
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
        let edge = div()
            .slot(&slots.edge)
            .absolute()
            .left(0.)
            .right(0.)
            .top(0.)
            .h(2.)
            .bg(kit.colors.accent)
            .hidden();
        let strip = div()
            .slot(&slots.strip)
            .flex_1()
            .min_h_0()
            .flex_row()
            .overflow_x_scroll()
            .child(facts.el().hidden());
        let strip = slots.grip.on(strip, &kit.inbox);
        let files = div()
            .flex_1()
            .min_h_0()
            .flex_col()
            .child(groups_el(kit, slots, here))
            .child(header)
            .child(strip);
        let taker = here.clone();
        let files = takes_files(files, &kit.inbox, move |_, node| Goal::Files {
            list: taker.get().unwrap_or(node),
            tile: None,
        });
        let (inbox, list, beside) = (kit.inbox.clone(), here.clone(), slots.beside.clone());
        let area = div()
            .slot(&slots.root)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_col()
            .overflow_hidden()
            .child(path)
            .child(files)
            .child(edge)
            .on_press(move |ui, _, _| {
                if let Some(list) = list.get().filter(|_| beside.get()) {
                    inbox.send(ui, Message::Activate(list));
                }
                false
            });
        kit.card(area, kit.colors.card)
    }

    pub fn stand(&mut self, ui: &mut Ui, stand: Stand) {
        let root = self.root();
        show(ui, root, Display::Flex, stand != Stand::Hidden);
        let right = matches!(stand, Stand::Beside { right: true, .. });
        let beside = matches!(stand, Stand::Beside { .. });
        self.slots.beside.set(beside);
        let side = beside.then_some(if right { Side::Right } else { Side::Left });
        self.path.stand(ui, side);
        let date = DATE[usize::from(beside)];
        ui.set_style(at(&self.slots.facts[0]), |s| {
            s.size.width = Dimension::Length(date);
        });
        self.tiles.set_date(ui, date);
        let active = matches!(stand, Stand::Beside { active: true, .. });
        if self.kit.is_islands() {
            let colors = &self.kit.colors;
            let edge = if active {
                colors.accent
            } else {
                self.kit.edge_color()
            };
            ui.set_paint(root, |p| p.border_color = edge);
        } else {
            ui.set_style(root, |s| {
                s.border.left = LengthPercentage::Length(if right { 1. } else { 0. });
            });
            show(ui, at(&self.slots.edge), Display::Block, active);
        }
        self.tiles.select_with(match stand {
            Stand::Beside { active: false, .. } => self.kit.colors.resting,
            _ => self.kit.colors.selected,
        });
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

    pub fn fit(&mut self, roomy: bool) {
        self.tiles.fit(roomy);
    }

    pub fn has_titles(&self) -> bool {
        self.tiles.layout() == Mode::List
    }

    pub fn titles_at(&self, ui: &Ui) -> Point {
        let bounds = ui.bounds(at(&self.slots.header)).unwrap_or_default();
        bounds.center()
    }

    pub fn fit_facts(&mut self, ui: &mut Ui, view: &FileView) {
        let mut shown = view.facts;
        if shown.has(Fact::Modified) && !self.tiles.has_dates() {
            shown = shown.turned(Fact::Modified);
        }
        if self.has_titles() && (shown.has(Fact::Pixels) || shown.has(Fact::Length)) {
            ui.layout();
            let width = ui.layout_size(self.root()).unwrap_or_default().w;
            let names = NAME * if self.tiles.has_places() { 2. } else { 1. };
            shown = shown.fitting(width - names - EDGES, |fact| {
                self.tiles.width_of(fact) + GAP
            });
        }
        if self.tiles.show_facts(ui, shown) {
            for (fact, slot) in Fact::ALL.into_iter().zip(&self.slots.facts) {
                show(ui, at(slot), Display::Flex, shown.has(fact));
            }
        }
    }

    pub fn show_places(&mut self, ui: &mut Ui, view: &FileView, places: bool, far: bool) {
        if self.tiles.has_places() != places || self.tiles.is_far() != far {
            self.tiles.show_places(places, far);
            show(ui, at(&self.slots.place), Display::Block, places);
            self.restyle(ui, view);
        }
    }

    pub fn offer_path(&mut self, ui: &mut Ui, shown: bool, look: Look) {
        show(ui, at(&self.slots.path_row), Display::Flex, shown);
        self.path.offer(ui, shown);
        self.path.round(ui, look.round(7.));
        let colors = &self.kit.colors;
        let (radius, fill, line) = match look {
            Look::Plain => (9., colors.field, colors.field),
            Look::Capsules if self.kit.soft => (17., colors.field, colors.field),
            Look::Capsules => (17., colors.side, colors.line),
        };
        ui.set_paint(at(&self.slots.path), |p| {
            (p.radius, p.bg, p.border_color) = (Corners::all(radius), fill, line);
        });
    }

    pub fn name(&self, ui: &mut Ui, label: &str) {
        self.name_tiles(ui, &self.tiles, label);
    }

    pub fn name_tiles(&self, ui: &mut Ui, tiles: &Tiles, label: &str) {
        let name = match self.path.side {
            None if tiles.layout() == Mode::Columns && !label.is_empty() => label.into(),
            None => tr!("Files").into(),
            Some(side) if label.is_empty() => side.of(tr!("Files")),
            Some(Side::Left) => tr!("{folder}, files on the left", folder = label),
            Some(Side::Right) => tr!("{folder}, files on the right", folder = label),
        };
        tiles.name(ui, name);
    }

    pub fn add_column(&self, ui: &mut Ui, index: usize, view: &FileView) -> Tiles {
        let strip = at(&self.slots.strip);
        let mut tiles = Tiles::mount(
            ui,
            self.kit.clone(),
            strip,
            index,
            &self.slots.beside,
            &self.slots.grip,
        );
        tiles.restyle(ui, view);
        ui.set_tab_index(tiles.list(), -1);
        tiles
    }

    pub fn trade(&mut self, ui: &mut Ui, tiles: Tiles) -> Tiles {
        let mut old = std::mem::replace(&mut self.tiles, tiles);
        self.tiles.stand_as(ui, &old);
        old.select_with(self.kit.colors.resting);
        ui.set_tab_index(old.list(), -1);
        ui.set_tab_index(self.list(), 0);
        self.here.set(Some(self.list()));
        old
    }

    pub fn strip(&self, ui: &Ui) -> Option<ScrollMetrics> {
        ui.scroll_metrics(at(&self.slots.strip))
    }

    pub fn scroll_strip(&self, ui: &mut Ui, offset: f32) {
        ui.scroll_to_x(at(&self.slots.strip), offset);
    }

    /// The card of the files has square corners while the processor draws the window: to scroll
    /// inside round ones costs it much more time and memory.
    pub fn shape_card(&self, ui: &mut Ui) {
        let radius = if ui.is_drawn_in_software() {
            0.
        } else {
            self.kit.corner()
        };
        ui.set_paint(self.root(), |p| p.radius = Corners::all(radius));
    }

    pub fn restyle(&mut self, ui: &mut Ui, view: &FileView) {
        self.tiles.restyle(ui, view);
        self.show_titles(ui, view);
    }

    pub fn show_groups(&self, ui: &mut Ui, view: &FileView, groups: Groups) {
        show(ui, at(&self.slots.groups), Display::Flex, view.groups);
        let colors = &self.kit.colors;
        for (&group, slot) in Group::ALL.iter().zip(&self.slots.group) {
            let on = groups.has(group);
            let (fill, edge, words) = match on {
                true => (colors.selected, colors.accent, colors.text),
                false => (Color::TRANSPARENT, colors.line, colors.muted),
            };
            ui.set_paint(at(slot), |p| {
                (p.bg, p.border_color, p.text_color) = (fill, edge, Some(words));
            });
            ui.set_hover(at(slot), |h| {
                h.bg = Some(if on { fill } else { colors.hover });
            });
            ui.set_access(at(slot), |a| a.value = AccessValue::Toggled(on));
        }
    }

    pub fn show_titles(&self, ui: &mut Ui, view: &FileView) {
        show(
            ui,
            at(&self.slots.header),
            Display::Flex,
            self.tiles.layout() == Mode::List,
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

    pub fn root(&self) -> NodeId {
        at(&self.slots.root)
    }

    pub fn has_focus(&self, ui: &Ui) -> bool {
        ui.focused().is_some_and(|node| self.holds(ui, node))
    }

    pub fn holds(&self, ui: &Ui, node: NodeId) -> bool {
        let mut up = std::iter::successors(Some(node), |&node| ui.parent(node));
        up.any(|node| node == self.root())
    }

    pub fn list(&self) -> NodeId {
        self.tiles.list()
    }

    pub fn focus(&self, ui: &mut Ui) {
        ui.focus(self.list());
    }
}

fn groups_el(kit: &Kit, slots: &Slots, here: &Here) -> El {
    let buttons = Group::ALL.iter().zip(&slots.group).map(|(&group, slot)| {
        let (inbox, list) = (kit.inbox.clone(), here.clone());
        kit.button(group.label(), move |ui, _| {
            if let Some(list) = list.get() {
                inbox.send(ui, Message::TurnGroup(group).in_pane(list));
            }
        })
        .slot(slot)
        .flex_shrink_0()
        .h(26.)
        .px(10.)
        .gap(6.)
        .rounded(13.)
        .border(1.)
        .child(kit.icon(group.glyph(), 13.))
        .child(text(group.label()).whitespace_nowrap())
    });
    div()
        .slot(&slots.groups)
        .role(Role::Group)
        .access_label(tr!("Show only these types"))
        .flex_row()
        .flex_wrap()
        .flex_shrink_0()
        .gap(6.)
        .pt(10.)
        .pb(4.)
        .px(14.)
        .text_size(SMALL)
        .children(buttons)
        .hidden()
}

fn title(slot: &Slot, width: f32) -> El {
    div().slot(slot).w(width).flex_shrink_0().flex_row()
}
