//! The places on the left: home, favourites, disks, servers and tags. Below them
//! is the button for the settings.

use organza::style::{Display, LengthPercentage};
use organza::{AccessValue, Color, El, FONT_SEMIBOLD, PointerButton, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::carry::leads_to;
use crate::header::{ROW, beside_buttons};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, at, line, show};
use crate::message::Message;
use crate::tags::dot;

pub(crate) const WIDTH: f32 = 224.;
const PAD: f32 = 10.;
const ICON: f32 = 17.;

/// What a place is, for its icon.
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
    /// All files with a tag, which has this colour.
    Tag(u32),
}

/// A place in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarPlace {
    pub kind: PlaceKind,
    pub label: String,
    pub path: String,
    /// A word after the label, such as the size of a disk.
    pub note: String,
    /// Whether it is one of the Favourites, which the user can take away.
    pub pinned: bool,
}

/// Places under a title. The first group has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceGroup {
    pub title: String,
    pub places: Vec<SidebarPlace>,
}

impl PlaceKind {
    fn icon(self, kit: &Kit) -> El {
        let glyph = match self {
            PlaceKind::Home => Glyph::Home,
            PlaceKind::Desktop => Glyph::Desktop,
            PlaceKind::Documents => Glyph::Documents,
            PlaceKind::Downloads => Glyph::Downloads,
            PlaceKind::Pictures => Glyph::Pictures,
            PlaceKind::Folder => Glyph::Folder,
            PlaceKind::Disk => Glyph::Disk,
            PlaceKind::Server => Glyph::Server,
            PlaceKind::Tag(color) => {
                let place = div().size(ICON).flex_shrink_0().flex_row();
                return place.items_center().justify_center().child(dot(color));
            }
        };
        kit.icon(glyph, ICON)
    }
}

pub(crate) struct Sidebar {
    kit: Kit,
    root: Slot,
    /// The row that the buttons of macOS are over.
    top: Slot,
    groups: Slot,
    keys: [Slot; 2],
    /// The path of each place and its node.
    places: Vec<(String, Slot)>,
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
            item(&kit, kit.icon(glyph, ICON), label, &note, key, message)
        });
        let below: Vec<El> = below.collect();
        let hide = kit.icon_button(
            Glyph::Sidebar,
            17.,
            tr!("Hide sidebar"),
            Message::ToggleSidebar,
        );
        div()
            .slot(&self.root)
            .role(Role::Group)
            .access_label(tr!("Places"))
            .w(WIDTH)
            .flex_shrink_0()
            .flex_col()
            .px(PAD)
            .pb(10.)
            .bg(kit.colors.side)
            .border_r(1.)
            .border_color(kit.colors.line)
            .text_color(kit.colors.muted)
            .child(
                kit.captions.moves_window(
                    div()
                        .slot(&self.top)
                        .h(ROW)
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
                    .pt(6.)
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
            )
    }

    /// Shows other places.
    pub fn fill(&mut self, ui: &mut Ui, groups: &[PlaceGroup]) {
        let list = at(&self.groups);
        ui.clear_children(list);
        for group in self.groups(groups) {
            ui.append(list, group);
        }
    }

    fn groups(&mut self, groups: &[PlaceGroup]) -> Vec<El> {
        let kit = self.kit.clone();
        self.places.clear();
        groups.iter().map(|group| self.group(&kit, group)).collect()
    }

    fn group(&mut self, kit: &Kit, group: &PlaceGroup) -> El {
        let places = group.places.iter().map(|place| {
            let slot = Slot::default();
            self.places.push((place.path.clone(), slot.clone()));
            let visit = Message::Visit(place.path.clone());
            let (label, note) = (&place.label, &place.note);
            let icon = place.kind.icon(kit);
            let item = item(kit, icon, label, note, &Slot::default(), visit);
            let item = match place.kind {
                PlaceKind::Server | PlaceKind::Tag(_) => item,
                _ => leads_to(item, &kit.inbox, &place.label, &place.path),
            };
            let (inbox, path) = (kit.inbox.clone(), place.path.clone());
            item.slot(&slot).when(place.pinned, |el| {
                el.on_press(move |ui, _, press| {
                    let menu = press.button == PointerButton::Secondary;
                    if menu {
                        let (path, at) = (path.clone(), press.pos);
                        inbox.send(ui, Message::PlaceMenu { path, at });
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

    /// Leaves the buttons of macOS free.
    pub fn leave_room(&self, ui: &mut Ui) {
        let room = beside_buttons(ui, PAD) - PAD;
        ui.set_style(at(&self.top), |s| {
            s.padding.left = LengthPercentage::Length(room);
        });
    }

    /// Marks the place at `path` as the one that is open.
    pub fn mark(&self, ui: &mut Ui, path: &str) {
        let colors = &self.kit.colors;
        for (place, slot) in &self.places {
            let on = place == path;
            ui.set_access(at(slot), |a| a.value = AccessValue::Toggled(on));
            ui.set_paint(at(slot), |p| {
                p.bg = if on { colors.field } else { Color::TRANSPARENT };
                p.text_color = Some(if on { colors.text } else { colors.muted });
            });
        }
    }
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
        .h(30.)
        .px(10.)
        .gap(10.)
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
