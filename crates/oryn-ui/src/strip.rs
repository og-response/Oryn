//! The tabs.

use organza::style::Display;
use organza::{AccessValue, Color, Corners, El, FONT_SEMIBOLD, Role, Slot, Ui, div};

use crate::icons::Glyph;
use crate::kit::{Kit, at, line, show};
use crate::message::Message;

pub(crate) struct Strip {
    kit: Kit,
    tabs: Slot,
    show_sidebar: Slot,
}

impl Strip {
    pub fn new(kit: Kit) -> Strip {
        Strip {
            kit,
            tabs: Slot::default(),
            show_sidebar: Slot::default(),
        }
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let sidebar = kit
            .icon_button(
                Glyph::Sidebar,
                17.,
                "Show sidebar",
                Some(Message::ToggleSidebar),
            )
            .slot(&self.show_sidebar);
        div()
            .h(46.)
            .flex_shrink_0()
            .flex_row()
            .items_end()
            .gap(2.)
            .pl(8.)
            .pr(10.)
            .bg(kit.colors.side)
            .child(div().flex_shrink_0().pb(6.).child(sidebar))
            .child(
                div()
                    .slot(&self.tabs)
                    .role(Role::Group)
                    .access_label("Tabs")
                    .flex_row()
                    .gap(2.)
                    .min_w_0()
                    .overflow_x_scroll(),
            )
            .child(div().flex_shrink_0().pl(4.).pb(5.).child(kit.icon_button(
                Glyph::Plus,
                16.,
                "New tab",
                Some(Message::NewTab),
            )))
    }

    /// Offers the sidebar when it is hidden.
    pub fn offer_sidebar(&self, ui: &mut Ui, offer: bool) {
        show(ui, at(&self.show_sidebar), Display::Flex, offer);
    }

    /// Shows the tabs by their labels, with the one at `current` in front. One
    /// tab alone cannot be closed.
    pub fn show(&self, ui: &mut Ui, labels: &[&str], current: usize) {
        let strip = at(&self.tabs);
        ui.clear_children(strip);
        for (index, label) in labels.iter().enumerate() {
            let on = index == current;
            let tab = self.tab(index, label, on, labels.len() > 1);
            if let Some(tab) = ui.append(strip, tab).filter(|_| on) {
                // The lower edge joins the toolbar.
                ui.set_paint(tab, |p| {
                    p.radius = Corners {
                        tl: 9.,
                        tr: 9.,
                        br: 0.,
                        bl: 0.,
                    }
                });
            }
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

    fn tab(&self, index: usize, label: &str, on: bool, closes: bool) -> El {
        let (kit, colors) = (&self.kit, &self.kit.colors);
        let pick = kit
            .control(label, Some(Message::PickTab(index)))
            .access_value(AccessValue::Toggled(on))
            .hover_bg(Color::TRANSPARENT)
            .flex_1()
            .min_w_0()
            .h(38.)
            .child(
                line(label)
                    .flex_1()
                    .when(on, |el| el.font_weight(FONT_SEMIBOLD)),
            );
        let close = kit
            .icon_button(
                Glyph::Close,
                13.,
                &format!("Close {label}"),
                Some(Message::CloseTab(index)),
            )
            .size(22.);
        div()
            .flex_row()
            .items_center()
            // When there is no room for more of them, they scroll.
            .w(190.)
            .min_w(90.)
            .h(38.)
            .pl(14.)
            .pr(6.)
            .text_color(if on { colors.text } else { colors.muted })
            .bg(if on {
                colors.window
            } else {
                Color::TRANSPARENT
            })
            .child(pick)
            .when(closes, |el| el.child(close))
    }
}
