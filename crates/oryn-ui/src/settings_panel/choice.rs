use organza::{AccessValue, El, Slot, Ui, div};

use crate::kit::{Kit, at};
use crate::message::Message;

/// A menu for one of a few values.
pub(super) struct Choice<T> {
    /// What the menu stands in.
    place: Slot,
    shown: Option<T>,
}

impl<T> Default for Choice<T> {
    fn default() -> Self {
        Choice {
            place: Slot::default(),
            shown: None,
        }
    }
}

impl<T: Copy + PartialEq + 'static> Choice<T> {
    pub fn el(&self) -> El {
        div().slot(&self.place).flex_shrink_0()
    }

    /// Puts another menu in place of the one that is there, as what it says is
    /// chosen cannot change.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        kit: &Kit,
        choices: &[(&str, T)],
        chosen: T,
        look: impl FnOnce(El) -> El,
        message: impl Fn(T) -> Message + 'static,
    ) {
        if self.shown.replace(chosen) == Some(chosen) {
            return;
        }
        let names: Vec<&str> = choices.iter().map(|&(name, _)| name).collect();
        let values: Vec<T> = choices.iter().map(|&(_, value)| value).collect();
        let chosen = values.iter().position(|&value| value == chosen);
        let chosen = chosen.unwrap_or_default();
        let inbox = kit.inbox.clone();
        let menu = kit
            .menus
            .select(&names, chosen, move |ui, index| {
                if let Some(&value) = values.get(index) {
                    inbox.send(ui, message(value));
                }
            })
            .access_value(AccessValue::Text(names[chosen].into()))
            .h(32.)
            .min_h(32.);
        let place = at(&self.place);
        let focused = ui.focused().is_some();
        ui.clear_children(place);
        let menu = ui.append(place, look(menu));
        // It was on the menu that went.
        if focused && ui.focused().is_none() {
            menu.inspect(|&menu| ui.focus(menu));
        }
    }

    pub fn focus(&self, ui: &mut Ui) {
        if let Some(&menu) = ui.children(at(&self.place)).first() {
            ui.focus(menu);
        }
    }
}
