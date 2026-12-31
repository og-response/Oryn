//! The controls the parts of the window are made of.

use organza::style::{AlignContent, Dimension, Display};
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div, icon as icon_el, point,
    span, text,
};
use oryn_words::tr;

use crate::icons::{Glyph, Icons};
use crate::message::{Inbox, Message};
use crate::shortcuts::Keymap;
use crate::theme::{Accent, Palette, SHADOW, Theme, VEIL};
use crate::title_bar::Captions;

/// The text size of the window, and of what is smaller.
pub(crate) const TEXT: f32 = 13.;
pub(crate) const SMALL: f32 = 12.;
const LINE: f32 = 18.;
const FONT_NORMAL: u16 = 400;
/// How much is left of a control that is off, such as Back when there is no way back.
const OFF: f32 = 0.4;

/// What every part needs to build its controls.
#[derive(Clone)]
pub(crate) struct Kit {
    pub colors: Palette,
    pub icons: Icons,
    pub inbox: Inbox,
    pub keys: Keymap,
    pub widgets: organza_widgets::Theme,
    /// How a context menu looks.
    pub menus: organza_widgets::Theme,
    pub captions: Captions,
}

const SWATCH: f32 = 26.;

impl Kit {
    pub fn new(
        (theme, accent): (Theme, Accent),
        icons: Icons,
        inbox: Inbox,
        keys: Keymap,
        captions: Captions,
    ) -> Kit {
        let colors = theme.palette(accent);
        let base = match theme {
            Theme::Dark => organza_widgets::Theme::dark(),
            Theme::Light => organza_widgets::Theme::light(),
        };
        let widgets = organza_widgets::Theme {
            background: colors.window,
            surface: colors.accent,
            border: colors.segment,
            text: colors.text,
            muted: colors.dim,
            accent: colors.accent,
            on_accent: Color::WHITE,
            hover: colors.hover,
            pressed: colors.hover,
            focus: colors.accent,
            danger: colors.danger,
            radius: 7.,
            text_size: TEXT,
            ..base
        };
        let menus = organza_widgets::Theme {
            surface: colors.panel,
            border: colors.line,
            hover: colors.selected,
            pressed: colors.selected,
            ..widgets.clone()
        };
        Kit {
            colors,
            icons,
            inbox,
            keys,
            widgets,
            menus,
            captions,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Kit {
        let text = Box::new(organza::text::FakeText::default());
        let mut ui = Ui::new(text, organza::size(100., 100.), 1., div());
        Kit::new(
            Default::default(),
            Icons::new(&mut ui),
            Inbox::default(),
            Keymap::default(),
            Captions::new(crate::title_bar::TitleBar::HERE, false),
        )
    }

    /// A control that sends `message`.
    pub fn control(&self, label: &str, message: Message) -> El {
        self.button(label, self.inbox.sends(message))
    }

    /// A control that does `act`.
    pub fn button(&self, label: &str, act: impl FnMut(&mut Ui, NodeId) + 'static) -> El {
        div()
            .role(Role::Button)
            .access_label(label)
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .rounded(7.)
            .focus_ring(self.colors.accent, 2., -2.)
            .focusable()
            .hover_bg(self.colors.hover)
            .on_click(act)
    }

    /// A square button with an icon of `size`.
    pub fn icon_button(&self, glyph: Glyph, size: f32, label: &str, message: Message) -> El {
        self.control(label, message)
            .justify_center()
            .w(32.)
            .h(30.)
            .text_color(self.colors.muted)
            .hover_text_color(self.colors.text)
            .child(self.icon(glyph, size))
    }

    pub fn swatch(&self, label: &str, color: Color, message: Message) -> El {
        self.control(label, message)
            .size(SWATCH)
            .rounded_full()
            .border(3.)
            .border_color(self.colors.panel)
            .bg(color)
            .hover_bg(color)
            .focus_ring(self.colors.accent, 2., 2.)
    }

    pub fn choose_swatch(&self, ui: &mut Ui, swatch: NodeId, on: bool) {
        ui.set_access(swatch, |a| a.value = AccessValue::Toggled(on));
        let ring = match on {
            true => self.colors.text,
            false => self.colors.panel,
        };
        ui.set_paint(swatch, |p| p.border_color = ring);
    }

    /// A button with a word on it, and the key that does the same after it.
    pub fn text_button(&self, label: &str, key: &str, message: Message) -> El {
        self.control(label, message)
            .gap(7.)
            .h(28.)
            .px(10.)
            .child(text(label).whitespace_nowrap())
            .when(!key.is_empty(), |el| {
                el.child(text(key).whitespace_nowrap().text_color(self.colors.dim))
            })
    }

    /// An icon button that gets wider while its `shortcut` shows.
    pub fn with_shortcut(button: El, shortcut: El) -> El {
        button
            .style(|s| s.size.width = Dimension::Auto)
            .min_w(32.)
            .px(7.)
            .gap(5.)
            .child(shortcut)
    }

    /// The key that does the same as the button it is on, hidden at first.
    pub fn shortcut(&self, message: &Message) -> El {
        text(self.keys.label(message))
            .whitespace_nowrap()
            .text_color(self.colors.dim)
            .hidden()
    }

    pub fn icon(&self, glyph: Glyph, size: f32) -> El {
        self.shape(glyph).size(size)
    }

    /// An outline without a size of its own.
    pub fn shape(&self, glyph: Glyph) -> El {
        self.icons
            .get(glyph)
            .map_or_else(div, icon_el)
            .flex_shrink_0()
    }

    /// A round box for controls that belong together.
    pub fn capsule(&self) -> El {
        div()
            .h(36.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .px(3.)
            .rounded(18.)
            .bg(self.colors.side)
            .border(1.)
            .border_color(self.colors.line)
    }

    pub fn veil(&self, space: f32) -> El {
        let veil = div()
            .absolute()
            .left(0.)
            .top(0.)
            .size_full()
            .p(space)
            .pt(self.captions.height().max(space))
            .bg(VEIL);
        self.captions.over(self, veil)
    }

    /// A box above the window.
    pub fn panel(&self, label: &str, radius: f32) -> El {
        div()
            .access_label(label)
            .text_size(TEXT)
            .line_height(LINE)
            .text_color(self.colors.text)
            .bg(self.colors.panel)
            .border(1.)
            .border_color(self.colors.line)
            .rounded(radius)
            .shadow(SHADOW, point(0., 24.), 70., 0.)
    }
}

/// A row of choices of which one is on.
pub(crate) struct Segments {
    /// The buttons and the words on them.
    choices: Vec<(Slot, Slot)>,
}

impl Segments {
    pub fn new(count: usize) -> Segments {
        Segments {
            choices: (0..count).map(|_| Default::default()).collect(),
        }
    }

    /// The row, with a message for each choice. [`Segments::show`] gives it its words.
    pub fn el(&self, kit: &Kit, label: &str, messages: impl IntoIterator<Item = Message>) -> El {
        let choices = self
            .choices
            .iter()
            .zip(messages)
            .map(|((button, words), message)| {
                kit.control("", message)
                    .slot(button)
                    .h(28.)
                    .px(12.)
                    .child(text("").slot(words).whitespace_nowrap())
            });
        div()
            .role(Role::Group)
            .access_label(label)
            .flex_row()
            .gap(2.)
            .p(1.)
            .rounded(9.)
            .border(1.)
            .border_color(kit.colors.line)
            .bg(kit.colors.field)
            .children(choices)
    }

    /// Writes the words on the choices and marks the one that is on.
    pub fn show(&self, ui: &mut Ui, kit: &Kit, words: impl IntoIterator<Item = (String, bool)>) {
        for ((button, text), (label, on)) in self.choices.iter().zip(words) {
            let weight = if on { FONT_SEMIBOLD } else { FONT_NORMAL };
            ui.set_rich_text(at(text), [span(&label).font_weight(weight)]);
            ui.set_access(at(button), |a| {
                a.label = Some(label);
                a.value = AccessValue::Toggled(on);
            });
            ui.set_paint(at(button), |p| {
                p.bg = if on {
                    kit.colors.segment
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
    }
}

/// A switch that is on or off. It shows what it is told to, and a press only
/// sends its message.
#[derive(Default)]
pub(crate) struct Switch {
    track: Slot,
}

impl Switch {
    /// The switch, with more about it for a screen reader.
    pub fn el(&self, kit: &Kit, label: &str, help: &str, message: Message) -> El {
        kit.control(label, message)
            .slot(&self.track)
            .role(Role::Switch)
            .access_help(help)
            .w(44.)
            .h(24.)
            .px(3.)
            .rounded(12.)
            .focus_ring(kit.colors.accent, 2., 2.)
            .child(div().size(18.).rounded_full().bg(Color::WHITE))
    }

    pub fn show(&self, ui: &mut Ui, kit: &Kit, on: bool) {
        let track = at(&self.track);
        let color = if on { kit.colors.fill } else { kit.colors.dim };
        ui.set_access(track, |a| a.value = AccessValue::Toggled(on));
        ui.set_paint(track, |p| p.bg = color);
        ui.set_hover(track, |h| h.bg = Some(color.opacity(0.9)));
        ui.set_style(track, |s| {
            s.justify_content = if on {
                AlignContent::FLEX_END
            } else {
                AlignContent::FLEX_START
            };
        });
    }
}

/// Whether a box is ticked. It is ticked partly when that is so for some of
/// the files that it stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ticked {
    Yes,
    Partly,
    No,
}

/// A box to tick, with its name after it.
#[derive(Default)]
pub(crate) struct Tick {
    row: Slot,
    words: Slot,
    square: Slot,
    whole: Slot,
    part: Slot,
}

impl Tick {
    pub fn el(&self, kit: &Kit, label: &str, message: Message) -> El {
        let mark = |glyph, slot| kit.icon(glyph, 14.).slot(slot).hidden();
        let square = div()
            .slot(&self.square)
            .size(18.)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .justify_center()
            .rounded(5.)
            .border(1.)
            .text_color(Color::WHITE)
            .child(mark(Glyph::Check, &self.whole))
            .child(mark(Glyph::Dash, &self.part));
        kit.control(label, message)
            .slot(&self.row)
            .role(Role::CheckBox)
            .gap(8.)
            .py(2.)
            .pr(6.)
            .hover_bg(Color::TRANSPARENT)
            .focus_ring(kit.colors.accent, 2., 2.)
            .child(square)
            .child(line(label).slot(&self.words).access_hidden())
    }

    pub fn name(&self, ui: &mut Ui, label: &str) {
        ui.set_text(at(&self.words), label);
        ui.set_access(at(&self.row), |a| a.label = Some(label.into()));
    }

    pub fn label(&self, ui: &mut Ui, label: &str) {
        ui.set_access(at(&self.row), |a| a.label = Some(label.into()));
    }

    pub fn help(&self, ui: &mut Ui, words: &str) {
        ui.set_access(at(&self.row), |a| a.help = Some(words.into()));
    }

    pub fn show(&self, ui: &mut Ui, kit: &Kit, ticked: Ticked) {
        let (yes, partly) = (ticked == Ticked::Yes, ticked == Ticked::Partly);
        show(ui, at(&self.whole), Display::Block, yes);
        show(ui, at(&self.part), Display::Block, partly);
        let (fill, edge) = match ticked {
            Ticked::No => (kit.colors.field, kit.colors.dim),
            _ => (kit.colors.fill, kit.colors.fill),
        };
        ui.set_paint(at(&self.square), |p| {
            p.bg = fill;
            p.border_color = edge;
        });
        ui.set_access(at(&self.row), |a| {
            a.value = AccessValue::Toggled(yes);
            a.help = partly.then(|| tr!("Only some of the files have it").into());
        });
    }
}

/// The node of a slot. Every slot of a part is given to an element that is
/// mounted together with the part.
pub(crate) fn at(slot: &Slot) -> NodeId {
    slot.get().expect("the element of the slot is mounted")
}

/// A text of one line that ends in an ellipsis when it does not fit.
pub(crate) fn line(content: impl Into<String>) -> El {
    text(content)
        .whitespace_nowrap()
        .truncate()
        .min_w_0()
        .overflow_hidden()
}

/// Words that only a screen reader says, when [`announce`] changes them.
pub(crate) fn announcer(slot: &Slot) -> El {
    text("")
        .slot(slot)
        .role(Role::Status)
        .access_label("")
        .absolute()
        .size(1.)
        .opacity(0.)
}

pub(crate) fn announce(ui: &mut Ui, slot: &Slot, words: &str) {
    ui.set_access(at(slot), |a| a.label = Some(words.into()));
}

/// Turns a control on or off. One that is off is faint and takes no press.
pub(crate) fn enable(ui: &mut Ui, id: NodeId, on: bool) {
    ui.set_disabled(id, !on);
    ui.set_opacity(id, if on { 1. } else { OFF });
}

/// Shows or hides a node. A hidden node takes no room.
pub(crate) fn show(ui: &mut Ui, id: NodeId, shown: Display, visible: bool) {
    let display = if visible { shown } else { Display::None };
    if ui.style(id).is_some_and(|s| s.display != display) {
        ui.set_style(id, |s| s.display = display);
    }
}

/// The root of the window: its size, its colours and its text.
pub(crate) fn page(colors: &Palette) -> El {
    div()
        .size_full()
        .flex_row()
        .bg(colors.window)
        .text_size(TEXT)
        .line_height(LINE)
        .text_color(colors.text)
}

#[cfg(test)]
mod tests {
    use organza::size;
    use organza::text::FakeText;

    use super::*;
    use crate::settings::Turn;
    use crate::title_bar::TitleBar;

    #[test]
    fn a_switch_has_its_colour_and_its_knob_on_the_side_of_its_state() {
        for theme in [Theme::Dark, Theme::Light] {
            let text = Box::new(FakeText::default());
            let mut ui = Ui::new(text, size(200., 100.), 1., div().size_full());
            let kit = Kit::new(
                (theme, Accent::default()),
                Icons::new(&mut ui),
                Inbox::default(),
                Keymap::default(),
                Captions::new(TitleBar::HERE, false),
            );
            let switch = Switch::default();
            let el = switch.el(&kit, "Switch", "", Message::Turn(Turn::Updates));
            ui.append(ui.root(), el);
            for on in [true, false, true] {
                switch.show(&mut ui, &kit, on);
                ui.prepare();
                let track = at(&switch.track);
                let color = if on { kit.colors.fill } else { kit.colors.dim };
                assert_eq!(ui.paint(track).map(|p| p.bg), Some(color));
                let knob = ui.children(track)[0];
                let middle = |node| ui.bounds(node).expect("it is laid out").center().x;
                assert_eq!(middle(knob) > middle(track), on);
            }
        }
    }
}
