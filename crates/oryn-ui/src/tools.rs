//! The buttons of the toolbar: a new folder, the view, two panes and the details.

use organza::style::Display;
use organza::{AccessValue, Color, El, NodeId, Role, Slot, Ui, div, text};

use crate::header::Look;
use crate::icons::Glyph;
use crate::kit::{Kit, at, show};
use crate::message::Message;
use crate::toolbar::HEIGHT;
use crate::view::Mode;

pub(crate) struct Tools {
    kit: Kit,
    look: Look,
    /// The button of the View panel, its icon and its word.
    view: Slot,
    view_icon: Slot,
    view_word: Slot,
    panes: Slot,
    /// The word on that button, beside the sidebar.
    panes_word: Slot,
    details: Slot,
}

impl Tools {
    pub fn new(kit: Kit, look: Look) -> Tools {
        Tools {
            kit,
            look,
            view: Slot::default(),
            view_icon: Slot::default(),
            view_word: Slot::default(),
            panes: Slot::default(),
            panes_word: Slot::default(),
            details: Slot::default(),
        }
    }

    pub fn el(&self) -> El {
        let kit = &self.kit;
        let new = self
            .button("New folder", Message::NewFolder)
            .child(kit.icon(Glyph::Plus, 15.))
            .child(text("New").whitespace_nowrap());
        let details = kit
            .icon_button(Glyph::Details, 17., "Details", Message::ToggleDetails)
            .rounded(self.look.round(7.))
            .slot(&self.details);
        let panes = match self.look {
            Look::Plain => self
                .button("Two panes", Message::TogglePanes)
                .child(kit.icon(Glyph::Panes, 17.))
                .child(text("Two panes").slot(&self.panes_word).whitespace_nowrap()),
            Look::Capsules => kit
                .icon_button(Glyph::Panes, 17., "Two panes", Message::TogglePanes)
                .rounded(self.look.round(7.)),
        };
        let row = match self.look {
            Look::Plain => div().flex_shrink_0().flex_row().items_center().gap(8.),
            Look::Capsules => kit.capsule().gap(2.),
        };
        row.child(new)
            .child(self.view_el())
            .child(panes.slot(&self.panes))
            .child(details)
    }

    /// A button with an icon and a word, on a field of its own or in a capsule.
    fn button(&self, label: &str, message: Message) -> El {
        let button = self.kit.control(label, message).gap(7.).px(11.);
        match self.look {
            Look::Plain => button.h(HEIGHT).rounded(9.).bg(self.kit.colors.field),
            Look::Capsules => button.h(30.).rounded(self.look.round(9.)),
        }
    }

    fn view_el(&self) -> El {
        let kit = &self.kit;
        self.button("View", Message::ToggleViewPanel)
            .slot(&self.view)
            .role(Role::PopUpButton)
            .child(kit.icon(Mode::default().glyph(), 16.).slot(&self.view_icon))
            .child(text("").slot(&self.view_word).whitespace_nowrap())
            .child(kit.icon(Glyph::Down, 12.))
    }

    /// Leaves out what a narrow window has no room for. `word` is the one on
    /// the button for two panes.
    pub fn fit(&self, ui: &mut Ui, word: bool, panes: bool, details: bool) {
        show(ui, at(&self.panes), Display::Flex, panes);
        if let Some(text) = self.panes_word.get() {
            show(ui, text, Display::Block, word);
        }
        show(ui, at(&self.details), Display::Flex, details);
    }

    /// Shows the name and the icon of the view, and whether there are two panes
    /// and the details are open.
    pub fn show_view(&self, ui: &mut Ui, mode: Mode, panes: bool, details: bool) {
        let (kit, label) = (&self.kit, mode.label());
        ui.set_access(at(&self.view), |a| a.label = Some(format!("View: {label}")));
        ui.set_text(at(&self.view_word), label);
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

    /// The button under which the View panel opens.
    pub fn view_button(&self) -> NodeId {
        at(&self.view)
    }
}
