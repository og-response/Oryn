use oryn_words::{Language, later, tr};

use crate::extras::{ExtraButton, Extras};
use crate::sidebar::SideGroup;
use crate::spring::Spring;
use crate::theme::{Accent, Backdrop, Layout, Skin, Theme};
use crate::view::FoldersFirst;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub language: Option<Language>,
    pub system_language: Language,
    pub theme: Option<Theme>,
    pub system_theme: Theme,
    pub accent: Accent,
    pub layout: Layout,
    pub backdrop: Backdrop,
    pub picture: String,
    pub scale: Scale,
    pub folders: FoldersFirst,
    pub removal: Removal,
    pub spring: Spring,
    pub check_copies: bool,
    pub start_at_home: bool,
    pub limit: SpeedLimit,
    pub hidden_groups: Vec<SideGroup>,
    pub updates: Option<bool>,
    pub compare: Comparer,
    pub editor: String,
    pub openers: Vec<String>,
    pub comparers: Option<Vec<String>>,
    pub toolbar: ToolbarPlace,
    pub extras: Extras,
    pub shortcuts: bool,
    pub pane_paths: bool,
    pub folder_sizes: bool,
    /// Whether the menu of folders in Explorer has Oryn. None where there is no Explorer.
    pub explorer_menu: Option<bool>,
    /// Whether Oryn is what opens folders in Explorer. None where there is no Explorer.
    pub opens_folders: Option<bool>,
}

impl Settings {
    pub fn speaks(&self) -> Language {
        self.language.unwrap_or(self.system_language)
    }

    pub fn skin(&self) -> Skin {
        Skin {
            theme: self.theme.unwrap_or(self.system_theme),
            accent: self.accent,
            layout: self.layout,
            backdrop: self.backdrop,
        }
    }

    pub fn shows(&self, group: SideGroup) -> bool {
        !self.hidden_groups.contains(&group)
    }

    pub fn apply(&mut self, setting: &Setting) {
        match setting {
            Setting::Language(language) => self.language = *language,
            Setting::Theme(theme) => self.theme = *theme,
            Setting::Accent(accent) => self.accent = *accent,
            Setting::Layout(layout) => self.layout = *layout,
            Setting::Backdrop(backdrop) => self.backdrop = *backdrop,
            Setting::Picture(file) => {
                self.picture.clone_from(file);
                self.backdrop = Backdrop::Picture;
            }
            Setting::Scale(scale) => self.scale = *scale,
            Setting::Folders(folders) => self.folders = *folders,
            Setting::Removal(removal) => self.removal = *removal,
            Setting::Spring(spring) => self.spring = *spring,
            Setting::CheckCopies(on) => self.check_copies = *on,
            Setting::StartAtHome(on) => self.start_at_home = *on,
            Setting::Limit(limit) => self.limit = *limit,
            Setting::Group(group, shown) => {
                self.hidden_groups.retain(|hidden| hidden != group);
                if !shown {
                    self.hidden_groups.push(*group);
                }
            }
            Setting::Updates(on) => self.updates = Some(*on),
            Setting::Compare(with) => self.compare = with.clone(),
            Setting::Editor(line) => self.editor.clone_from(line),
            Setting::Toolbar(place) => self.toolbar = *place,
            Setting::Extra(button, on) => self.extras.set(*button, *on),
            Setting::Shortcuts(on) => self.shortcuts = *on,
            Setting::PanePaths(on) => self.pane_paths = *on,
            Setting::FolderSizes(on) => self.folder_sizes = *on,
            Setting::ExplorerMenu(on) => self.explorer_menu = Some(*on),
            Setting::OpensFolders(on) => self.opens_folders = Some(*on),
        }
    }

