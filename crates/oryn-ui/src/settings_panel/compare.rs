use organza::{AccessValue, El, FONT_SEMIBOLD, Slot, Ui, div, text};
use oryn_words::{tr, translated};

use super::{COMPARE, COMPARE_ABOUT, words};
use crate::dialog::{field, typed};
use crate::kit::{Kit, SMALL, at, enable, show};
use crate::message::Message;
use crate::settings::{Comparer, Settings};
use organza::style::Display;
use oryn_words::later;

const LOOKING: &str = later!("Oryn is looking for programs.");
const NO_PROGRAM: &str = later!("Oryn found no program. You can enter a command.");
const COMMAND: &str = later!("The two files come at its end.");

/// The option for the program that compares files.
#[derive(Default)]
pub(super) struct Compare {
    about: Slot,
    /// What the menu of the programs stands in.
    choice: Slot,
    /// The line with the field for a command, and its button.
    line: Slot,
    pub field: Slot,
    keep: Slot,
    /// Whether the menu shows a command of the user.
    pub own: bool,
    /// What is shown.
    with: Comparer,
    /// Whether the menu is out of date.
    pub late: bool,
}

impl Compare {
    pub fn el(&self, kit: &Kit) -> El {
        let field = field(kit, tr!("Command"), "", &self.field)
            .placeholder(tr!("Command"))
            .access_help(translated(COMMAND))
            .flex_1()
            .min_w_0()
            .on_change(kit.inbox.sends(Message::TypeCommand))
            .on_submit(kit.inbox.sends(Message::KeepCommand));
        let keep = kit
            .text_button(tr!("Save"), "", Message::KeepCommand)
            .slot(&self.keep)
            .h(32.)
            .text_color(kit.colors.accent)
            .font_weight(FONT_SEMIBOLD);
        let line = div()
            .flex_row()
            .items_center()
            .gap(6.)
            .child(field)
            .child(keep);
        div()
            .flex_col()
            .gap(8.)
            .child(
                words(kit, translated(COMPARE), "", &self.about)
                    .child(div().slot(&self.choice).flex_shrink_0()),
            )
            .child(
                div()
                    .slot(&self.line)
                    .flex_col()
                    .gap(5.)
                    .hidden()
                    .child(line)
                    .child(
                        text(translated(COMMAND))
                            .text_size(SMALL)
                            .text_color(kit.colors.muted)
                            .access_hidden(),
                    ),
            )
    }

    pub fn show(&mut self, ui: &mut Ui, settings: &Settings) {
        if settings.compare != self.with {
            self.own = false;
            if let Comparer::Command(command) = &settings.compare {
                self.own = true;
                if typed(ui, &self.field) != *command {
                    ui.set_input_text(at(&self.field), command);
                }
            }
        }
        self.with = settings.compare.clone();
        self.late = true;
        ui.set_text(
            at(&self.about),
            match settings.comparers.as_deref() {
                None => translated(LOOKING),
                Some([]) => translated(NO_PROGRAM),
                Some(_) => translated(COMPARE_ABOUT),
            },
        );
        self.show_field(ui);
    }

    /// Puts another menu in place of the one that is there, as what it holds
    /// cannot change.
    pub fn show_choice(&self, ui: &mut Ui, kit: &Kit, settings: &Settings) {
        let found = settings.comparers.as_deref();
        let automatic = match found {
            None => tr!("Automatic").into(),
            Some([]) => tr!("None found").into(),
            Some([first, ..]) => tr!("Automatic ({program})", program = first),
        };
        let mut choices = vec![(automatic, Comparer::Automatic)];
        let programs = found.unwrap_or_default().iter();
        choices.extend(programs.map(|name| (name.clone(), Comparer::Program(name.clone()))));
        if let Comparer::Program(name) = &self.with
            && !choices.iter().any(|(_, with)| *with == self.with)
        {
            let shown = match found {
                Some(_) => tr!("{program} (not found)", program = name),
                None => name.clone(),
            };
            choices.push((shown, self.with.clone()));
        }
        let chosen = choices.iter().position(|(_, with)| *with == self.with);
        let chosen = chosen.filter(|_| !self.own).unwrap_or(choices.len());
        let mut names: Vec<&str> = choices.iter().map(|(name, _)| &name[..]).collect();
        names.push(tr!("Own command"));
        let shown = AccessValue::Text(names[chosen].into());
        let (inbox, programs) = (kit.inbox.clone(), choices.clone());
        let menu = kit
            .menus
            .select(&names, chosen, move |ui, index| {
                let program = programs.get(index).map(|(_, with)| with.clone());
                let message = program.map_or(Message::OwnCommand, Message::CompareWith);
                inbox.send(ui, message);
            })
            .access_label(translated(COMPARE))
            .access_value(shown)
            .w(228.)
            .h(32.)
            .min_h(32.);
        let place = at(&self.choice);
        let focused = ui.focused().is_some();
        if let Some(&old) = ui.children(place).first() {
            ui.remove(old);
        }
        let menu = ui.append(place, menu);
        // It was on the menu that went.
        if focused && ui.focused().is_none() {
            menu.inspect(|&menu| ui.focus(menu));
        }
    }

    pub fn keeps(&self, command: &str) -> bool {
        matches!(&self.with, Comparer::Command(kept) if kept == command)
    }

    pub fn show_field(&self, ui: &mut Ui) {
        show(ui, at(&self.line), Display::Flex, self.own);
        let kept = self.keeps(&typed(ui, &self.field));
        let focused = ui.focused().is_some();
        enable(ui, at(&self.keep), !kept);
        // It was on the button that was pressed.
        if focused && ui.focused().is_none() {
            ui.focus(at(&self.field));
        }
    }
}
