//! Back, forward, the path with the search in it, and how the files are shown.

use organza::taffy::prelude::Dimension;
use organza::taffy::style::Display;
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div, text, text_input,
};

use crate::folder::{Crumb, Open};
use crate::icons::Glyph;
use crate::kit::{Kit, at, line, show};
use crate::message::Message;
use crate::view::{Mode, View};

const HEIGHT: f32 = 34.;
/// The most folders of a path that are shown, in a wide window and in a narrow one.
const CRUMBS: [usize; 2] = [4, 1];
/// The width of the search, in a wide window and in a narrow one.
const SEARCH: [f32; 2] = [238., 160.];

pub(crate) struct Toolbar {
    kit: Kit,
    /// Back and Forward: one that works and one that does not, of which one is shown.
    back: [Slot; 2],
    forward: [Slot; 2],
    path: Slot,
    search: Slot,
    search_box: Slot,
    field: Slot,
    view: Slot,
    panes: Slot,
    details: Slot,
}

impl Toolbar {
    pub fn new(kit: Kit) -> Toolbar {
        Toolbar {
            kit,
            back: Default::default(),
            forward: Default::default(),
            path: Slot::default(),
            search: Slot::default(),
            search_box: Slot::default(),
            field: Slot::default(),
            view: Slot::default(),
            panes: Slot::default(),
            details: Slot::default(),
        }
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let step = |glyph, label: &str, message: Message, slots: &[Slot; 2]| {
            div()
                .flex_row()
                .child(
                    kit.icon_button(glyph, 18., label, Some(message))
                        .slot(&slots[0])
                        .hidden(),
                )
                .child(
                    kit.icon_button(glyph, 18., label, None)
                        .access_help("")
                        .slot(&slots[1]),
                )
        };
        let path = div()
            .flex_1()
            .min_w_0()
            .h(HEIGHT)
            .flex_row()
            .items_center()
            .gap(2.)
            .pl(6.)
            .pr(4.)
            .rounded(9.)
            .bg(kit.colors.field)
            .child(
                div()
                    .slot(&self.path)
                    .role(Role::Group)
                    .access_label("Path")
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex_row()
                    .items_center()
                    .gap(2.),
            )
            .child(
                div()
                    .slot(&self.search_box)
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .gap(8.)
                    .pl(8.)
                    .w(SEARCH[0])
                    .text_color(kit.colors.muted)
                    .child(kit.icon(Glyph::Search, 15.))
                    .child(
                        div()
                            .slot(&self.search)
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden(),
                    ),
            );
        let button = |glyph, size, label: &str| {
            kit.control(label, None)
                .gap(7.)
                .h(HEIGHT)
                .px(11.)
                .rounded(9.)
                .bg(kit.colors.field)
                .child(kit.icon(glyph, size))
                .child(text(label).whitespace_nowrap())
        };
        div()
            .h(52.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(8.)
            .px(12.)
            .border_b(1.)
            .border_color(kit.colors.line)
            .child(
                div()
                    .flex_row()
                    .flex_shrink_0()
                    .child(step(Glyph::Back, "Back", Message::Back, &self.back))
                    .child(step(
                        Glyph::Forward,
                        "Forward",
                        Message::Forward,
                        &self.forward,
                    )),
            )
            .child(path)
            .child(button(Glyph::Plus, 15., "New"))
            .child(div().slot(&self.view).flex_shrink_0())
            .child(button(Glyph::Panes, 17., "Two panes").slot(&self.panes))
            .child(
                kit.icon_button(Glyph::Details, 17., "Details", Some(Message::ToggleDetails))
                    .slot(&self.details),
            )
    }

    /// Leaves out what a narrow window has no room for.
    pub fn fit(&self, ui: &mut Ui, wide: bool) {
        show(ui, at(&self.panes), Display::Flex, wide);
        show(ui, at(&self.details), Display::Flex, wide);
        ui.set_style(at(&self.search_box), |s| {
            s.size.width = Dimension::length(SEARCH[usize::from(!wide)]);
        });
    }

    /// Shows the way to the folder that is open.
    pub fn show_path(&self, ui: &mut Ui, trail: &[Crumb], wide: bool) {
        let path = at(&self.path);
        ui.clear_children(path);
        let hidden = trail.len().saturating_sub(CRUMBS[usize::from(!wide)]);
        if hidden > 0 {
            ui.append(path, self.separator("… ›").pl(8.));
        }
        for (i, crumb) in trail.iter().enumerate().skip(hidden) {
            let last = i + 1 == trail.len();
            ui.append(path, self.crumb(crumb, last));
            if !last {
                ui.append(path, self.separator("›"));
            }
        }
    }

    /// Shows whether there is a way back and forward.
    pub fn show_steps(&self, ui: &mut Ui, back: bool, forward: bool) {
        for (slots, works) in [(&self.back, back), (&self.forward, forward)] {
            show(ui, at(&slots[0]), Display::Flex, works);
            show(ui, at(&slots[1]), Display::Flex, !works);
        }
    }

    fn crumb(&self, crumb: &Crumb, last: bool) -> El {
        let colors = &self.kit.colors;
        self.kit
            .control(&crumb.label, Some(Message::Visit(crumb.path.clone())))
            .h(26.)
            .px(8.)
            .min_w_0()
            .max_w(260.)
            .style(|s| s.flex_shrink = 1.)
            .text_color(if last { colors.text } else { colors.muted })
            .child(line(&crumb.label).when(last, |el| el.font_weight(FONT_SEMIBOLD)))
    }

    fn separator(&self, mark: &str) -> El {
        text(mark)
            .access_hidden()
            .whitespace_nowrap()
            .flex_shrink_0()
            .text_color(self.kit.colors.dim)
    }

    /// Puts a search field for the folder in place, with what was searched for in it.
    pub fn show_search(&self, ui: &mut Ui, open: &Open) {
        let (kit, inbox) = (&self.kit, self.kit.inbox.clone());
        let field = text_input(&open.filter)
            .slot(&self.field)
            .access_label("Search")
            .placeholder(&format!("Search {}", open.label()))
            .w_full()
            .h(26.)
            .px(6.)
            .py(4.)
            .rounded(7.)
            .text_color(kit.colors.text)
            .focus_ring(kit.colors.accent, 2., -1.)
            .on_change(move |ui, id| {
                let text = ui.input_text(id).unwrap_or_default().to_string();
                inbox.send(ui, Message::Filter(text));
            });
        ui.clear_children(at(&self.search));
        ui.append(at(&self.search), field);
    }

    pub fn focus_search(&self, ui: &mut Ui) {
        ui.focus(at(&self.field));
    }

    pub fn clear_search(&self, ui: &mut Ui) {
        ui.set_input_text(at(&self.field), "");
    }

    /// Shows the name and the icon of the view, and whether the details are open.
    pub fn show_view(&self, ui: &mut Ui, view: &View) {
        let kit = &self.kit;
        ui.clear_children(at(&self.view));
        ui.append(at(&self.view), view_button(kit, view.mode));
        let on = view.details;
        ui.set_access(at(&self.details), |a| a.value = AccessValue::Toggled(on));
        ui.set_paint(at(&self.details), |p| {
            p.bg = if on {
                kit.colors.field
            } else {
                Color::TRANSPARENT
            };
            p.text_color = Some(if on {
                kit.colors.text
            } else {
                kit.colors.muted
            });
        });
    }

    /// The button under which the View panel opens.
    pub fn view_button(&self) -> NodeId {
        at(&self.view)
    }
}

fn view_button(kit: &Kit, mode: Mode) -> El {
    kit.control(
        &format!("View: {}", mode.label()),
        Some(Message::ToggleViewPanel),
    )
    .role(Role::PopUpButton)
    .gap(7.)
    .h(HEIGHT)
    .px(11.)
    .rounded(9.)
    .bg(kit.colors.field)
    .child(kit.icon(mode.glyph(), 16.))
    .child(text(mode.label()).whitespace_nowrap())
    .child(kit.icon(Glyph::Down, 12.))
}
