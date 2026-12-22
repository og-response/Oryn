//! What opens above the window: the View panel and the menus of the files.

use organza::taffy::style::Display;
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, NodeId, Overlay, Point, Role, Slot, Ui, div, point, text,
};

use crate::kit::{Kit, SMALL, Segments, at, show};
use crate::message::Message;
use crate::order::SortKey;
use crate::view::{ICON, Mode, RowHeight, VIEWS, View, ViewInfo};

const SORTS: [(&str, SortKey); 3] = [
    ("Name", SortKey::Name),
    ("Date", SortKey::Modified),
    ("Size", SortKey::Size),
];

/// Opens `panel` above the window. A press outside and Escape close it.
fn open(ui: &mut Ui, kit: &Kit, panel: El) -> NodeId {
    let dismiss = Box::new(kit.inbox.sends(Message::ClosePanel));
    ui.open_overlay(
        panel,
        Overlay {
            modal: true,
            on_dismiss: Some(dismiss),
            ..Default::default()
        },
    )
}

/// The View panel: the views, and the options of the one that is on.
pub(crate) struct ViewPanel {
    kit: Kit,
    pub node: NodeId,
    /// The tile of each view, and the part of its picture that has a colour.
    views: [(Slot, Slot); 6],
    sorts: Segments,
    rows: Segments,
    size: Slot,
    /// The line of options of the list and that of the grid.
    list: Slot,
    grid: Slot,
}

impl ViewPanel {
    const WIDTH: f32 = 396.;

