use organza::style::{AlignItems, Dimension, Display, LengthPercentage, LengthPercentageAuto};
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, Point, PointerButton, Role, Slot, Ui, div, text,
};
use oryn_words::{later, tr};

use crate::carry::leads_to;
use crate::format;
use crate::header::{ROW, beside_buttons};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, at, line, show};
use crate::location::Location;
use crate::message::Message;
use crate::saved::SavedAct;
use crate::system::WINDOWS;
use crate::tags::dot;
use crate::utility::Disk;

pub(crate) const WIDTH: f32 = 224.;
const PAD: f32 = 10.;
const ICON: f32 = 17.;
const TILE: f32 = 22.;
const GAP: f32 = 10.;
const FULL: f32 = 0.9;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Folder,
    Disk,
    Server,
    Search,
    Tag(u32),
    Recent,
    Shelf,
    Trash,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarPlace {
    pub kind: PlaceKind,
    pub label: String,
    pub path: Location,
    pub note: String,
    pub room: Option<Disk>,
    pub pinned: bool,
}

impl SidebarPlace {
    fn has_menu(&self) -> bool {
        self.pinned || matches!(self.kind, PlaceKind::Search | PlaceKind::Tag(_))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceGroup {
    pub title: String,
    pub places: Vec<SidebarPlace>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideGroup {
    Favourites,
    Disks,
    Searches,
    Tags,
    Trash,
}

impl SideGroup {
    pub const ALL: [SideGroup; 5] = [
        SideGroup::Favourites,
        SideGroup::Disks,
        SideGroup::Searches,
        SideGroup::Tags,
        SideGroup::Trash,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            SideGroup::Favourites => later!("Favourites"),
            SideGroup::Disks => later!("Disks and servers"),
            SideGroup::Searches => later!("Saved searches"),
            SideGroup::Tags => later!("Tags"),
            SideGroup::Trash if WINDOWS => later!("Recycle Bin"),
            SideGroup::Trash => later!("Trash"),
        }
    }
}

impl PlaceKind {
    pub(crate) fn icon(self, kit: &Kit) -> El {
        let glyph = match self {
            PlaceKind::Home => Glyph::Home,
            PlaceKind::Desktop => Glyph::Desktop,
            PlaceKind::Documents => Glyph::Documents,
            PlaceKind::Downloads => Glyph::Downloads,
            PlaceKind::Pictures => Glyph::Pictures,
            PlaceKind::Folder => Glyph::Folder,
            PlaceKind::Disk => Glyph::Disk,
            PlaceKind::Server => Glyph::Server,
            PlaceKind::Search => Glyph::Search,
            PlaceKind::Trash => Glyph::Trash,
            PlaceKind::Recent => Glyph::Clock,
            PlaceKind::Shelf => Glyph::Shelf,
            PlaceKind::Tag(color) => {
                let place = div().size(ICON).flex_shrink_0().flex_row();
                return place.items_center().justify_center().child(dot(color));
            }
        };
        let color = match self {
            PlaceKind::Home => 0x3873EE,
            PlaceKind::Desktop => 0x7A5CF0,
            PlaceKind::Documents => 0xF0950E,
            PlaceKind::Downloads => 0x12A5B8,
            PlaceKind::Pictures => 0xE3418F,
            PlaceKind::Folder => 0x3873EE,
            PlaceKind::Recent => 0x2FA84F,
            PlaceKind::Shelf => 0xD9702B,
            _ => 0x6C6C78,
        };
        match kit.icons.get(glyph).filter(|_| kit.soft) {
            Some(icon) => kit.menus.gloss_tile(icon, organza::rgb(color), TILE),
            None => kit.icon(glyph, ICON),
        }
    }
}

impl SidebarPlace {
    fn is_beside_room(&self, other: &SidebarPlace) -> bool {
        let room = self.room;
        *self
            == SidebarPlace {
                room,
                ..other.clone()
            }
    }
}

#[derive(Default)]
struct Meter {
    row: Slot,
    block: Slot,
    bar: Slot,
    words: Slot,
}

impl Meter {
    fn el(&self, kit: &Kit) -> El {
        let bar = div()
            .slot(&self.bar)
            .h(4.)
            .rounded_full()
            .bg(kit.colors.accent);
        let track = div()
            .h(4.)
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .bg(kit.colors.segment)
            .child(bar);
        let words = line("")
            .slot(&self.words)
            .text_size(SMALL)
            .text_color(kit.colors.dim);
        div()
            .slot(&self.block)
            .access_hidden()
            .flex_col()
            .flex_shrink_0()
            .gap(3.)
            .pl(ICON + GAP)
            .pb(6.)
            .child(track)
            .child(words)
            .hidden()
    }

    fn show(&self, ui: &mut Ui, kit: &Kit, room: Option<Disk>) {
        show(ui, at(&self.block), Display::Flex, room.is_some());
        let words = room.map(|room| {
            tr!(
                "{free} free of {total}",
                free = match room.free {
                    0 => tr!("{size} KB", size = 0),
                    free => format::size(free),
                },
                total = format::size(room.total),
            )
        });
        ui.set_text(at(&self.words), words.as_deref().unwrap_or_default());
        ui.set_access(at(&self.row), |a| a.help = words);
        let used = room.map_or(0., Disk::used);
        ui.set_style(at(&self.bar), |s| s.size.width = Dimension::Percent(used));
        let color = match used < FULL {
            true => kit.colors.accent,
            false => kit.colors.danger,
        };
        ui.set_paint(at(&self.bar), |p| p.bg = color);
    }
}

pub(crate) struct Sidebar {
    kit: Kit,
    root: Slot,
    top: Slot,
    groups: Slot,
    keys: [Slot; 2],
    places: Vec<(Location, Slot)>,
    meters: Vec<(Meter, Option<Disk>)>,
}

impl Sidebar {
    pub fn new(kit: Kit) -> Sidebar {
        Sidebar {
            kit,
            root: Slot::default(),
            top: Slot::default(),
            groups: Slot::default(),
            keys: Default::default(),
            places: Vec::new(),
            meters: Vec::new(),
        }
    }

    pub fn el(&mut self, groups: &[PlaceGroup]) -> El {
        let kit = self.kit.clone();
        let groups = self.groups(groups);
        let all = Message::OpenPalette { folders: false };
        let below = [
            (Glyph::Command, tr!("All commands"), all),
            (Glyph::Settings, tr!("Settings"), Message::OpenSettings),
        ];
        let below = below.into_iter().zip(&self.keys);
        let below = below.map(|((glyph, label, message), key)| {
            let note = kit.keys.label(&message);
            let side = if kit.soft { TILE } else { ICON };
            let icon = div().w(side).flex_shrink_0().flex_row().justify_center();
            item(
                &kit,
                icon.child(kit.icon(glyph, ICON)),
                label,
                &note,
                key,
                message,
            )
        });
        let below: Vec<El> = below.collect();
        let hide = kit.icon_button(
            Glyph::Sidebar,
            17.,
            tr!("Hide sidebar"),
            Message::ToggleSidebar,
        );
        let gap = kit.layout.gap();
        let bar = div()
            .slot(&self.root)
            .role(Role::Group)
            .access_label(tr!("Places"))
            .w(WIDTH)
            .flex_shrink_0()
            .flex_col()
            .px(PAD)
            .pb(10.)
            .style(|s| {
                let gap = LengthPercentageAuto::Length(gap);
                (s.margin.top, s.margin.bottom, s.margin.left) = (gap, gap, gap);
            })
            .border_r(1.)
            .text_color(kit.colors.muted)
            .child(
                kit.captions.moves_window(
                    div()
                        .slot(&self.top)
                        .h(ROW - 2. * gap)
                        .flex_shrink_0()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(name(&kit))
                        .child(hide),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex_col()
                    .pt(6. + gap)
                    .child(
                        div()
                            .slot(&self.groups)
                            .flex_col()
                            .flex_shrink_0()
                            .gap(18.)
                            .children(groups),
                    ),
            )
            .child(
                div()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(1.)
                    .pt(8.)
                    .children(below),
            );
        kit.card(bar, kit.colors.side)
    }
    pub fn fill(&mut self, ui: &mut Ui, groups: &[PlaceGroup]) {
        let list = at(&self.groups);
        ui.clear_children(list);
        for group in self.groups(groups) {
            ui.append(list, group);
        }
        self.show_meters(ui);
    }

    pub fn change(&mut self, ui: &mut Ui, old: &[PlaceGroup], new: &[PlaceGroup]) {
        let same = |(old, new): (&PlaceGroup, &PlaceGroup)| {
            let mut places = old.places.iter().zip(&new.places);
            old.title == new.title
                && old.places.len() == new.places.len()
                && places.all(|(old, new)| old.is_beside_room(new))
        };
        if old.len() != new.len() || !old.iter().zip(new).all(same) {
            return self.fill(ui, new);
        }
        let disks = new.iter().flat_map(|group| &group.places);
        let disks = disks.filter(|place| place.kind == PlaceKind::Disk);
        for ((meter, shown), place) in self.meters.iter_mut().zip(disks) {
            if *shown != place.room {
                *shown = place.room;
                meter.show(ui, &self.kit, place.room);
            }
        }
    }

    pub fn show_meters(&self, ui: &mut Ui) {
        for (meter, room) in &self.meters {
            meter.show(ui, &self.kit, *room);
        }
    }

    fn groups(&mut self, groups: &[PlaceGroup]) -> Vec<El> {
        let kit = self.kit.clone();
        self.places.clear();
        self.meters.clear();
        groups.iter().map(|group| self.group(&kit, group)).collect()
    }

    fn group(&mut self, kit: &Kit, group: &PlaceGroup) -> El {
        let places = group.places.iter().map(|place| {
            let slot = Slot::default();
            self.places.push((place.path.clone(), slot.clone()));
            let (label, note) = (&place.label, &place.note);
            let visit = match place.kind {
                PlaceKind::Search => Message::Saved(SavedAct::Run(label.clone())),
                PlaceKind::Trash => Message::OpenTrash,
                PlaceKind::Recent => Message::OpenRecent,
                PlaceKind::Shelf => Message::OpenShelf,
                _ => Message::Visit(place.path.clone()),
            };
            let icon = place.kind.icon(kit);
            let item = match place.kind {
                PlaceKind::Disk => {
                    let meter = Meter::default();
                    let item = disk(kit, icon, label, &meter, visit);
                    self.meters.push((meter, place.room));
                    item
                }
                _ => item(kit, icon, label, note, &Slot::default(), visit),
            };
            let item = match place.kind {
                PlaceKind::Server
                | PlaceKind::Search
                | PlaceKind::Tag(_)
                | PlaceKind::Recent
                | PlaceKind::Shelf
                | PlaceKind::Trash => item,
                _ => leads_to(item, &kit.inbox, &place.label, &place.path),
            };
            let (inbox, place) = (kit.inbox.clone(), place.clone());
            item.slot(&slot).when(place.has_menu(), |el| {
                el.on_press(move |ui, _, press| {
                    let menu = press.button == PointerButton::Secondary;
                    if menu {
                        inbox.send(ui, menu_of(&place, press.pos));
                    }
                    menu
                })
            })
        });
        div()
            .flex_col()
            .flex_shrink_0()
            .gap(1.)
            .when(!group.title.is_empty(), |el| {
                el.child(title(kit, &group.title).px(10.))
            })
            .children(places)
    }

    pub fn show(&self, ui: &mut Ui, visible: bool) {
        show(ui, at(&self.root), Display::Flex, visible);
    }

    pub fn show_keys(&self, ui: &mut Ui) {
        let all = Message::OpenPalette { folders: false };
        for (key, message) in self.keys.iter().zip([all, Message::OpenSettings]) {
            ui.set_text(at(key), &self.kit.keys.label(&message));
        }
    }
    pub fn leave_room(&self, ui: &mut Ui) {
        let edge = PAD + self.kit.layout.gap();
        let room = beside_buttons(ui, edge) - edge;
        ui.set_style(at(&self.top), |s| {
            s.padding.left = LengthPercentage::Length(room);
        });
    }
    pub fn mark(&self, ui: &mut Ui, path: &Location) {
        let colors = &self.kit.colors;
        for (place, slot) in &self.places {
            let on = !path.is_nowhere() && place == path;
            ui.set_access(at(slot), |a| a.value = AccessValue::Toggled(on));
            ui.set_paint(at(slot), |p| {
                p.bg = if on {
                    self.kit.raised()
                } else {
                    Color::TRANSPARENT
                };
                p.text_color = Some(if on { colors.text } else { colors.muted });
            });
        }
    }
}

fn menu_of(place: &SidebarPlace, at: Point) -> Message {
    if place.kind == PlaceKind::Search {
        let name = place.label.clone();
        return Message::Saved(SavedAct::Menu { name, at });
    }
    let path = place.path.clone();
    Message::PlaceMenu { path, at }
}

fn name(kit: &Kit) -> El {
    let (from, to) = kit.colors.mark;
    div()
        .role(Role::Image)
        .access_label("Oryn")
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .pl(10.)
        .gap(1.)
        .child(kit.icon(Glyph::Mark, 19.).text_gradient(160., from, to))
        .child(
            kit.shape(Glyph::Letters)
                .w(35.2)
                .h(22.)
                .translate(0., 2.)
                .text_color(kit.colors.text),
        )
}

fn title(kit: &Kit, label: &str) -> El {
    text(label)
        .role(Role::Heading)
        .h(22.)
        .line_height(22.)
        .text_size(SMALL)
        .font_weight(FONT_SEMIBOLD)
        .text_color(kit.colors.dim)
}

fn item(kit: &Kit, icon: El, label: &str, note: &str, slot: &Slot, message: Message) -> El {
    kit.control(label, message)
        .h(if kit.soft { 36. } else { 30. })
        .px(10.)
        .gap(GAP)
        .hover_text_color(kit.colors.text)
        .child(icon)
        .child(line(label).flex_1())
        .child(
            text(note)
                .slot(slot)
                .whitespace_nowrap()
                .text_size(SMALL)
                .text_color(kit.colors.dim),
        )
}

fn disk(kit: &Kit, icon: El, label: &str, meter: &Meter, message: Message) -> El {
    let name = div()
        .h(30.)
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(GAP)
        .child(icon)
        .child(line(label).flex_1());
    kit.control(label, message)
        .slot(&meter.row)
        .flex_col()
        .style(|s| s.align_items = AlignItems::STRETCH)
        .px(10.)
        .hover_text_color(kit.colors.text)
        .child(name)
        .child(meter.el(kit))
}
