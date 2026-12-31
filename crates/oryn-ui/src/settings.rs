//! The Settings panel, and the values that it changes.

use organza::style::{Display, LengthPercentageAuto};
use organza::{
    AccessValue, El, FONT_SEMIBOLD, NodeId, Overlay, PointerButton, Role, Slot, Ui, div, text,
};
use oryn_words::{Language, later, tr, translated};

use crate::dialog::{button, field, title, typed};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, Switch, at, enable, show};
use crate::message::Message;

/// The values that the Settings panel shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The language that the user chose. None is that of the system.
    pub language: Option<Language>,
    pub system_language: Language,
    /// Whether Oryn looks for updates. None when it cannot, whatever the user
    /// would choose, as with the environment variable `ORYN_NO_UPDATE_CHECK`.
    pub updates: Option<bool>,
    pub compare: Comparer,
    /// The programs that can compare files, the one that
    /// [`Comparer::Automatic`] takes first. None while the host looks for them.
    pub comparers: Option<Vec<String>>,
    pub toolbar: ToolbarPlace,
    /// Whether the buttons of the toolbar show the keys that do the same.
    pub shortcuts: bool,
    /// Whether each of two panes has a path of its own.
    pub pane_paths: bool,
    pub folder_sizes: bool,
}

impl Settings {
    /// The language of the window.
    pub fn speaks(&self) -> Language {
        self.language.unwrap_or(self.system_language)
    }
}

/// What opens two files that differ.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Comparer {
    /// The first program that the host finds.
    #[default]
    Automatic,
    /// The program with this name.
    Program(String),
    /// A command that the user typed. The two files come at its end.
    Command(String),
}

/// Where the buttons of the toolbar are. The path and the search do not move with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarPlace {
    #[default]
    Top,
    /// In a row under the files.
    Bottom,
    /// In a column beside the files.
    Left,
    Right,
}

impl ToolbarPlace {
    const ALL: [(&'static str, ToolbarPlace); 4] = [
        (later!("Top"), ToolbarPlace::Top),
        (later!("Bottom"), ToolbarPlace::Bottom),
        (later!("Left"), ToolbarPlace::Left),
        (later!("Right"), ToolbarPlace::Right),
    ];
}

/// A value that the user has changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Language(Option<Language>),
    Updates(bool),
    Compare(Comparer),
    Toolbar(ToolbarPlace),
    Shortcuts(bool),
    PanePaths(bool),
    FolderSizes(bool),
}

const LANGUAGE: &str = later!("Language");
const LANGUAGE_ABOUT: &str = later!("What Oryn is written in.");

const UPDATES: &str = later!("Look for updates");
const UPDATES_ON: &str = later!("When Oryn starts, and every four hours while it is open.");
const NO_UPDATES: &str = later!(
    "This Oryn does not look for updates. It never does while the \
    environment variable ORYN_NO_UPDATE_CHECK is set."
);

const COMPARE: &str = later!("Compare files with");
const COMPARE_ABOUT: &str = later!("Opens two files that differ.");
const LOOKING: &str = later!("Oryn is looking for programs.");
const NO_PROGRAM: &str = later!("Oryn found no program. You can enter a command.");
const COMMAND: &str = later!("The two files come at its end.");

const POSITION: &str = later!("Position");
const POSITION_ABOUT: &str =
    later!("Where the buttons of the toolbar are. The path and the search do not move with them.");

const SHORTCUTS: &str = later!("Show shortcuts");
const SHORTCUTS_ABOUT: &str = later!("On the buttons of the toolbar that have one.");

const PANE_PATHS: &str = later!("Path bar in each pane");
const PANE_PATHS_ABOUT: &str =
    later!("With two panes, each has its own path above its files. The search stays at the top.");

const FOLDER_SIZES: &str = later!("Always count folder sizes");
const FOLDER_SIZES_ABOUT: &str =
    later!("The list shows how much is in each folder. In large folders it takes a while.");
const KEYS: &str = later!("Keyboard shortcuts");
const KEYS_ABOUT: &str = later!("Which key does what.");

const OWN: &str = later!("Your own commands");
const OWN_ABOUT: &str = later!("Programs to start with the selected files.");

/// The Settings panel, in the middle of the window.
pub(crate) struct SettingsPanel {
    kit: Kit,
    pub node: NodeId,
    language: Choice<Option<Language>>,
    updates: Switch,
    compare: Compare,
    position: Choice<ToolbarPlace>,
    shortcuts: Switch,
    pane_paths: Switch,
    folder_sizes: Switch,
    /// Why the last change was not kept.
    trouble: Slot,
    /// Whether the search had the keyboard before.
    pub searches: bool,
}

