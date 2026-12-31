use oryn_words::{Language, later, tr};

use crate::sidebar::SideGroup;
use crate::spring::Spring;
use crate::theme::{Accent, Theme};
use crate::view::FoldersFirst;

/// The values that the Settings panel shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The language that the user chose. None is that of the system.
    pub language: Option<Language>,
    pub system_language: Language,
    pub theme: Option<Theme>,
    pub system_theme: Theme,
    pub accent: Accent,
    pub scale: Scale,
    pub folders: FoldersFirst,
    pub removal: Removal,
    pub spring: Spring,
    pub check_copies: bool,
    pub limit: SpeedLimit,
    pub hidden_groups: Vec<SideGroup>,
    /// Whether Oryn looks for updates. None when it cannot, whatever the user
    /// would choose, as with the environment variable `ORYN_NO_UPDATE_CHECK`.
    pub updates: Option<bool>,
    pub compare: Comparer,
    pub editor: String,
    pub openers: Vec<String>,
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

    pub fn look(&self) -> (Theme, Accent) {
        (self.theme.unwrap_or(self.system_theme), self.accent)
    }

    pub fn shows(&self, group: SideGroup) -> bool {
        !self.hidden_groups.contains(&group)
    }

    pub fn apply(&mut self, setting: &Setting) {
        match setting {
            Setting::Language(language) => self.language = *language,
            Setting::Theme(theme) => self.theme = *theme,
            Setting::Accent(accent) => self.accent = *accent,
            Setting::Scale(scale) => self.scale = *scale,
            Setting::Folders(folders) => self.folders = *folders,
            Setting::Removal(removal) => self.removal = *removal,
            Setting::Spring(spring) => self.spring = *spring,
            Setting::CheckCopies(on) => self.check_copies = *on,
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
            Setting::Shortcuts(on) => self.shortcuts = *on,
            Setting::PanePaths(on) => self.pane_paths = *on,
            Setting::FolderSizes(on) => self.folder_sizes = *on,
        }
    }

    pub(crate) fn is_on(&self, turn: Turn) -> Option<bool> {
        match turn {
            Turn::Updates => self.updates,
            Turn::Shortcuts => Some(self.shortcuts),
            Turn::PanePaths => Some(self.pane_paths),
            Turn::FolderSizes => Some(self.folder_sizes),
            Turn::CheckCopies => Some(self.check_copies),
            Turn::Group(group) => Some(self.shows(group)),
        }
    }

    pub(crate) fn turned(&self, turn: Turn) -> Option<Setting> {
        let on = !self.is_on(turn)?;
        Some(match turn {
            Turn::Updates => Setting::Updates(on),
            Turn::Shortcuts => Setting::Shortcuts(on),
            Turn::PanePaths => Setting::PanePaths(on),
            Turn::FolderSizes => Setting::FolderSizes(on),
            Turn::CheckCopies => Setting::CheckCopies(on),
            Turn::Group(group) => Setting::Group(group, on),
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
    pub(crate) const ALL: [(&'static str, ToolbarPlace); 4] = [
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
    Theme(Option<Theme>),
    Accent(Accent),
    Scale(Scale),
    Folders(FoldersFirst),
    Removal(Removal),
    Spring(Spring),
    CheckCopies(bool),
    Limit(SpeedLimit),
    Group(SideGroup, bool),
    Updates(bool),
    Compare(Comparer),
    Editor(String),
    Toolbar(ToolbarPlace),
    Shortcuts(bool),
    PanePaths(bool),
    FolderSizes(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Updates,
    Shortcuts,
    PanePaths,
    FolderSizes,
    CheckCopies,
    Group(SideGroup),
}
