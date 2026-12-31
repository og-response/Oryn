//! The tabs.

use organza::style::{Display, LengthPercentage};
use organza::{AccessValue, Color, El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div};
use oryn_words::tr;

use crate::header::{Look, ROW, beside_buttons};
use crate::icons::Glyph;
use crate::kit::{Kit, at, line, show};
use crate::message::Message;

/// How far the row is from the left of the window.
const EDGE: f32 = 14.;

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

    /// The row, with the way back at its start if it is here.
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
            .gap(8.);
        let row = match self.look {
            Look::Plain => row.px(12.).children(steps).child(tabs.gap(4.)),
            Look::Capsules => {
                let sidebar = kit.icon_button(
                    Glyph::Sidebar,
                    17.,
                    tr!("Show sidebar"),
                    Message::ToggleSidebar,
                );
                row.px(EDGE)
                    .children(steps)
                    .child(
                        kit.capsule()
                            .slot(&self.show_sidebar)
                            .child(sidebar.rounded(15.)),
                    )
                    .child(
                        kit.capsule()
                            .style(|s| s.flex_shrink = 1.)
                            .min_w_0()
                            .child(tabs.gap(2.)),
                    )
            }
        };
        kit.captions.end_row(kit, row.child(new))
    }

    /// Leaves the buttons of macOS free, which are over the sidebar when there is one.
    pub fn leave_room(&self, ui: &mut Ui) {
        if self.look == Look::Capsules {
            let room = beside_buttons(ui, EDGE);
            ui.set_style(at(&self.root), |s| {
                s.padding.left = LengthPercentage::Length(room);
            });
        }
    }

    /// Offers the sidebar when it is hidden and has room.
    pub fn offer_sidebar(&self, ui: &mut Ui, offer: bool) {
        if let Some(button) = self.show_sidebar.get() {
            show(ui, button, Display::Flex, offer);
        }
    }

    /// Shows the tabs of the pane with this list of files, by their labels and
    /// with the one at `current` in front. One tab alone cannot be closed.
    pub fn show(&self, ui: &mut Ui, list: NodeId, labels: &[&str], current: usize) {
        let strip = at(&self.tabs);
        ui.clear_children(strip);
        for (index, label) in labels.iter().enumerate() {
            let on = index == current;
            ui.append(strip, self.tab(list, index, label, on, labels.len() > 1));
        }
    }

    /// Whether the whole tab at `index` is in view.
    pub fn shows(&self, ui: &Ui, index: usize) -> bool {
        let strip = at(&self.tabs);
        let tab = ui
            .children(strip)
            .get(index)
            .and_then(|&tab| ui.bounds(tab));
        let (Some(tab), Some(view)) = (tab, ui.bounds(strip)) else {
            return false;
        };
        // An edge may be rounded to a pixel.
        tab.x > view.x - 1. && tab.right() < view.right() + 1.
    }

    /// Scrolls to the tab at `index`, once the tabs are laid out.
    pub fn reveal(&self, ui: &mut Ui, index: usize) {
        if let Some(&tab) = ui.children(at(&self.tabs)).get(index) {
            ui.reveal(tab);
        }
    }

    fn tab(&self, list: NodeId, index: usize, label: &str, on: bool, closes: bool) -> El {
        let (kit, colors) = (&self.kit, &self.kit.colors);
        let (width, height, radius, fill) = match self.look {
            Look::Plain => (150., 30., 8., colors.field),
            Look::Capsules => (146., 28., 14., colors.segment),
        };
        let pick = kit
            .control(label, Message::PickTab(index).in_pane(list))
            .access_value(AccessValue::Toggled(on))
            .hover_bg(Color::TRANSPARENT)
            .flex_1()
            .min_w_0()
            .h(height)
            .child(
                line(label)
                    .flex_1()
                    .when(on, |el| el.font_weight(FONT_SEMIBOLD)),
            );
        let close = kit
            .icon_button(
                Glyph::Close,
                12.,
                &tr!("Close {tab}", tab = label),
                Message::CloseTab(index).in_pane(list),
            )
            .size(22.)
            .rounded(radius - 3.);
        div()
            .flex_row()
            .items_center()
            // When there is no room for more of them, they scroll.
            .w(width)
            .min_w(90.)
            .h(height)
            .pl(12.)
            .pr(4.)
            .rounded(radius)
            .text_color(if on { colors.text } else { colors.muted })
            .bg(if on { fill } else { Color::TRANSPARENT })
            .child(pick)
            .when(closes, |el| el.child(close))
    }
}