impl SettingsPanel {
    const WIDTH: f32 = 440.;

    /// Opens the panel with the keyboard in it.
    pub fn open(ui: &mut Ui, kit: &Kit, settings: &Settings, searches: bool) -> SettingsPanel {
        let panel = Slot::default();
        let (updates, trouble) = (Switch::default(), Slot::default());
        let compare = Compare::default();
        let (language, position) = (Choice::default(), Choice::default());
        let [shortcuts, pane_paths, folder_sizes] = <[Switch; 3]>::default();
        let top = div()
            .flex_row()
            .items_center()
            .justify_between()
            .child(title(tr!("Settings")))
            .child(kit.icon_button(Glyph::Close, 14., tr!("Close"), Message::CloseSettings));
        let row = match settings.updates {
            Some(_) => {
                let switch = updates.el(
                    kit,
                    translated(UPDATES),
                    translated(UPDATES_ON),
                    Message::ToggleUpdates,
                );
                option(kit, translated(UPDATES), translated(UPDATES_ON)).child(switch)
            }
            None => option(kit, translated(UPDATES), translated(NO_UPDATES)),
        };
        let el = kit
            .panel(tr!("Settings"), 14.)
            .slot(&panel)
            .role(Role::Dialog)
            .focusable()
            .tab_index(-1)
            .w(Self::WIDTH)
            .style(|s| {
                s.max_size.width = LengthPercentageAuto::Percent(1.);
                s.max_size.height = LengthPercentageAuto::Percent(1.);
            })
            .overflow_y_scroll()
            .flex_col()
            .gap(14.)
            .pt(16.)
            .px(22.)
            .pb(20.)
            .child(top)
            .child(
                option(kit, translated(LANGUAGE), translated(LANGUAGE_ABOUT)).child(language.el()),
            )
            .child(row)
            .child(compare.el(kit))
            .child(
                option(kit, translated(POSITION), translated(POSITION_ABOUT)).child(position.el()),
            )
            .child(
                option(kit, translated(SHORTCUTS), translated(SHORTCUTS_ABOUT)).child(
                    shortcuts.el(
                        kit,
                        translated(SHORTCUTS),
                        translated(SHORTCUTS_ABOUT),
                        Message::ToggleShortcuts,
                    ),
                ),
            )
            .child(
                option(kit, translated(PANE_PATHS), translated(PANE_PATHS_ABOUT)).child(
                    pane_paths.el(
                        kit,
                        translated(PANE_PATHS),
                        translated(PANE_PATHS_ABOUT),
                        Message::TogglePanePaths,
                    ),
                ),
            )
            .child(
                option(
                    kit,
                    translated(FOLDER_SIZES),
                    translated(FOLDER_SIZES_ABOUT),
                )
                .child(folder_sizes.el(
                    kit,
                    translated(FOLDER_SIZES),
                    translated(FOLDER_SIZES_ABOUT),
                    Message::ToggleFolderSizes,
                )),
            )
            .child(
                option(kit, translated(KEYS), translated(KEYS_ABOUT)).child(opens(
                    kit,
                    KEYS,
                    Message::OpenShortcuts,
                )),
            )
            .child(
                option(kit, translated(OWN), translated(OWN_ABOUT)).child(opens(
                    kit,
                    OWN,
                    Message::OpenOwnCommands,
                )),
            )
            .child(
                text("")
                    .slot(&trouble)
                    .text_color(kit.colors.danger)
                    .hidden(),
            );
        let (inbox, inner) = (kit.inbox.clone(), panel.clone());
        let veil = kit
            .veil(20.)
            .flex_row()
            .items_center()
            .justify_center()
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
        let mut panel = SettingsPanel {
            kit: kit.clone(),
            node,
            language,
            updates,
            compare,
            position,
            shortcuts,
            pane_paths,
            folder_sizes,
            trouble,
            searches,
        };
        panel.show(ui, settings, None);
        panel
    }

    /// Shows the values as they are now, and why the last change was not kept.
    pub fn show(&mut self, ui: &mut Ui, settings: &Settings, trouble: Option<&str>) {
        self.show_language(ui, settings);
        if let Some(on) = settings.updates {
            self.updates.show(ui, &self.kit, on);
        }
        self.show_compare(ui, settings);
        self.position.show(
            ui,
            &self.kit,
            &ToolbarPlace::ALL.map(|(name, place)| (translated(name), place)),
            settings.toolbar,
            |menu| {
                menu.access_label(translated(POSITION))
                    .access_help(translated(POSITION_ABOUT))
                    .w(132.)
            },
            Message::PlaceToolbar,
        );
        self.shortcuts.show(ui, &self.kit, settings.shortcuts);
        self.pane_paths.show(ui, &self.kit, settings.pane_paths);
        self.folder_sizes.show(ui, &self.kit, settings.folder_sizes);
        ui.set_text(at(&self.trouble), trouble.unwrap_or_default());
        show(ui, at(&self.trouble), Display::Block, trouble.is_some());
    }