    /// Opens the panel under `button`, with their right edges in line.
    pub fn open(ui: &mut Ui, kit: &Kit, button: NodeId, view: &View) -> ViewPanel {
        let under = ui.bounds(button).unwrap_or_default();
        let corner = point(
            (under.x + under.w - Self::WIDTH).max(8.),
            under.y + under.h + 8.,
        );
        let (sorts, rows, size) = (Segments::new(3), Segments::new(3), Slot::default());
        let (list, grid) = (Slot::default(), Slot::default());
        let views: [(Slot, Slot); 6] = Default::default();
        let mut tiles = VIEWS
            .iter()
            .zip(&views)
            .map(|(info, slots)| view_tile(kit, info, slots));
        let mut row = || div().flex_row().gap(6.).children(tiles.by_ref().take(3));
        let tiles = div().flex_col().gap(6.).child(row()).child(row());
        let heights = RowHeight::ALL.map(|(_, row)| Message::RowHeight(row));
        let sort = SORTS.map(|(_, key)| Message::Sort(key));
        let options = div()
            .flex_col()
            .gap(10.)
            .pt(12.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(option(kit, "Icon size", icon_size(kit, view.icon, &size)).slot(&grid))
            .child(option(kit, "Row height", rows.el(kit, "Row height", heights)).slot(&list))
            .child(option(kit, "Sort by", sorts.el(kit, "Sort by", sort)));
        let el = kit
            .panel("View", corner, 14.)
            .role(Role::Dialog)
            .w(Self::WIDTH)
            .p(12.)
            .flex_col()
            .gap(14.)
            .child(tiles)
            .child(options);
        let node = open(ui, kit, el);
        let panel = ViewPanel {
            kit: kit.clone(),
            node,
            views,
            sorts,
            rows,
            size,
            list,
            grid,
        };
        panel.show(ui, view);
        panel
    }

    /// Shows the view and the options as they are now.
    pub fn show(&self, ui: &mut Ui, view: &View) {
        for (info, slots) in VIEWS.iter().zip(&self.views) {
            self.mark(ui, slots, info.mode == Some(view.mode));
        }
        show(ui, at(&self.grid), Display::Flex, view.mode == Mode::Grid);
        show(ui, at(&self.list), Display::Flex, view.mode == Mode::List);
        ui.set_text(at(&self.size), &format!("{:.0}", view.icon));
        let rows = RowHeight::ALL
            .iter()
            .map(|&(label, row)| (label.into(), row == view.row));
        self.rows.show(ui, &self.kit, rows);
        let sorts = SORTS.iter().map(|&(label, key)| {
            let on = view.sort.key == key;
            (
                if on {
                    format!("{label} {}", view.sort.arrow())
                } else {
                    label.into()
                },
                on,
            )
        });
        self.sorts.show(ui, &self.kit, sorts);
    }

    fn mark(&self, ui: &mut Ui, (tile, tone): &(Slot, Slot), on: bool) {
        let colors = &self.kit.colors;
        let back = if on {
            colors.selected
        } else {
            Color::TRANSPARENT
        };
        ui.set_paint(at(tile), |p| {
            p.bg = back;
            p.border_color = if on {
                colors.accent
            } else {
                Color::TRANSPARENT
            };
        });
        ui.set_hover(at(tile), |h| {
            h.bg = Some(if on { back } else { colors.hover })
        });
        ui.set_text_color(at(tone), if on { colors.accent } else { colors.muted });
        ui.set_access(at(tile), |a| a.value = AccessValue::Toggled(on));
    }
}

fn view_tile(kit: &Kit, info: &ViewInfo, (tile, tone_slot): &(Slot, Slot)) -> El {
    let colors = &kit.colors;
    let (quiet, tone) = info.picture;
    let part = |glyph| kit.shape(glyph).absolute().left(0.).top(0.).size_full();
    let picture = div()
        .relative()
        .w(104.)
        .h(62.)
        .rounded(6.)
        .bg(colors.window)
        .border(1.)
        .border_color(colors.line)
        .child(part(quiet).text_color(colors.dim.opacity(0.55)))
        .child(part(tone).slot(tone_slot));
    kit.control(info.label, info.mode.map(Message::Show))
        .slot(tile)
        .flex_col()
        .flex_1()
        .gap(7.)
        .pt(8.)
        .px(8.)
        .pb(7.)
        .rounded(10.)
        .border(1.)
        .child(picture)
        .child(
            div()
                .flex_row()
                .justify_between()
                .w_full()
                .px(2.)
                .child(text(info.label).font_weight(FONT_SEMIBOLD))
                .child(text(info.key).text_color(colors.dim)),
        )
}

fn option(kit: &Kit, label: &str, control: El) -> El {
    div()
        .flex_row()
        .items_center()
        .gap(10.)
        .child(
            text(label)
                .w(92.)
                .flex_shrink_0()
                .text_color(kit.colors.muted),
        )
        .child(control)
}

fn icon_size(kit: &Kit, size: f32, shown: &Slot) -> El {
    let (least, most) = ICON;
    let inbox = kit.inbox.clone();
    let slider = kit
        .widgets
        .slider((size - least) / (most - least), move |ui, share| {
            inbox.send(
                ui,
                Message::IconSize((least + share * (most - least)).round()),
            );
        })
        .access_label("Icon size")
        .w(214.);
    div()
        .flex_row()
        .items_center()
        .gap(10.)
        .child(slider)
        .child(
            text("")
                .slot(shown)
                .w(44.)
                .text_right()
                .tabular_numbers()
                .text_color(kit.colors.dim),
        )
}

/// A line of a menu.
pub(crate) enum Item {
    Line,
    /// Words, the key that does the same, and what it does, if that is built.
    Act(&'static str, &'static str, Option<Message>),
    /// An act that takes files away.
    Danger(&'static str, &'static str),
}

const MENU_WIDTH: f32 = 264.;
const ITEM: f32 = 30.;

/// Opens a menu at `pointer`, or as near as the window has room for it.
pub(crate) fn open_menu(
    ui: &mut Ui,
    kit: &Kit,
    label: &str,
    pointer: Point,
    items: &[Item],
) -> NodeId {
    let height = 14.
        + items
            .iter()
            .map(|i| if matches!(i, Item::Line) { 13. } else { ITEM })
            .sum::<f32>();
    let view = ui.viewport();
    let corner = point(
        pointer.x.min(view.w - MENU_WIDTH - 8.).max(8.),
        pointer.y.min(view.h - height - 8.).max(8.),
    );
    let menu = kit
        .panel(label, corner, 12.)
        .role(Role::Menu)
        .w(MENU_WIDTH)
        .p(6.)
        .flex_col()
        .children(items.iter().map(|item| menu_item(kit, item)))
        .on_key(|ui, _, key| {
            match key.name.as_str() {
                "down" => ui.focus_next(),
                "up" => ui.focus_previous(),
                _ => return false,
            }
            true
        });
    open(ui, kit, menu)
}

fn menu_item(kit: &Kit, item: &Item) -> El {
    let colors = &kit.colors;
    let (label, key, message, ink) = match item {
        Item::Line => {
            return div()
                .px(10.)
                .py(6.)
                .flex_shrink_0()
                .child(div().h(1.).bg(colors.line));
        }
        Item::Act(label, key, message) => (label, key, message.clone(), colors.text),
        Item::Danger(label, key) => (label, key, None, colors.danger),
    };
    let works = message.is_some();
    let el = kit
        .control(label, message)
        .role(Role::MenuItem)
        .h(ITEM)
        .px(10.)
        .gap(10.)
        .text_color(ink)
        .child(text(*label).whitespace_nowrap().flex_1())
        .child(
            text(*key)
                .whitespace_nowrap()
                .text_size(SMALL)
                .text_color(colors.dim),
        );
    if works {
        let close = kit.inbox.sends(Message::ClosePanel);
        el.hover_bg(colors.selected)
            .focus_bg(colors.selected)
            .on_click(close)
    } else {
        el.hover_bg(Color::TRANSPARENT)
    }
}
