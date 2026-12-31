//! The buttons of the toolbar: a new folder, the view, two panes and the
//! details. They are in a row or, on the left or right, in a column.

use organza::style::{AlignItems, Dimension, Display};
use organza::{AccessValue, AnchorAlign, Color, El, NodeId, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::header::Look;
use crate::icons::Glyph;
use crate::kit::{Kit, at, show};
use crate::message::Message;
use crate::settings::ToolbarPlace;
use crate::toolbar::HEIGHT;
use crate::view::Mode;

/// The width of the column, and of one with shortcuts.
const COLUMN: [f32; 2] = [52., 68.];
/// What the buttons that show a shortcut do.
const WITH_KEYS: [Message; 2] = [Message::NewFolder, Message::TogglePanes];

/// How much room the buttons take beside the files, with their shortcuts or without.
pub(crate) fn column(place: ToolbarPlace, keys: bool) -> f32 {
    if is_side(place) {
        COLUMN[usize::from(keys)]
    } else {
        0.
    }
}

fn is_side(place: ToolbarPlace) -> bool {
    matches!(place, ToolbarPlace::Left | ToolbarPlace::Right)
}

pub(crate) struct Tools {
    kit: Kit,
    look: Look,
    place: ToolbarPlace,
    /// What the buttons stand in at each [`ToolbarPlace`].
    spots: [Slot; 4],
    new: Slot,
    /// The button of the View panel, its icon and its word.
    view: Slot,
    view_icon: Slot,
    view_word: Slot,
    /// Where the View panel opens beside a column.
    beside: Slot,
    panes: Slot,
    /// The word on that button.
    panes_word: Slot,
    details: Slot,
    /// The shortcuts.
    keys: [Slot; 2],
    column: Slot,
}

impl Tools {
    /// The part without its buttons, which come with [`Tools::dress`].
    pub fn new(kit: Kit) -> Tools {
        Tools {
            kit,
            look: Look::Plain,
            place: ToolbarPlace::default(),
            spots: Default::default(),
            new: Slot::default(),
            view: Slot::default(),
            view_icon: Slot::default(),
            view_word: Slot::default(),
            beside: Slot::default(),
            panes: Slot::default(),
            panes_word: Slot::default(),
            details: Slot::default(),
            keys: Default::default(),
            column: Slot::default(),
        }
    }

    /// The room for the buttons at `place`. It is hidden while they are elsewhere.
    pub fn spot(&self, place: ToolbarPlace) -> El {
        div()
            .slot(&self.spots[place as usize])
            .flex_shrink_0()
            .flex_row()
            .hidden()
    }

    pub fn place(&self) -> ToolbarPlace {
        self.place
    }

    /// Builds the buttons at `place`, where they show nothing yet.
    pub fn dress(&mut self, ui: &mut Ui, look: Look, place: ToolbarPlace) {
        *self = Tools {
            look,
            place,
            spots: std::mem::take(&mut self.spots),
            ..Tools::new(self.kit.clone())
        };
        for spot in self.spots.iter().map(at) {
            ui.clear_children(spot);
            show(ui, spot, Display::Flex, false);
        }
        let spot = at(&self.spots[place as usize]);
        ui.append(spot, self.el());
        show(ui, spot, Display::Flex, true);
    }

    fn el(&self) -> El {
        let colors = &self.kit.colors;
        let plain = self.look == Look::Plain;
        match self.place {
            ToolbarPlace::Top => self.group(),
            ToolbarPlace::Bottom => {
                let row = div().flex_1().flex_row().items_center().child(self.group());
                if plain {
                    row.h(52.).px(12.).border_t(1.).border_color(colors.line)
                } else {
                    row.h(48.).px(14.)
                }
            }
            ToolbarPlace::Left | ToolbarPlace::Right => {
                let left = self.place == ToolbarPlace::Left;
                let column = div()
                    .slot(&self.column)
                    .flex_col()
                    .overflow_y_scroll()
                    .py(8.)
                    .border_color(colors.line)
                    .child(self.group());
                let column = match (plain, left) {
                    (true, true) => column.px(8.).border_r(1.),
                    (true, false) => column.px(8.).border_l(1.),
                    (false, true) => column.pl(14.),
                    (false, false) => column.pr(14.),
                };
                // The panel goes under this, and so beside the column.
                let beside = div().slot(&self.beside).absolute().top(0.).size(0.);
                let beside = if left {
                    beside.right(-8.)
                } else {
                    beside.left(-8.)
                };
                div().relative().flex_row().child(column).child(beside)
            }
        }
    }

    fn group(&self) -> El {
        let (kit, side) = (&self.kit, is_side(self.place));
        let group = match (self.look, side) {
            (Look::Plain, false) => div().flex_row().items_center().gap(8.),
            (Look::Plain, true) => div().flex_col().gap(4.),
            (Look::Capsules, false) => kit.capsule().gap(2.),
            (Look::Capsules, true) => kit
                .capsule()
                .style(|s| {
                    s.size.height = Dimension::Auto;
                    s.align_items = AlignItems::STRETCH;
                })
                .flex_col()
                .py(3.)
                .gap(2.),
        };
        let new = self
            .button(tr!("New folder"), Message::NewFolder)
            .slot(&self.new)
            .child(kit.icon(Glyph::Plus, 15.))
            .when(!side, |el| el.child(text(tr!("New")).whitespace_nowrap()))
            .child(self.key(0));
        let view = self
            .button(tr!("View"), Message::ToggleViewPanel)
            .slot(&self.view)
            .role(Role::PopUpButton)
            .child(kit.icon(Mode::default().glyph(), 16.).slot(&self.view_icon))
            .when(!side, |el| {
                el.child(text("").slot(&self.view_word).whitespace_nowrap())
                    .child(kit.icon(Glyph::Down, 12.))
            });
        let panes_key = self.key(1);
        let panes = if self.look == Look::Plain && !side {
            self.button(tr!("Two panes"), Message::TogglePanes)
                .child(kit.icon(Glyph::Panes, 17.))
                .child(
                    text(tr!("Two panes"))
                        .slot(&self.panes_word)
                        .whitespace_nowrap(),
                )
                .child(panes_key)
        } else {
            let button = self.icon_button(Glyph::Panes, tr!("Two panes"), Message::TogglePanes);
            if side {
                button.child(panes_key)
            } else {
                Kit::with_shortcut(button, panes_key)
            }
        };
        group
            .role(Role::Group)
            .access_label(tr!("Toolbar"))
            .flex_shrink_0()
            .child(new)
            .child(view)
            .child(panes.slot(&self.panes))
            .child(
                self.icon_button(Glyph::Details, tr!("Details"), Message::ToggleDetails)
                    .slot(&self.details),
            )
    }

    /// The shortcut on a button. In a column it is under the icon.
    fn key(&self, at: usize) -> El {
        let key = self.kit.shortcut(&WITH_KEYS[at]).slot(&self.keys[at]);
        key.when(is_side(self.place), |el| el.text_size(11.).line_height(14.))
    }

    /// A button with an icon and a word, on a field of its own or in a capsule.
    /// In a column it has the icon alone.
    fn button(&self, label: &str, message: Message) -> El {
        let (kit, plain) = (&self.kit, self.look == Look::Plain);
        let button = kit.control(label, message);
        let button = if plain {
            button.h(HEIGHT).rounded(9.)
        } else {
            button.h(30.).rounded(self.look.round(9.))
        };
        if is_side(self.place) {
            button
                .style(|s| s.size.height = Dimension::Auto)
                .min_h(if plain { HEIGHT } else { 30. })
                .py(5.)
                .flex_col()
                .justify_center()
                .gap(2.)
                .text_color(kit.colors.muted)
                .hover_text_color(kit.colors.text)
        } else {
            let button = button.gap(7.).px(11.);
            button.when(plain, |el| el.bg(kit.colors.field))
        }
    }

    fn icon_button(&self, glyph: Glyph, label: &str, message: Message) -> El {
        if is_side(self.place) {
            let icon = self.kit.icon(glyph, 17.);
            return self.button(label, message).child(icon);
        }
        self.kit
            .icon_button(glyph, 17., label, message)
            .rounded(self.look.round(7.))
    }

    /// Leaves out what a narrow window has no room for. `word` is the one on
    /// the button for two panes, and `keys` are the shortcuts.
    pub fn fit(&self, ui: &mut Ui, word: bool, keys: bool, panes: bool, details: bool) {
        for key in self.keys.iter().map(at) {
            show(ui, key, Display::Block, keys);
        }
        if let Some(node) = self.column.get() {
            let width = column(self.place, keys);
            ui.set_style(node, |s| s.size.width = Dimension::Length(width));
        }
        show(ui, at(&self.panes), Display::Flex, panes);
        if let Some(text) = self.panes_word.get() {
            show(ui, text, Display::Block, word);
        }
        show(ui, at(&self.details), Display::Flex, details);
    }

    pub fn show_keys(&self, ui: &mut Ui) {
        for (key, message) in self.keys.iter().zip(&WITH_KEYS) {
            ui.set_text(at(key), &self.kit.keys.label(message));
        }
    }

    /// Shows the button for a new folder, which has no place among files of many folders.
    pub fn offer_new(&self, ui: &mut Ui, on: bool) {
        show(ui, at(&self.new), Display::Flex, on);
    }

    /// Shows the name and the icon of the view, and whether there are two panes
    /// and the details are open.
    pub fn show_view(&self, ui: &mut Ui, mode: Mode, panes: bool, details: bool) {
        let (kit, label) = (&self.kit, mode.label());
        ui.set_access(at(&self.view), |a| {
            a.label = Some(tr!("View: {name}", name = label))
        });
        if let Some(word) = self.view_word.get() {
            ui.set_text(word, label);
        }
        if let Some(icon) = kit.icons.get(mode.glyph()) {
            ui.set_icon(at(&self.view_icon), icon);
        }
        let fill = match self.look {
            Look::Plain => kit.colors.field,
            Look::Capsules => kit.colors.segment,
        };
        for (slot, on) in [(&self.panes, panes), (&self.details, details)] {
            ui.set_access(at(slot), |a| a.value = AccessValue::Toggled(on));
            ui.set_paint(at(slot), |p| {
                p.bg = if on { fill } else { Color::TRANSPARENT };
                p.text_color = Some(if on {
                    kit.colors.text
                } else {
                    kit.colors.muted
                });
            });
        }
    }

    /// The node that the View panel opens at, and which of their edges are in line.
    pub fn view_anchor(&self) -> (NodeId, AnchorAlign) {
        match self.place {
            ToolbarPlace::Top => (at(&self.view), AnchorAlign::End),
            ToolbarPlace::Bottom => (at(&self.view), AnchorAlign::Start),
            ToolbarPlace::Left => (at(&self.beside), AnchorAlign::Start),
            ToolbarPlace::Right => (at(&self.beside), AnchorAlign::End),
        }
    }
}
