use std::borrow::Cow;

use organza::style::{Display, LengthPercentage};
use organza::{AccessValue, Color, El, FONT_SEMIBOLD, NodeId, PointerButton, Role, Slot, Ui, div};
use oryn_words::tr;

use crate::folder::Tab;
use crate::header::{GAP, Look, ROW, beside_buttons};
use crate::icons::Glyph;
use crate::kit::{CAPSULE, Kit, at, line, show};
use crate::location::Location;
use crate::message::Message;
const EDGE: f32 = 14.;

pub(crate) const TAB: f32 = 30.;
const WIDEST: f32 = 150.;
const ALONE: f32 = 64.;
const CLOSABLE: f32 = 84.;

pub(crate) struct Label<'a> {
    text: Cow<'a, str>,
    pinned: bool,
}

impl Label<'_> {
    pub fn of(tab: &Tab) -> Label<'_> {
        let pin = tab.pin.as_deref().map(Location::from);
        let text = match pin.as_ref().or(tab.sleeps_at()) {
            Some(location) => location.name().into(),
            None => tab.open.label().into(),
        };
        let pinned = tab.pin.is_some();
        Label { text, pinned }
    }
}

pub(crate) struct Strip {
    kit: Kit,
    look: Look,
    root: Slot,
    tabs: Slot,
    show_sidebar: Slot,
}

impl Strip {
    pub fn new(kit: Kit, look: Look) -> Strip {
        Strip {
            kit,
            look,
            root: Slot::default(),
            tabs: Slot::default(),
            show_sidebar: Slot::default(),
        }
    }
    pub fn el(&self, steps: Option<El>) -> El {
        let kit = &self.kit;
        let tabs = div()
            .slot(&self.tabs)
            .role(Role::Group)
            .access_label(tr!("Tabs"))
            .flex_row()
            .min_w_0()
            .overflow_x_scroll();
        let new = kit.icon_button(Glyph::Plus, 16., tr!("New tab"), Message::NewTab);
        let row = div()
            .slot(&self.root)
            .h(ROW)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(GAP);
        let row = match self.look {
            Look::Plain => row.px(kit.edge(12.)).children(steps).child(tabs.gap(4.)),
            Look::Capsules => {
                let sidebar = kit.icon_button(
                    Glyph::Sidebar,
                    17.,
                    tr!("Show sidebar"),
                    Message::ToggleSidebar,
                );
                row.px(kit.edge(EDGE))
                    .children(steps)
                    .child(
                        kit.capsule()
                            .slot(&self.show_sidebar)
                            .child(sidebar.rounded(15.)),
                    )
                    .child(match kit.soft {
                        true => tabs.gap(2.),
                        false => kit
                            .capsule()
                            .style(|s| s.flex_shrink = 1.)
                            .min_w_0()
                            .child(tabs.gap(2.)),
                    })
            }
        };
        kit.captions.end_row(kit, row.child(new))
    }
    pub fn leave_room(&self, ui: &mut Ui, beside_sidebar: bool) {
        if self.look == Look::Capsules {
            let edge = self.kit.edge(EDGE);
            let room = match beside_sidebar {
                true => edge,
                false => beside_buttons(ui, edge),
            };
            ui.set_style(at(&self.root), |s| {
                s.padding.left = LengthPercentage::Length(room);
            });
        }
    }
    pub fn offer_sidebar(&self, ui: &mut Ui, offer: bool) {
        if let Some(button) = self.show_sidebar.get() {
            show(ui, button, Display::Flex, offer);
        }
    }
    pub fn show(&self, ui: &mut Ui, list: NodeId, labels: &[Label], current: usize) {
        let strip = at(&self.tabs);
        ui.clear_children(strip);
        for (index, label) in labels.iter().enumerate() {
            let on = index == current;
            ui.append(strip, self.tab(list, index, label, on, labels.len() > 1));
        }
    }
    pub fn shows(&self, ui: &Ui, index: usize) -> bool {
        let strip = at(&self.tabs);
        let tab = ui
            .children(strip)
            .get(index)
            .and_then(|&tab| ui.bounds(tab));
        let (Some(tab), Some(view)) = (tab, ui.bounds(strip)) else {
            return false;
        };
        tab.x > view.x - 1. && tab.right() < view.right() + 1.
    }
    pub fn reveal(&self, ui: &mut Ui, index: usize) {
        if let Some(&tab) = ui.children(at(&self.tabs)).get(index) {
            ui.reveal(tab);
        }
    }

    fn tab(&self, list: NodeId, index: usize, label: &Label, on: bool, closes: bool) -> El {
        let Label { text, pinned } = label;
        let (kit, colors) = (&self.kit, &self.kit.colors);
        let (height, radius, fill) = match self.look {
            Look::Plain => (TAB, 8., colors.field),
            Look::Capsules if kit.soft => (CAPSULE, CAPSULE / 2., kit.raised()),
            Look::Capsules => (28., 14., colors.segment),
        };
        let closes = closes && !pinned;
        let name = match pinned {
            true => tr!("{tab}, pinned", tab = text),
            false => text.to_string(),
        };
        let inbox = kit.inbox.clone();
        let pick = kit
            .control(&name, Message::PickTab(index).in_pane(list))
            .access_value(AccessValue::Toggled(on))
            .hover_bg(Color::TRANSPARENT)
            .flex_1()
            .min_w_0()
            .h(height)
            .when(*pinned, |el| el.gap(6.).child(kit.icon(Glyph::Pin, 13.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .child(
                        line(&**text)
                            .when(!closes, |el| el.text_center())
                            .when(on, |el| el.font_weight(FONT_SEMIBOLD)),
                    )
                    .child(line(&**text).font_weight(FONT_SEMIBOLD).h(0.)),
            );
        let close = kit
            .icon_button(
                Glyph::Close,
                12.,
                &tr!("Close {tab}", tab = text),
                Message::CloseTab(index).in_pane(list),
            )
            .size(22.)
            .rounded(radius - 3.);
        div()
            .flex_row()
            .items_center()
            .min_w(if closes { CLOSABLE } else { ALONE })
            .max_w(WIDEST)
            .when(*pinned, |el| el.flex_shrink_0())
            .h(height)
            .pl(12.)
            .pr(if closes { 4. } else { 12. })
            .rounded(radius)
            .text_color(if on { colors.text } else { colors.muted })
            .bg(if on { fill } else { Color::TRANSPARENT })
            .child(pick)
            .on_press(move |ui, _, press| {
                let menu = press.button == PointerButton::Secondary;
                if menu {
                    let at = press.pos;
                    inbox.send(ui, Message::TabMenu { index, at }.in_pane(list));
                }
                menu
            })
            .when(closes, |el| el.child(close))
    }
}
