//! The Settings panel, and the values that it changes.

use organza::style::{Display, LengthPercentageAuto};
use organza::{El, FONT_SEMIBOLD, NodeId, Overlay, PointerButton, Role, Slot, Ui, div, text};

use crate::dialog::title;
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, Switch, at, show};
use crate::message::Message;
use crate::theme::VEIL;

/// The values that the Settings panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Whether Oryn looks for updates. None when it cannot, whatever the user
    /// would choose, as with the environment variable `ORYN_NO_UPDATE_CHECK`.
    pub updates: Option<bool>,
}

/// A value that the user has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Updates(bool),
}

const UPDATES: &str = "Look for updates";
const UPDATES_ON: &str = "When Oryn starts, and every four hours while it is open.";
const NO_UPDATES: &str = "This Oryn does not look for updates. It never does while the \
    environment variable ORYN_NO_UPDATE_CHECK is set.";

/// The Settings panel, in the middle of the window.
pub(crate) struct SettingsPanel {
    kit: Kit,
    pub node: NodeId,
    updates: Switch,
    /// Why the last change was not kept.
    trouble: Slot,
}

impl SettingsPanel {
    const WIDTH: f32 = 440.;

    /// Opens the panel with the keyboard in it.
    pub fn open(ui: &mut Ui, kit: &Kit, settings: &Settings) -> SettingsPanel {
        let panel = Slot::default();
        let (updates, trouble) = (Switch::default(), Slot::default());
        let top = div()
            .flex_row()
            .items_center()
            .justify_between()
            .child(title("Settings"))
            .child(kit.icon_button(Glyph::Close, 14., "Close", Message::CloseSettings));
        let row = match settings.updates {
            Some(_) => {
                let switch = updates.el(kit, UPDATES, UPDATES_ON, Message::ToggleUpdates);
                option(kit, UPDATES, UPDATES_ON).child(switch)
            }
            None => option(kit, UPDATES, NO_UPDATES),
        };
        let el = kit
            .panel("Settings", 14.)
            .slot(&panel)
            .role(Role::Dialog)
            .focusable()
            .tab_index(-1)
            .w(Self::WIDTH)
            .style(|s| s.max_size.width = LengthPercentageAuto::Percent(1.))
            .flex_col()
            .gap(14.)
            .pt(16.)
            .px(22.)
            .pb(20.)
            .child(top)
            .child(row)
            .child(
                text("")
                    .slot(&trouble)
                    .text_color(kit.colors.danger)
                    .hidden(),
            );
        let (inbox, inner) = (kit.inbox.clone(), panel.clone());
        let veil = div()
            .size_full()
            .flex_row()
            .items_center()
            .justify_center()
            .p(20.)
            .bg(VEIL)
            .on_press(move |ui, _, press| {
                let inside = ui.bounds(at(&inner));
                let beside = !inside.is_some_and(|panel| panel.contains(press.pos));
                if beside && press.button == PointerButton::Primary {
                    inbox.send(ui, Message::CloseSettings);
                }
                beside
            })
            .child(el);
        let overlay = Overlay {
            modal: true,
            // Escape.
            on_dismiss: Some(Box::new(kit.inbox.sends(Message::CloseSettings))),
            ..Default::default()
        };
        let node = ui.open_overlay(veil, overlay);
        // Not a control: Enter may still be held from the button that opened it.
        ui.focus(at(&panel));
        let panel = SettingsPanel {
            kit: kit.clone(),
            node,
            updates,
            trouble,
        };
        panel.show(ui, settings, None);
        panel
    }

    /// Shows the values as they are now, and why the last change was not kept.
    pub fn show(&self, ui: &mut Ui, settings: &Settings, trouble: Option<&str>) {
        if let Some(on) = settings.updates {
            self.updates.show(ui, &self.kit, on);
        }
        ui.set_text(at(&self.trouble), trouble.unwrap_or_default());
        show(ui, at(&self.trouble), Display::Block, trouble.is_some());
    }
}

/// A line of the panel: what is chosen, more about it, and room for the control.
fn option(kit: &Kit, label: &str, about: &str) -> El {
    let words = div()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(3.)
        .child(text(label).font_weight(FONT_SEMIBOLD))
        .child(text(about).text_size(SMALL).text_color(kit.colors.muted));
    div().flex_row().items_center().gap(20.).child(words)
}
