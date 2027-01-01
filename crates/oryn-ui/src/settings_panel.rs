mod choice;
mod compare;
mod editor;

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, NodeId, Overlay, PointerButton, Role, Slot, Ui, div,
    text,
};
use oryn_words::{Language, later, tr, translated};

use crate::backdrop::file_name;
use crate::dialog::{button, title, typed};
use crate::extras::ExtraButton;
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, Switch, at, show};
use crate::message::Message;
use crate::settings::{
    Comparer, Removal, Scale, Setting, Settings, SpeedLimit, ToolbarPlace, Turn,
};
use crate::sidebar::SideGroup;
use crate::spring::Spring;
use crate::system::trash;
use crate::theme::{Accent, Backdrop, Layout, Theme};
use crate::view::FoldersFirst;
use choice::Choice;
use compare::Compare;
use editor::Editor;

const LANGUAGE: &str = later!("Language");
const LANGUAGE_ABOUT: &str = later!("What Oryn is written in.");

const THEME: &str = later!("Theme");
const THEME_ABOUT: &str = later!("The colours of the window.");

const LAYOUT: &str = later!("Look of the window");
const LAYOUT_ABOUT: &str = later!("Islands are cards with gaps between them.");

const CHOOSE_PICTURE: &str = later!("Choose a picture for the background");
const BACKDROP: &str = later!("Background");
const BACKDROP_ABOUT: &str = later!("What is behind the files and the sidebar.");

const ACCENT: &str = later!("Colour");
const ACCENT_ABOUT: &str = later!("Of folders, buttons and what is selected.");

const SCALE: &str = later!("Size");
const SCALE_ABOUT: &str = later!("Makes all words and buttons larger or smaller.");

const FOLDERS: &str = later!("Folders first");
const FOLDERS_ABOUT: &str = later!("Whether folders come before files, whatever the sort.");
const FOLDERS_CHOICES: [(&str, FoldersFirst); 3] = [
    (later!("Always"), FoldersFirst::Always),
    (later!("Except by date"), FoldersFirst::ExceptByDate),
    (later!("Never"), FoldersFirst::Never),
];

const REMOVAL: &str = later!("When you delete files");
const REMOVAL_ABOUT: &str = later!("Before files are deleted for good, Oryn always asks.");

const SPRING: &str = later!("Open folders while dragging");
const SPRING_ABOUT: &str =
    later!("When files are held over a folder, so that they can go into one inside it.");

const CHECK_COPIES: &str = later!("Check copies");
const CHECK_COPIES_ABOUT: &str = later!(
    "Reads each copy again and compares it with the original. Copying takes longer. \
    A copy that differs is removed."
);

const START: &str = later!("Start in the home folder");
const START_ABOUT: &str = later!("When it is off, Oryn opens the folder that you were in last.");

const LIMIT: &str = later!("Copy speed");
const LIMIT_ABOUT: &str =
    later!("For all copies to another disk or a server together, so that others can use it too.");

const UPDATES: &str = later!("Look for updates");
const UPDATES_ON: &str = later!("When Oryn starts, and every four hours while it is open.");
const NO_UPDATES: &str = later!(
    "This Oryn does not look for updates. It never does while the \
    environment variable ORYN_NO_UPDATE_CHECK is set."
);

const COMPARE: &str = later!("Compare files with");
const COMPARE_ABOUT: &str = later!("Opens two files that differ.");

const POSITION: &str = later!("Position of the toolbar");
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

const EXPLORER: &str = later!("Open in Oryn in Explorer");
const EXPLORER_ABOUT: &str =
    later!("In the menu of folders and drives. Windows 11 has it under Show more options.");

const OPENS: &str = later!("Open folders with Oryn");
const OPENS_ABOUT: &str = later!(
    "A double click on a folder or a drive opens Oryn. Turning it off brings back what was before."
);

const GROUPS_ABOUT: &str = later!("In the sidebar.");
const EXTRAS_ABOUT: &str = later!("A button in the toolbar.");

const MENU: f32 = 200.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Section {
    #[default]
    Look,
    Files,
    Bars,
    Programs,
    Updates,
}