    pub(crate) fn is_on(&self, turn: Turn) -> Option<bool> {
        match turn {
            Turn::Updates => self.updates,
            Turn::Extra(button) => Some(self.extras.has(button)),
            Turn::Shortcuts => Some(self.shortcuts),
            Turn::PanePaths => Some(self.pane_paths),
            Turn::FolderSizes => Some(self.folder_sizes),
            Turn::CheckCopies => Some(self.check_copies),
            Turn::StartAtHome => Some(self.start_at_home),
            Turn::Group(group) => Some(self.shows(group)),
            Turn::ExplorerMenu => self.explorer_menu,
            Turn::OpensFolders => self.opens_folders,
        }
    }

    pub(crate) fn turned(&self, turn: Turn) -> Option<Setting> {
        let on = !self.is_on(turn)?;
        Some(match turn {
            Turn::Updates => Setting::Updates(on),
            Turn::Extra(button) => Setting::Extra(button, on),
            Turn::Shortcuts => Setting::Shortcuts(on),
            Turn::PanePaths => Setting::PanePaths(on),
            Turn::FolderSizes => Setting::FolderSizes(on),
            Turn::CheckCopies => Setting::CheckCopies(on),
            Turn::StartAtHome => Setting::StartAtHome(on),
            Turn::Group(group) => Setting::Group(group, on),
            Turn::ExplorerMenu => Setting::ExplorerMenu(on),
            Turn::OpensFolders => Setting::OpensFolders(on),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale(u16);

impl Scale {
    pub const ALL: [Scale; 6] = [
        Scale(80),
        Scale(90),
        Scale(100),
        Scale(110),
        Scale(125),
        Scale(150),
    ];

    pub fn of(percent: u16) -> Scale {
        let known = Scale::ALL.into_iter().find(|scale| scale.0 == percent);
        known.unwrap_or_default()
    }

    pub fn percent(self) -> u16 {
        self.0
    }

    pub(crate) fn zoom(self) -> f32 {
        f32::from(self.0) / 100.
    }
}

impl Default for Scale {
    fn default() -> Scale {
        Scale(100)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpeedLimit(pub u32);

impl SpeedLimit {
    pub(crate) const ALL: [SpeedLimit; 7] = [
        SpeedLimit(0),
        SpeedLimit(1),
        SpeedLimit(5),
        SpeedLimit(10),
        SpeedLimit(25),
        SpeedLimit(50),
        SpeedLimit(100),
    ];

    pub fn bytes(self) -> u64 {
        u64::from(self.0) * 1_000_000
    }

    pub(crate) fn words(self) -> String {
        match self.0 {
            0 => tr!("No limit").into(),
            limit => tr!("{limit} MB per second", limit = limit),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Removal {
    #[default]
    Trash,
    AskThenTrash,
    ForGood,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Comparer {
    #[default]
    Automatic,
    Program(String),
    Command(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarPlace {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl ToolbarPlace {
    pub(crate) const ALL: [(&'static str, ToolbarPlace); 4] = [
        (later!("Top"), ToolbarPlace::Top),
        (later!("Bottom"), ToolbarPlace::Bottom),
        (later!("Left"), ToolbarPlace::Left),
        (later!("Right"), ToolbarPlace::Right),
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Language(Option<Language>),
    Theme(Option<Theme>),
    Accent(Accent),
    Layout(Layout),
    Backdrop(Backdrop),
    Picture(String),
    Scale(Scale),
    Folders(FoldersFirst),
    Removal(Removal),
    Spring(Spring),
    CheckCopies(bool),
    StartAtHome(bool),
    Limit(SpeedLimit),
    Group(SideGroup, bool),
    Updates(bool),
    Compare(Comparer),
    Editor(String),
    Toolbar(ToolbarPlace),
    Extra(ExtraButton, bool),
    Shortcuts(bool),
    PanePaths(bool),
    FolderSizes(bool),
    ExplorerMenu(bool),
    OpensFolders(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Updates,
    Extra(ExtraButton),
    Shortcuts,
    PanePaths,
    FolderSizes,
    CheckCopies,
    StartAtHome,
    Group(SideGroup),
    ExplorerMenu,
    OpensFolders,
}
