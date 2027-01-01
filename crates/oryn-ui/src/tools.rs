use organza::style::{AlignItems, Dimension, Display};
use organza::{AccessValue, AnchorAlign, Color, El, NodeId, Role, Slot, Ui, div, text};
use oryn_words::{tr, translated};

use crate::extras::{ExtraButton, Extras, Ready};
use crate::header::Look;
use crate::icons::Glyph;
use crate::kit::{Kit, at, enable, show};
use crate::message::Message;
use crate::settings::ToolbarPlace;
use crate::toolbar::HEIGHT;
use crate::view::Mode;

const COLUMN: [f32; 2] = [52., 68.];
const WITH_KEYS: [Message; 2] = [Message::NewFolder, Message::TogglePanes];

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
    extras: Extras,
    ready: [Option<Ready>; ExtraButton::ALL.len()],
    spots: [Slot; 4],
    new: Slot,
    view: Slot,
    view_icon: Slot,
    view_word: Slot,
    beside: Slot,
    panes: Slot,
    panes_word: Slot,
    details: Slot,
    extra: [Slot; ExtraButton::ALL.len()],
    extra_keys: [Slot; ExtraButton::ALL.len()],
    keys: [Slot; 2],
    column: Slot,
}

impl Tools {
    pub fn new(kit: Kit) -> Tools {
        Tools {
            kit,
            look: Look::Plain,
            place: ToolbarPlace::default(),
            extras: Extras::default(),
            ready: Default::default(),
            spots: Default::default(),
            new: Slot::default(),
            view: Slot::default(),
            view_icon: Slot::default(),
            view_word: Slot::default(),
            beside: Slot::default(),
            panes: Slot::default(),
            panes_word: Slot::default(),
            details: Slot::default(),
            extra: Default::default(),
            extra_keys: Default::default(),
            keys: Default::default(),
            column: Slot::default(),
        }
    }

    pub fn spot(&self, place: ToolbarPlace) -> El {
        div()
            .slot(&self.spots[place as usize])
            .flex_shrink_0()
            .flex_row()
            .hidden()
    }

    pub fn stands(&self, place: ToolbarPlace, extras: Extras) -> bool {
        self.place == place && self.extras == extras
    }

    pub fn dress(&mut self, ui: &mut Ui, look: Look, place: ToolbarPlace, extras: Extras) {
        *self = Tools {
            look,
            place,
            extras,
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
                    row.h(52.)
                        .px(self.kit.edge(12.))
                        .border_t(self.kit.rule())
                        .border_color(colors.line)
                } else {
                    row.h(48.).px(self.kit.edge(14.))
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
                    (true, true) => column.px(8.).border_r(self.kit.rule()),
                    (true, false) => column.px(8.).border_l(self.kit.rule()),
                    (false, true) => column.pl(14.),
                    (false, false) => column.pr(14.),
                };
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
            let label = tr!("Two panes");
            self.icon_with_key(Glyph::Panes, label, Message::TogglePanes, panes_key)
        };
        let extras = ExtraButton::ALL.into_iter();
        let extras = extras.filter(|&extra| self.extras.has(extra));
        group
            .role(Role::Group)
            .access_label(tr!("Toolbar"))
            .flex_shrink_0()
            .child(new)
            .child(view)
            .children(extras.map(|extra| self.extra(extra)))
            .child(panes.slot(&self.panes))
            .child(
                self.icon_button(Glyph::Details, tr!("Details"), Message::ToggleDetails)
                    .slot(&self.details),
            )
    }

    fn extra(&self, extra: ExtraButton) -> El {
        let (message, slot) = (extra.message(), &self.extra_keys[extra as usize]);
        let key = self.shortcut(&message, slot);
        self.icon_with_key(extra.glyph(), translated(extra.name()), message, key)
            .slot(&self.extra[extra as usize])
    }

    fn icon_with_key(&self, glyph: Glyph, label: &str, message: Message, key: El) -> El {
        let button = self.icon_button(glyph, label, message);
        if is_side(self.place) {
            button.child(key)
        } else {
            let plain = self.look == Look::Plain;
            Kit::with_shortcut(button, key).when(plain, |el| el.min_w(HEIGHT))
        }
    }

    fn key(&self, at: usize) -> El {
        self.shortcut(&WITH_KEYS[at], &self.keys[at])
    }

    fn shortcut(&self, message: &Message, slot: &Slot) -> El {
        let key = self.kit.shortcut(message).slot(slot);
        key.when(is_side(self.place), |el| el.text_size(11.).line_height(14.))
    }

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
        let button = self.kit.icon_button(glyph, 17., label, message);
        match self.look {
            Look::Plain => button.size(HEIGHT).rounded(9.),
            Look::Capsules => button.rounded(self.look.round(9.)),
        }
    }

    pub fn fit(&self, ui: &mut Ui, word: bool, keys: bool, panes: bool, details: bool) {
        self.show_keys(ui, keys);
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

    pub fn show_keys(&self, ui: &mut Ui, shown: bool) {
        let extras = ExtraButton::ALL.map(ExtraButton::message);
        let messages = WITH_KEYS.iter().chain(&extras);
        for (key, message) in self.keys.iter().chain(&self.extra_keys).zip(messages) {
            if let Some(key) = key.get() {
                let label = self.kit.keys.label(message);
                ui.set_text(key, &label);
                show(ui, key, Display::Block, shown && !label.is_empty());
            }
        }
    }

    pub fn offer_new(&self, ui: &mut Ui, on: bool) {
        show(ui, at(&self.new), Display::Flex, on);
    }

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
        for (slot, on) in [(&self.panes, panes), (&self.details, details)] {
            self.turn(ui, at(slot), on);
        }
    }

    fn turn(&self, ui: &mut Ui, button: NodeId, on: bool) {
        let colors = &self.kit.colors;
        let fill = match self.look {
            Look::Plain => colors.field,
            Look::Capsules => colors.segment,
        };
        ui.set_access(button, |a| a.value = AccessValue::Toggled(on));
        ui.set_paint(button, |p| {
            p.bg = if on { fill } else { Color::TRANSPARENT };
            p.text_color = Some(if on { colors.text } else { colors.muted });
        });
    }

    pub fn show_extras(&mut self, ui: &mut Ui, ready: impl Fn(ExtraButton) -> Ready) {
        for extra in ExtraButton::ALL {
            let Some(button) = self.extra[extra as usize].get() else {
                continue;
            };
            let now = ready(extra);
            if self.ready[extra as usize].replace(now) == Some(now) {
                continue;
            }
            enable(ui, button, now.works);
            if extra == ExtraButton::Together {
                self.turn(ui, button, now.on);
            }
        }
    }

    pub fn view_anchor(&self) -> (NodeId, AnchorAlign) {
        match self.place {
            ToolbarPlace::Top => (at(&self.view), AnchorAlign::End),
            ToolbarPlace::Bottom => (at(&self.view), AnchorAlign::Start),
            ToolbarPlace::Left => (at(&self.beside), AnchorAlign::Start),
            ToolbarPlace::Right => (at(&self.beside), AnchorAlign::End),
        }
    }
}