impl Section {
    const ALL: [Section; 5] = [
        Section::Look,
        Section::Files,
        Section::Bars,
        Section::Programs,
        Section::Updates,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Look => tr!("Appearance"),
            Section::Files => tr!("Files"),
            Section::Bars => tr!("Sidebar and toolbar"),
            Section::Programs => tr!("Programs and keys"),
            Section::Updates => tr!("Updates"),
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Section::Look => Glyph::Look,
            Section::Files => Glyph::Folder,
            Section::Bars => Glyph::Sidebar,
            Section::Programs => Glyph::Keyboard,
            Section::Updates => Glyph::Downloads,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    Language,
    Theme,
    Layout,
    Backdrop,
    Accent,
}

#[derive(Default)]
struct Page {
    tab: Slot,
    body: Slot,
}

pub(crate) struct SettingsPanel {
    kit: Kit,
    pub node: NodeId,
    pages: [Page; Section::ALL.len()],
    language: Choice<Option<Language>>,
    theme: Choice<Option<Theme>>,
    layout: Choice<Layout>,
    backdrop: Choice<Backdrop>,
    picture: Slot,
    behind: Slot,
    colours: Slot,
    swatches: [Slot; Accent::ALL.len()],
    accent: Accent,
    scale: Choice<Scale>,
    folders: Choice<FoldersFirst>,
    removal: Choice<Removal>,
    spring: Choice<Spring>,
    limit: Choice<SpeedLimit>,
    compare: Compare,
    editor: Editor,
    position: Choice<ToolbarPlace>,
    switches: Vec<(Turn, Switch)>,
    trouble: Slot,
    pub searches: bool,
}

impl SettingsPanel {
    const WIDTH: f32 = 680.;
    const HEIGHT: f32 = 480.;
    const TABS: f32 = 200.;
    const PAGE: f32 = 320.;

    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        settings: &Settings,
        section: Section,
        searches: bool,
    ) -> SettingsPanel {
        let slot = Slot::default();
        let mut panel = SettingsPanel {
            kit: kit.clone(),
            node: ui.root(),
            pages: Default::default(),
            language: Choice::default(),
            theme: Choice::default(),
            layout: Choice::default(),
            backdrop: Choice::default(),
            picture: Slot::default(),
            behind: Slot::default(),
            colours: Slot::default(),
            swatches: Default::default(),
            accent: settings.accent,
            scale: Choice::default(),
            folders: Choice::default(),
            removal: Choice::default(),
            spring: Choice::default(),
            limit: Choice::default(),
            compare: Compare::default(),
            editor: Editor::default(),
            position: Choice::default(),
            switches: Vec::new(),
            trouble: Slot::default(),
            searches,
        };
        let el = panel.el(settings).slot(&slot);
        let (inbox, inner) = (kit.inbox.clone(), slot.clone());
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
            on_dismiss: Some(Box::new(kit.inbox.sends(Message::CloseSettings))),
            ..Default::default()
        };
        panel.node = ui.open_overlay(veil, overlay);
        ui.focus(at(&slot));
        panel.show(ui, settings, None);
        panel.turn_to(ui, section);
        panel
    }

    fn el(&mut self, settings: &Settings) -> El {
        let kit = self.kit.clone();
        let top = div()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .child(title(tr!("Settings")))
            .child(kit.icon_button(Glyph::Close, 14., tr!("Close"), Message::CloseSettings));
        let pages = Section::ALL.map(|section| self.page(&kit, section, settings));
        let body = div()
            .flex_row()
            .flex_shrink_0()
            .flex_wrap()
            .gap(22.)
            .child(self.tabs(&kit))
            .child(
                div()
                    .flex_1()
                    .style(|s| s.flex_basis = Dimension::Length(Self::PAGE))
                    .min_w_0()
                    .flex_col()
                    .children(pages),
            );
        kit.panel(tr!("Settings"), 14.)
            .role(Role::Dialog)
            .focusable()
            .tab_index(-1)
            .w(Self::WIDTH)
            .h(Self::HEIGHT)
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
            .child(body)
            .child(
                text("")
                    .slot(&self.trouble)
                    .text_color(kit.colors.danger)
                    .hidden(),
            )
    }

    fn tabs(&self, kit: &Kit) -> El {
        let tabs = Section::ALL.into_iter().zip(&self.pages);
        let tabs = tabs.map(|(section, page)| {
            kit.control(section.label(), Message::Section(section))
                .slot(&page.tab)
                .h(32.)
                .px(10.)
                .gap(9.)
                .child(kit.icon(section.glyph(), 16.))
                .child(text(section.label()).whitespace_nowrap())
        });
        div()
            .role(Role::Group)
            .access_label(tr!("Sections"))
            .w(Self::TABS)
            .flex_shrink_0()
            .flex_col()
            .gap(2.)
            .children(tabs)
    }

    fn page(&mut self, kit: &Kit, section: Section, settings: &Settings) -> El {
        let options = match section {
            Section::Look => vec![
                option(kit, translated(LANGUAGE), translated(LANGUAGE_ABOUT))
                    .child(self.language.el()),
                option(kit, translated(THEME), translated(THEME_ABOUT)).child(self.theme.el()),
                option(kit, translated(LAYOUT), translated(LAYOUT_ABOUT)).child(self.layout.el()),
                self.background(kit),
                self.colours(kit),
                option(kit, translated(SCALE), translated(SCALE_ABOUT)).child(self.scale.el()),
            ],
            Section::Files => vec![
                option(kit, translated(FOLDERS), translated(FOLDERS_ABOUT))
                    .child(self.folders.el()),
                option(kit, translated(REMOVAL), translated(REMOVAL_ABOUT))
                    .child(self.removal.el()),
                option(kit, translated(SPRING), translated(SPRING_ABOUT)).child(self.spring.el()),
                self.switch(kit, Turn::FolderSizes, FOLDER_SIZES, FOLDER_SIZES_ABOUT),
                self.switch(kit, Turn::CheckCopies, CHECK_COPIES, CHECK_COPIES_ABOUT),
                option(kit, translated(LIMIT), translated(LIMIT_ABOUT)).child(self.limit.el()),
                self.switch(kit, Turn::StartAtHome, START, START_ABOUT),
            ],
            Section::Bars => {
                let groups = SideGroup::ALL;
                let groups = groups
                    .map(|group| self.switch(kit, Turn::Group(group), group.name(), GROUPS_ABOUT));
                let extras = ExtraButton::ALL;
                let extras = extras
                    .map(|extra| self.switch(kit, Turn::Extra(extra), extra.name(), EXTRAS_ABOUT));
                let mut options = Vec::from(groups);
                options.extend([
                    option(kit, translated(POSITION), translated(POSITION_ABOUT))
                        .child(self.position.el()),
                    self.switch(kit, Turn::Shortcuts, SHORTCUTS, SHORTCUTS_ABOUT),
                    self.switch(kit, Turn::PanePaths, PANE_PATHS, PANE_PATHS_ABOUT),
                ]);
                options.extend(extras);
                options
            }
            Section::Programs => {
                let mut options = vec![
                    self.compare.el(kit),
                    self.editor.el(kit),
                    option(kit, translated(KEYS), translated(KEYS_ABOUT)).child(opens(
                        kit,
                        KEYS,
                        Message::OpenShortcuts,
                    )),
                    option(kit, translated(OWN), translated(OWN_ABOUT)).child(opens(
                        kit,
                        OWN,
                        Message::OpenOwnCommands,
                    )),
                ];
                if settings.explorer_menu.is_some() {
                    options.push(self.switch(kit, Turn::ExplorerMenu, EXPLORER, EXPLORER_ABOUT));
                }
                if settings.opens_folders.is_some() {
                    options.push(self.switch(kit, Turn::OpensFolders, OPENS, OPENS_ABOUT));
                }
                options
            }
            Section::Updates => vec![match settings.updates {
                Some(_) => self.switch(kit, Turn::Updates, UPDATES, UPDATES_ON),
                None => option(kit, translated(UPDATES), translated(NO_UPDATES)),
            }],
        };
        div()
            .slot(&self.pages[section as usize].body)
            .role(Role::Group)
            .access_label(section.label())
            .flex_col()
            .gap(16.)
            .children(options)
            .hidden()
    }

    fn switch(&mut self, kit: &Kit, turn: Turn, label: &'static str, about: &'static str) -> El {
        let (label, about) = (translated(label), translated(about));
        let switch = Switch::default();
        let el = option(kit, label, about).child(switch.el(kit, label, about, Message::Turn(turn)));
        self.switches.push((turn, switch));
        el
    }

    fn background(&self, kit: &Kit) -> El {
        let choose = opens(kit, CHOOSE_PICTURE, Message::ChooseBackdrop)
            .slot(&self.picture)
            .hidden();
        words(
            kit,
            translated(BACKDROP),
            translated(BACKDROP_ABOUT),
            &self.behind,
        )
        .child(choose)
        .child(self.backdrop.el())
    }

    fn colours(&self, kit: &Kit) -> El {
        let swatches = Accent::ALL.into_iter().zip(&self.swatches);
        let swatches = swatches.map(|(accent, slot)| {
            let message = Message::Set(Setting::Accent(accent));
            kit.swatch(accent.label(), accent.swatch(), message)
                .slot(slot)
        });
        let swatches = div()
            .role(Role::Group)
            .access_label(translated(ACCENT))
            .flex_row()
            .flex_shrink_0()
            .gap(6.)
            .children(swatches);
        option(kit, translated(ACCENT), translated(ACCENT_ABOUT))
            .slot(&self.colours)
            .child(swatches)
    }

    pub fn turn_to(&self, ui: &mut Ui, section: Section) {
        for (other, page) in Section::ALL.into_iter().zip(&self.pages) {
            let on = other == section;
            show(ui, at(&page.body), Display::Flex, on);
            let colors = &self.kit.colors;
            ui.set_access(at(&page.tab), |a| a.value = AccessValue::Toggled(on));
            ui.set_paint(at(&page.tab), |p| {
                p.bg = if on {
                    colors.selected
                } else {
                    Color::TRANSPARENT
                };
                p.text_color = Some(if on { colors.text } else { colors.muted });
            });
        }
    }

    pub fn show(&mut self, ui: &mut Ui, settings: &Settings, trouble: Option<&str>) {
        self.show_language(ui, settings);
        self.show_look(ui, settings);
        self.show_files(ui, settings);
        self.editor.show(ui, &settings.editor);
        self.show_compare(ui, settings);
        self.position.show(
            ui,
            &self.kit,
            &ToolbarPlace::ALL.map(|(name, place)| (translated(name), place)),
            settings.toolbar,
            menu(POSITION, POSITION_ABOUT, 132.),
            |place| Message::Set(Setting::Toolbar(place)),
        );
        for (turn, switch) in &self.switches {
            if let Some(on) = settings.is_on(*turn) {
                switch.show(ui, &self.kit, on);
            }
        }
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
            menu(LANGUAGE, LANGUAGE_ABOUT, MENU),
            Message::Speak,
        );
    }

    fn show_look(&mut self, ui: &mut Ui, settings: &Settings) {
        let mut themes = vec![None];
        themes.extend(Theme::ALL.map(Some));
        let themes: Vec<_> = (themes.into_iter())
            .map(|theme| (Theme::choice(theme), theme))
            .collect();
        self.theme.show(
            ui,
            &self.kit,
            &themes,
            settings.theme,
            menu(THEME, THEME_ABOUT, MENU),
            |theme| Message::Set(Setting::Theme(theme)),
        );
        self.layout.show(
            ui,
            &self.kit,
            &Layout::ALL.map(|layout| (layout.label(), layout)),
            settings.layout,
            menu(LAYOUT, LAYOUT_ABOUT, MENU),
            |layout| Message::Set(Setting::Layout(layout)),
        );
        let empty = settings.picture.is_empty();
        let offered = |backdrop: &Backdrop| {
            *backdrop != Backdrop::Glass || ui.has_glass() || settings.backdrop == Backdrop::Glass
        };
        let backdrops = Backdrop::ALL.into_iter().filter(offered);
        let backdrops: Vec<_> = backdrops.map(|b| (b.label(), b)).collect();
        self.backdrop.show(
            ui,
            &self.kit,
            &backdrops,
            settings.backdrop,
            menu(BACKDROP, BACKDROP_ABOUT, MENU),
            move |backdrop| match backdrop {
                Backdrop::Picture if empty => Message::ChooseBackdrop,
                _ => Message::Set(Setting::Backdrop(backdrop)),
            },
        );
        let own = settings.backdrop == Backdrop::Picture;
        let about = match own {
            true => file_name(&settings.picture),
            false => translated(BACKDROP_ABOUT).into(),
        };
        ui.set_text(at(&self.behind), &about);
        show(ui, at(&self.picture), Display::Flex, own);
        let colours = settings.skin().theme.takes_accent();
        show(ui, at(&self.colours), Display::Flex, colours);
        self.accent = settings.accent;
        for (accent, slot) in Accent::ALL.into_iter().zip(&self.swatches) {
            (self.kit).choose_swatch(ui, at(slot), accent == settings.accent);
        }
        let scales = Scale::ALL.map(|scale| (format!("{} %", scale.percent()), scale));
        let scales: Vec<_> = scales
            .iter()
            .map(|(name, scale)| (&name[..], *scale))
            .collect();
        self.scale.show(
            ui,
            &self.kit,
            &scales,
            settings.scale,
            menu(SCALE, SCALE_ABOUT, 132.),
            |scale| Message::Set(Setting::Scale(scale)),
        );
    }

    fn show_files(&mut self, ui: &mut Ui, settings: &Settings) {
        self.folders.show(
            ui,
            &self.kit,
            &FOLDERS_CHOICES.map(|(name, folders)| (translated(name), folders)),
            settings.folders,
            menu(FOLDERS, FOLDERS_ABOUT, MENU),
            |folders| Message::Set(Setting::Folders(folders)),
        );
        let moves = tr!("Move to {trash}", trash = trash());
        let asks = tr!("Ask, then move to {trash}", trash = trash());
        let removals = [
            (&moves[..], Removal::Trash),
            (&asks, Removal::AskThenTrash),
            (tr!("Delete permanently"), Removal::ForGood),
        ];
        self.removal.show(
            ui,
            &self.kit,
            &removals,
            settings.removal,
            menu(REMOVAL, REMOVAL_ABOUT, 236.),
            |removal| Message::Set(Setting::Removal(removal)),
        );
        self.spring.show(
            ui,
            &self.kit,
            &Spring::ALL.map(|(name, spring)| (translated(name), spring)),
            settings.spring,
            menu(SPRING, SPRING_ABOUT, 200.),
            |spring| Message::Set(Setting::Spring(spring)),
        );
        let mut limits = SpeedLimit::ALL.to_vec();
        if !limits.contains(&settings.limit) {
            limits.push(settings.limit);
        }
        let words: Vec<String> = limits.iter().map(|limit| limit.words()).collect();
        let limits: Vec<_> = words.iter().map(String::as_str).zip(limits).collect();
        self.limit.show(
            ui,
            &self.kit,
            &limits,
            settings.limit,
            menu(LIMIT, LIMIT_ABOUT, 200.),
            |limit| Message::Set(Setting::Limit(limit)),
        );
    }

    pub fn show_backdrop_again(&mut self, ui: &mut Ui, settings: &Settings) {
        self.backdrop.forget();
        self.show_look(ui, settings);
    }

    pub fn focus(&self, ui: &mut Ui, held: Held) {
        match held {
            Held::Language => self.language.focus(ui),
            Held::Theme => self.theme.focus(ui),
            Held::Layout => self.layout.focus(ui),
            Held::Backdrop => self.backdrop.focus(ui),
            Held::Accent => {
                let mut swatches = Accent::ALL.into_iter().zip(&self.swatches);
                let held = swatches.find(|(accent, _)| *accent == self.accent);
                held.iter().for_each(|(_, slot)| ui.focus(at(slot)));
            }
        }
    }

    pub fn show_compare(&mut self, ui: &mut Ui, settings: &Settings) {
        self.compare.show(ui, settings);
        self.renew_menu(ui, settings);
    }

    pub fn renew_menu(&mut self, ui: &mut Ui, settings: &Settings) {
        if self.compare.late && ui.overlays().last() == Some(&self.node) {
            self.compare.late = false;
            self.compare.show_choice(ui, &self.kit, settings);
        }
    }

    pub fn ask_for_command(&mut self, ui: &mut Ui, settings: &Settings) {
        self.compare.own = true;
        self.show_compare(ui, settings);
        ui.focus(at(&self.compare.field));
    }

    pub fn leave_command(&mut self) {
        self.compare.own = false;
    }

    pub fn show_command(&self, ui: &mut Ui) {
        self.compare.show_field(ui);
    }

    pub fn show_editor(&self, ui: &mut Ui) {
        self.editor.show_field(ui);
    }

    pub fn editor(&self, ui: &Ui) -> Option<String> {
        self.editor.changed(ui)
    }

    pub fn command(&self, ui: &Ui) -> Option<Comparer> {
        let command = typed(ui, &self.compare.field);
        (!self.compare.keeps(&command)).then_some(Comparer::Command(command))
    }
}

fn menu(label: &'static str, about: &'static str, width: f32) -> impl FnOnce(El) -> El {
    move |menu| {
        menu.access_label(translated(label))
            .access_help(translated(about))
            .w(width)
    }
}

fn opens(kit: &Kit, label: &'static str, message: Message) -> El {
    button(kit, tr!("Change…"), message)
        .h(32.)
        .access_label(translated(label))
}

fn option(kit: &Kit, label: &str, about: &str) -> El {
    words(kit, label, about, &Slot::default())
}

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
