//! The View panel.

use organza::style::Display;
use organza::{
    AccessValue, Anchor, AnchorAlign, Color, El, FONT_SEMIBOLD, NodeId, Overlay, Role, Slot, Ui,
    div, text,
};
use organza_files::SortKey;
use oryn_words::{later, tr, translated};

use crate::kit::{Kit, Segments, at, show};
use crate::message::Message;
use crate::view::{FileView, ICON, Mode, RowHeight, VIEWS, ViewInfo, sort_arrow};

const SORTS: [(&str, SortKey); 3] = [
    (later!("Name"), SortKey::Name),
    (later!("Date"), SortKey::Modified),
    (later!("Size"), SortKey::Size),
];

const OWN: [(&str, bool); 2] = [
    (later!("All folders"), false),
    (later!("This folder"), true),
];

/// The View panel: the views, and the options of the one that is on.
pub(crate) struct ViewPanel {
    kit: Kit,
    pub node: NodeId,
    /// The tile of each view, and the part of its picture that has a colour.
    views: [(Slot, Slot); VIEWS.len()],
    sorts: Segments,
    rows: Segments,
    shown: Segments,
    own: Segments,
    whose: Slot,
    size: Slot,
    /// The line of options of the list and that of the grid.
    list: Slot,
    grid: Slot,
}

impl ViewPanel {
    const WIDTH: f32 = 416.;

    /// Opens the panel at `node`, under it or above it, with the edges in line that `align` says.
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        (node, align): (NodeId, AnchorAlign),
        view: &FileView,
    ) -> ViewPanel {
        let (sorts, rows, size) = (Segments::new(3), Segments::new(3), Slot::default());
        let (shown, own, whose) = (Segments::new(2), Segments::new(OWN.len()), Slot::default());
        let (list, grid) = (Slot::default(), Slot::default());
        let views: [(Slot, Slot); VIEWS.len()] = Default::default();
        let tiles = VIEWS
            .iter()
            .zip(&views)
            .map(|(info, slots)| view_tile(kit, info, slots));
        let tiles = div().flex_row().gap(6.).children(tiles);
        let heights = RowHeight::ALL.map(Message::RowHeight);
        let sort = SORTS.map(|(_, key)| Message::Sort(key));
        let options = div()
            .flex_col()
            .gap(7.)
            .pt(12.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(option(kit, tr!("Icon size"), icon_size(kit, view.icon, &size)).slot(&grid))
            .child(
                option(
                    kit,
                    tr!("Row height"),
                    rows.el(kit, tr!("Row height"), heights),
                )
                .slot(&list),
            )
            .child(option(
                kit,
                tr!("Sort by"),
                sorts.el(kit, tr!("Sort by"), sort),
            ))
            .child(option(
                kit,
                tr!("Show"),
                shown.el(
                    kit,
                    tr!("Show"),
                    [Message::ToggleHidden, Message::ToggleGroups],
                ),
            ))
            .child(
                option(
                    kit,
                    tr!("View for"),
                    own.el(
                        kit,
                        tr!("View for"),
                        OWN.map(|(_, own)| Message::OwnView(own)),
                    ),
                )
                .slot(&whose),
            );
        let el = kit
            .panel(tr!("View"), 14.)
            .role(Role::Dialog)
            .w(Self::WIDTH)
            .p(12.)
            .flex_col()
            .gap(14.)
            .child(tiles)
            .child(options);
        let overlay = Overlay {
            modal: true,
            // A press outside and Escape.
            on_dismiss: Some(Box::new(kit.inbox.sends(Message::ClosePanel))),
            anchor: Some(Anchor {
                node,
                gap: 8.,
                align,
                match_width: false,
            }),
            ..Default::default()
        };
        let node = ui.open_overlay(el, overlay);
        ViewPanel {
            kit: kit.clone(),
            node,
            views,
            sorts,
            rows,
            shown,
            own,
            whose,
            size,
            list,
            grid,
        }
    }

    /// Shows the view and the options as they are now.
    pub fn show(&self, ui: &mut Ui, view: &FileView, own: Option<bool>) {
        for (info, slots) in VIEWS.iter().zip(&self.views) {
            self.mark(ui, slots, info.mode == view.mode);
        }
        show(ui, at(&self.grid), Display::Flex, view.mode == Mode::Grid);
        show(ui, at(&self.list), Display::Flex, view.mode != Mode::Grid);
        ui.set_text(at(&self.size), &format!("{:.0}", view.icon));
        let rows = RowHeight::ALL
            .iter()
            .map(|&row| (row.label().into(), row == view.row));
        self.rows.show(ui, &self.kit, rows);
        let shown = [
            (tr!("Hidden files").into(), view.hidden),
            (tr!("Buttons for types").into(), view.groups),
        ];
        self.shown.show(ui, &self.kit, shown);
        show(ui, at(&self.whose), Display::Flex, own.is_some());
        let whose = OWN.iter();
        let whose = whose.map(|&(label, on)| (translated(label).into(), Some(on) == own));
        self.own.show(ui, &self.kit, whose);
        let sorts = SORTS.iter().map(|&(label, key)| {
            let on = view.sort.key == key;
            (
                if on {
                    format!("{} {}", translated(label), sort_arrow(view.sort))
                } else {
                    translated(label).into()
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
    kit.control(info.mode.label(), Message::Show(info.mode))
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
                .child(text(info.mode.label()).font_weight(FONT_SEMIBOLD))
                .child(text(kit.keys.label(&Message::Show(info.mode))).text_color(colors.dim)),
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
        .access_label(tr!("Icon size"))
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