    fn show_language(&mut self, ui: &mut Ui, settings: &Settings) {
        let system = tr!(
            "As the system ({language})",
            language = settings.system_language.name()
        );
        let mut choices = vec![(&system[..], None)];
        choices.extend(Language::all().map(|language| (language.name(), Some(language))));
        self.language.show(
            ui,
            &self.kit,
            &choices,
            settings.language,
            |menu| {
                menu.access_label(translated(LANGUAGE))
                    .access_help(translated(LANGUAGE_ABOUT))
                    .w(228.)
            },
            Message::Speak,
        );
    }

    /// Gives the keyboard to the menu of the languages.
    pub fn focus_language(&self, ui: &mut Ui) {
        self.language.focus(ui);
    }

    /// Shows the program that compares files, and which ones there are.
    pub fn show_compare(&mut self, ui: &mut Ui, settings: &Settings) {
        self.compare.show(ui, settings);
        self.renew_menu(ui, settings);
    }

    /// Puts a new menu in place of one that is out of date, but not while the
    /// user has it open, as that would close it.
    pub fn renew_menu(&mut self, ui: &mut Ui, settings: &Settings) {
        if self.compare.late && ui.overlays().last() == Some(&self.node) {
            self.compare.late = false;
            self.compare.show_choice(ui, &self.kit, settings);
        }
    }

    /// Shows the field for a command of the user, with the keyboard in it.
    /// Nothing is kept until the user says so.
    pub fn ask_for_command(&mut self, ui: &mut Ui, settings: &Settings) {
        self.compare.own = true;
        self.show_compare(ui, settings);
        ui.focus(at(&self.compare.field));
    }

    /// The user picked a program after all, which may be the one from before.
    pub fn leave_command(&mut self) {
        self.compare.own = false;
    }

    /// Shows whether the command in the field is still to be kept.
    pub fn show_command(&self, ui: &mut Ui) {
        self.compare.show_field(ui);
    }

    /// The command in the field, when it is still to be kept.
    pub fn command(&self, ui: &Ui) -> Option<String> {
        let command = typed(ui, &self.compare.field);
        (!self.compare.keeps(&command)).then_some(command)
    }
}

/// The option for the program that compares files.
#[derive(Default)]
struct Compare {
    about: Slot,
    /// What the menu of the programs stands in.
    choice: Slot,
    /// The line with the field for a command, and its button.
    line: Slot,
    field: Slot,
    keep: Slot,
    /// Whether the menu shows a command of the user.
    own: bool,
    /// What is shown.
    with: Comparer,
    /// Whether the menu is out of date.
    late: bool,
}

impl Compare {
    fn el(&self, kit: &Kit) -> El {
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

    fn show(&mut self, ui: &mut Ui, settings: &Settings) {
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
    fn show_choice(&self, ui: &mut Ui, kit: &Kit, settings: &Settings) {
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

    fn keeps(&self, command: &str) -> bool {
        matches!(&self.with, Comparer::Command(kept) if kept == command)
    }

    fn show_field(&self, ui: &mut Ui) {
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

/// A menu for one of a few values.
struct Choice<T> {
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
    fn el(&self) -> El {
        div().slot(&self.place).flex_shrink_0()
    }

    /// Puts another menu in place of the one that is there, as what it says is
    /// chosen cannot change.
    fn show(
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

    fn focus(&self, ui: &mut Ui) {
        if let Some(&menu) = ui.children(at(&self.place)).first() {
            ui.focus(menu);
        }
    }
}

fn opens(kit: &Kit, label: &'static str, message: Message) -> El {
    button(kit, tr!("Change…"), message)
        .h(32.)
        .access_label(translated(label))
}

/// A line of the panel: what is chosen, more about it, and room for the control.
fn option(kit: &Kit, label: &str, about: &str) -> El {
    words(kit, label, about, &Slot::default())
}

/// The same with a slot for what is said about it.
fn words(kit: &Kit, label: &str, about: &str, slot: &Slot) -> El {
    let words = div()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(3.)
        .child(text(label).font_weight(FONT_SEMIBOLD))
        .child(
            text(about)
                .slot(slot)
                .text_size(SMALL)
                .text_color(kit.colors.muted),
        );
    div().flex_row().items_center().gap(20.).child(words)
}
