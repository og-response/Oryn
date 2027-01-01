use crate::compare::Comparer;
use crate::json_store;
use crate::shown::{Shown, SidebarSection, ToolbarButton};
use crate::spring::Delay;
use crate::ui::arrange::{FoldersOnTop, ViewMode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const UI_SCALES: [u16; 6] = [80, 90, 100, 110, 125, 150];
pub const DEFAULT_UI_SCALE: u16 = 100;

fn scale_of_text_size(size: u64) -> u16 {
    match size {
        12 => 90,
        16 => 110,
        _ => DEFAULT_UI_SCALE,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    Light,
    Dark,
    Space,
    Currant,
    Sand,
    Mint,
    Rolyn,
    RolynDark,
    #[default]
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowLayout {
    #[default]
    Islands,
    Whole,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    #[default]
    None,
    Glow,
    Picture,
    Glass,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowHeight {
    Compact,
    #[default]
    Normal,
    Roomy,
}

impl RowHeight {
    pub fn pixels(self) -> f32 {
        match self {
            Self::Compact => 24.0,
            Self::Normal => 30.0,
            Self::Roomy => 38.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolbarPlace {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
    pub display: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub tray: usize,
    pub language: Option<String>,
    #[serde(rename = "folderView")]
    pub view: ViewMode,
    pub show_hidden: bool,
    pub confirm_delete: bool,
    pub use_trash: bool,
    pub verify_copies: bool,
    pub speed_limit: u32,
    pub start_on_home: bool,
    pub auto_folder_sizes: bool,
    pub spring_loading: bool,
    pub spring_delay: Delay,
    pub dual: bool,
    pub path_bar_per_pane: bool,
    pub sidebar: bool,
    pub folders_on_top: FoldersOnTop,
    pub check_updates: bool,
    pub left: Option<String>,
    pub right: Option<String>,
    pub collapsed: Vec<String>,
    pub editor: String,
    pub compare_with: Comparer,
    pub open_with: Vec<String>,
    pub ui_scale: u16,
    pub theme: ThemeChoice,
    /// Whether Oryn asked if the user wants the new look. It asks once.
    pub new_look_offered: bool,
    pub window_layout: WindowLayout,
    pub background: Background,
    pub background_picture: String,
    pub row_height: RowHeight,
    pub type_chips: bool,
    pub show_dimensions: bool,
    pub show_length: bool,
    pub preview_panel: bool,
    pub selection_bar: bool,
    pub sidebar_sections: Shown<SidebarSection>,
    pub sidebar_hidden: Vec<String>,
    pub toolbar_buttons: Shown<ToolbarButton>,
    pub toolbar_place: ToolbarPlace,
    pub toolbar_shortcuts: bool,
    pub window: Option<WindowPlace>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tray: 0,
            language: None,
            view: ViewMode::default(),
            show_hidden: true,
            confirm_delete: false,
            use_trash: true,
            verify_copies: false,
            speed_limit: 0,
            start_on_home: false,
            auto_folder_sizes: false,
            spring_loading: true,
            spring_delay: Delay::Normal,
            dual: true,
            path_bar_per_pane: false,
            sidebar: true,
            folders_on_top: FoldersOnTop::Always,
            check_updates: true,
            left: None,
            right: None,
            collapsed: Vec::new(),
            editor: String::new(),
            compare_with: Comparer::default(),
            open_with: Vec::new(),
            ui_scale: DEFAULT_UI_SCALE,
            theme: ThemeChoice::System,
            new_look_offered: false,
            window_layout: WindowLayout::Islands,
            background: Background::None,
            background_picture: String::new(),
            row_height: RowHeight::Normal,
            type_chips: false,
            show_dimensions: false,
            show_length: false,
            preview_panel: false,
            selection_bar: true,
            sidebar_sections: Shown::default(),
            sidebar_hidden: Vec::new(),
            toolbar_buttons: Shown::default(),
            toolbar_place: ToolbarPlace::Top,
            toolbar_shortcuts: false,
            window: None,
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        crate::services::fs_config::data_dir()
            .ok()
            .map(|d| d.join("settings.json"))
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        let mut loaded = match serde_json::from_slice(&bytes) {
            Ok(Value::Object(map)) => Self::from_map(map),
            _ => {
                let _ = fs::copy(path, path.with_extension("json.bad"));
                Self::default()
            }
        };
        if !UI_SCALES.contains(&loaded.ui_scale) {
            loaded.ui_scale = DEFAULT_UI_SCALE;
        }
        loaded
    }

    fn from_map(mut map: Map<String, Value>) -> Self {
        if let Some(size) = map.remove("textSize").and_then(|v| v.as_u64()) {
            map.entry("uiScale")
                .or_insert_with(|| scale_of_text_size(size).into());
        }
        let mut good = Map::new();
        for (key, value) in map {
            good.insert(key.clone(), value);
            if serde_json::from_value::<Self>(Value::Object(good.clone())).is_err() {
                good.remove(&key);
            }
        }
        serde_json::from_value(Value::Object(good)).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        json_store::save(path, self)
    }

    pub fn load() -> Self {
        Self::path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    pub fn save_check_updates(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "checkUpdates", &on)
    }

    pub fn save_language(path: &Path, code: Option<&str>) -> std::io::Result<()> {
        json_store::set(path, "language", &code)
    }

    pub fn save_compare_with(path: &Path, with: &Comparer) -> std::io::Result<()> {
        json_store::set(path, "compareWith", with)
    }

    pub fn save_toolbar_place(path: &Path, place: ToolbarPlace) -> std::io::Result<()> {
        json_store::set(path, "toolbarPlace", &place)
    }

    pub fn save_toolbar_button(
        path: &Path,
        button: ToolbarButton,
        on: bool,
    ) -> std::io::Result<()> {
        let mut shown = Self::load_from(path).toolbar_buttons;
        shown.set(button, on);
        json_store::set(path, "toolbarButtons", &shown)
    }

    pub fn save_toolbar_shortcuts(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "toolbarShortcuts", &on)
    }

    pub fn save_path_bar_per_pane(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "pathBarPerPane", &on)
    }

    pub fn save_auto_folder_sizes(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "autoFolderSizes", &on)
    }

    pub fn save_editor(path: &Path, line: &str) -> std::io::Result<()> {
        json_store::set(path, "editor", &line)
    }

    pub fn save_open_with(path: &Path, programs: &[String]) -> std::io::Result<()> {
        json_store::set(path, "openWith", &programs)
    }

    pub fn save_theme(path: &Path, theme: ThemeChoice) -> std::io::Result<()> {
        json_store::set(path, "theme", &theme)
    }

    pub fn save_new_look_offered(path: &Path) -> std::io::Result<()> {
        json_store::set(path, "newLookOffered", &true)
    }

    pub fn save_window_layout(path: &Path, layout: WindowLayout) -> std::io::Result<()> {
        json_store::set(path, "windowLayout", &layout)
    }

    pub fn save_background(path: &Path, background: Background) -> std::io::Result<()> {
        json_store::set(path, "background", &background)
    }

    pub fn save_background_picture(path: &Path, picture: &str) -> std::io::Result<()> {
        json_store::set(path, "backgroundPicture", &picture)?;
        Self::save_background(path, Background::Picture)
    }

    pub fn save_tray(path: &Path, tray: usize) -> std::io::Result<()> {
        json_store::set(path, "tray", &tray)
    }

    pub fn save_ui_scale(path: &Path, percent: u16) -> std::io::Result<()> {
        json_store::set(path, "uiScale", &percent)
    }

    pub fn save_folders_on_top(path: &Path, folders: FoldersOnTop) -> std::io::Result<()> {
        json_store::set(path, "foldersOnTop", &folders)
    }

    pub fn save_use_trash(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "useTrash", &on)
    }

    pub fn save_confirm_delete(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "confirmDelete", &on)
    }

    pub fn save_start_on_home(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "startOnHome", &on)
    }

    pub fn save_verify_copies(path: &Path, on: bool) -> std::io::Result<()> {
        json_store::set(path, "verifyCopies", &on)
    }

    pub fn save_speed_limit(path: &Path, limit: u32) -> std::io::Result<()> {
        json_store::set(path, "speedLimit", &limit)
    }

    pub fn save_spring(path: &Path, delay: Option<Delay>) -> std::io::Result<()> {
        if let Some(delay) = delay {
            json_store::set(path, "springDelay", &delay)?;
        }
        json_store::set(path, "springLoading", &delay.is_some())
    }

    pub fn save_sidebar_hidden(path: &Path, group: &str, hidden: bool) -> std::io::Result<()> {
        let mut groups = Self::load_from(path).sidebar_hidden;
        groups.retain(|known| known != group);
        if hidden {
            groups.push(group.into());
        }
        json_store::set(path, "sidebarHidden", &groups)
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = self.save_to(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shown::{Optional, Visibility};

    #[test]
    fn an_old_file_starts_on_the_folders_and_the_flag_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).start_on_home);
        let on = Settings {
            start_on_home: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert!(Settings::load_from(&path).start_on_home);
    }

    #[test]
    fn folder_sizes_are_manual_for_an_old_file_and_the_flag_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).auto_folder_sizes);
        let on = Settings {
            auto_folder_sizes: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert!(Settings::load_from(&path).auto_folder_sizes);
        Settings::save_auto_folder_sizes(&path, false).unwrap();
        assert!(!Settings::load_from(&path).auto_folder_sizes);
    }

    #[test]
    fn round_trips_and_fills_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested/settings.json");
        assert_eq!(Settings::load_from(&path), Settings::default());
        let s = Settings {
            tray: 3,
            view: ViewMode::Columns,
            show_hidden: false,
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), s);
        fs::write(&path, r#"{"tray": 2}"#).unwrap();
        let partial = Settings::load_from(&path);
        assert_eq!(partial.tray, 2);
        assert!(partial.use_trash);
        assert_eq!(partial.folders_on_top, FoldersOnTop::Always);
        fs::write(&path, r#"{"foldersOnTop": "exceptDate"}"#).unwrap();
        assert_eq!(
            Settings::load_from(&path).folders_on_top,
            FoldersOnTop::ExceptDate
        );
        let never = Settings {
            folders_on_top: FoldersOnTop::Never,
            ..Default::default()
        };
        never.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""foldersOnTop": "never""#));
        assert_eq!(Settings::load_from(&path), never);
        fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        assert!(Settings::path().is_some());
    }

    #[test]
    fn the_update_check_is_saved_without_a_change_to_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let old = r#"{
  "uiScale": 150,
  "theme": "purple",
  "checkUpdates": true,
  "fromAnotherVersion": 7
}"#;
        fs::write(&path, old).unwrap();
        Settings::save_check_updates(&path, false).unwrap();
        assert!(!Settings::load_from(&path).check_updates);
        let new = old.replace("true", "false");
        assert_eq!(fs::read_to_string(&path).unwrap(), new);
        Settings::save_check_updates(&path, true).unwrap();
        assert!(Settings::load_from(&path).check_updates);
        assert_eq!(fs::read_to_string(&path).unwrap(), old);
    }

    #[test]
    fn the_choices_for_the_toolbar_are_saved_without_a_change_to_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let old = r#"{
  "theme": "purple",
  "toolbarPlace": "top",
  "toolbarShortcuts": false,
  "fromAnotherVersion": 7
}"#;
        fs::write(&path, old).unwrap();
        for (place, name) in [
            (ToolbarPlace::Bottom, "bottom"),
            (ToolbarPlace::Left, "left"),
            (ToolbarPlace::Right, "right"),
            (ToolbarPlace::Top, "top"),
        ] {
            Settings::save_toolbar_place(&path, place).unwrap();
            assert_eq!(Settings::load_from(&path).toolbar_place, place);
            let new = old.replace("top", name);
            assert_eq!(fs::read_to_string(&path).unwrap(), new);
        }
        Settings::save_toolbar_shortcuts(&path, true).unwrap();
        assert!(Settings::load_from(&path).toolbar_shortcuts);
        let new = old.replace("false", "true");
        assert_eq!(fs::read_to_string(&path).unwrap(), new);
    }

    #[test]
    fn a_button_of_the_toolbar_is_saved_beside_the_others() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"toolbarButtons":["remote"],"other":7}"#).unwrap();
        let shelf = |on| Settings::save_toolbar_button(&path, ToolbarButton::Shelf, on).unwrap();
        shelf(true);
        let shown = Settings::load_from(&path).toolbar_buttons;
        let known = ToolbarButton::ALL.iter();
        let known: Vec<_> = known.filter(|button| shown.shows(**button)).collect();
        assert_eq!(known, [&ToolbarButton::Remote, &ToolbarButton::Shelf]);
        shelf(false);
        let shown = Settings::load_from(&path).toolbar_buttons;
        assert!(shown.shows(ToolbarButton::Remote) && !shown.shows(ToolbarButton::Shelf));
        assert!(fs::read_to_string(&path).unwrap().contains(r#""other": 7"#));
    }

    #[test]
    fn a_path_bar_in_each_pane_is_saved_without_a_change_to_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let old = r#"{
  "theme": "purple",
  "pathBarPerPane": false,
  "fromAnotherVersion": 7
}"#;
        fs::write(&path, old).unwrap();
        Settings::save_path_bar_per_pane(&path, true).unwrap();
        assert!(Settings::load_from(&path).path_bar_per_pane);
        let new = old.replace("false", "true");
        assert_eq!(fs::read_to_string(&path).unwrap(), new);
    }

    #[test]
    fn the_update_check_is_saved_only_in_a_file_that_can_be_loaded() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let deep = format!(
            r#"{{"a": {}{}, "tray": 4}}"#,
            "[".repeat(200),
            "]".repeat(200)
        );
        for (text, loads) in [
            (r#"{"tray": 4, "n": 1e999}"#, false),
            (r#"{"tray": 4, "left": "\ud800"}"#, false),
            (r#"{"\ud800": 1, "tray": 4}"#, false),
            (
                r#"{"$serde_json::private::RawValue": "1", "tray": 4}"#,
                false,
            ),
            (&deep, false),
            (r#"{"tray": 4, "n": 123456789012345678901234567890}"#, true),
            (r#"{"check\u0055pdates": true, "tray": 4}"#, true),
            (r#"{"checkUpdates": "no", "tray": 4}"#, true),
        ] {
            fs::write(&path, text).unwrap();
            let tray = if loads { 4 } else { 0 };
            assert_eq!(Settings::load_from(&path).tray, tray, "{text}");
            let done = Settings::save_check_updates(&path, false);
            assert_eq!(done.is_ok(), loads, "{text}");
            if loads {
                let kept = Settings::load_from(&path);
                assert_eq!((kept.tray, kept.check_updates), (4, false), "{text}");
            } else {
                assert!(done.unwrap_err().to_string().contains("is damaged"));
                assert_eq!(fs::read_to_string(&path).unwrap(), text);
            }
        }
    }

    #[test]
    fn the_program_for_comparing_is_saved_without_a_change_to_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"tray": 4, "fromAnotherVersion": 7}"#).unwrap();
        assert_eq!(
            Settings::load_from(&path).compare_with,
            Comparer::Automatic,
            "an old file"
        );
        for (with, text) in [
            (
                Comparer::Command("mydiff \"a b\"".into()),
                r#""command":"mydiff \"a b\"""#,
            ),
            (Comparer::Program("Meld".into()), r#""program":"Meld""#),
            (Comparer::Automatic, r#""compareWith": "automatic""#),
        ] {
            Settings::save_compare_with(&path, &with).unwrap();
            let loaded = Settings::load_from(&path);
            assert_eq!((loaded.tray, loaded.compare_with), (4, with));
            let kept = fs::read_to_string(&path).unwrap();
            assert!(kept.contains(text), "{kept}");
            assert!(kept.contains(r#""fromAnotherVersion": 7"#), "{kept}");
        }
    }

    #[test]
    fn a_way_to_compare_that_cannot_be_read_resets_only_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        for bad in ["7", "null", r#""later""#, r#"{"later": "x"}"#, "{}"] {
            fs::write(&path, format!(r#"{{"compareWith": {bad}, "tray": 2}}"#)).unwrap();
            let loaded = Settings::load_from(&path);
            assert_eq!((loaded.tray, loaded.compare_with), (2, Comparer::Automatic));
        }
    }

    #[test]
    fn keeps_editor_and_recent_apps_and_loads_old_files() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"tray": 4, "collapsed": ["Tags"]}"#).unwrap();
        let old = Settings::load_from(&path);
        assert_eq!(old.tray, 4);
        assert_eq!(old.editor, "");
        assert!(old.open_with.is_empty());
        let s = Settings {
            editor: "code -w".into(),
            open_with: vec!["gimp".into(), "vlc".into()],
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains(r#""openWith""#));
        assert_eq!(Settings::load_from(&path), s);
    }

    #[test]
    fn verify_after_copy_is_off_until_chosen_and_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert!(!Settings::default().verify_copies);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).verify_copies);
        let on = Settings {
            verify_copies: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""verifyCopies": true"#));
        assert!(Settings::load_from(&path).verify_copies);
    }

    #[test]
    fn the_speed_limit_is_off_until_chosen_and_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(Settings::default().speed_limit, 0);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert_eq!(Settings::load_from(&path).speed_limit, 0);
        let limited = Settings {
            speed_limit: 50,
            ..Default::default()
        };
        limited.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""speedLimit": 50"#));
        assert_eq!(Settings::load_from(&path).speed_limit, 50);
    }

    #[test]
    fn only_known_scales_load_and_an_old_text_size_becomes_the_nearest_one() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(Settings::load_from(&path).ui_scale, 100);
        for scale in UI_SCALES {
            fs::write(&path, r#"{"textSize": 12, "tray": 2}"#).unwrap();
            Settings::save_ui_scale(&path, scale).unwrap();
            let loaded = Settings::load_from(&path);
            assert_eq!((loaded.ui_scale, loaded.tray), (scale, 2));
        }
        for (text, scale) in [
            (r#"{"textSize": 12}"#, 90),
            (r#"{"textSize": 14}"#, 100),
            (r#"{"textSize": 16}"#, 110),
            (r#"{"textSize": 300}"#, 100),
            (r#"{"uiScale": 0}"#, 100),
            (r#"{"uiScale": 65536}"#, 100),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(Settings::load_from(&path).ui_scale, scale, "{text}");
        }
    }

    #[test]
    fn the_look_and_the_ways_with_files_are_saved_without_a_change_to_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"fromAnotherVersion": 7}"#).unwrap();
        Settings::save_theme(&path, ThemeChoice::Light).unwrap();
        Settings::save_tray(&path, 4).unwrap();
        Settings::save_folders_on_top(&path, FoldersOnTop::ExceptDate).unwrap();
        Settings::save_use_trash(&path, false).unwrap();
        Settings::save_confirm_delete(&path, true).unwrap();
        for (group, hidden, left) in [
            ("disks", true, vec!["disks"]),
            ("tags", true, vec!["disks", "tags"]),
            ("tags", true, vec!["disks", "tags"]),
            ("disks", false, vec!["tags"]),
        ] {
            Settings::save_sidebar_hidden(&path, group, hidden).unwrap();
            assert_eq!(Settings::load_from(&path).sidebar_hidden, left);
        }
        let right = Settings {
            theme: ThemeChoice::Light,
            tray: 4,
            folders_on_top: FoldersOnTop::ExceptDate,
            use_trash: false,
            confirm_delete: true,
            sidebar_hidden: vec!["tags".into()],
            ..Default::default()
        };
        assert_eq!(Settings::load_from(&path), right);
        let kept = fs::read_to_string(&path).unwrap();
        assert!(kept.contains(r#""fromAnotherVersion": 7"#), "{kept}");
    }

    #[test]
    fn spring_loading_is_on_with_a_normal_delay_for_an_old_file_and_both_are_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        let old = Settings::load_from(&path);
        assert!(old.spring_loading);
        assert_eq!(old.spring_delay, Delay::Normal);
        let s = Settings {
            spring_loading: false,
            spring_delay: Delay::Long,
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""springLoading": false"#));
        assert!(text.contains(r#""springDelay": "long""#));
        assert_eq!(Settings::load_from(&path), s);
    }

    #[test]
    fn type_chips_are_hidden_until_shown_and_old_files_keep_their_choice() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert!(!Settings::default().type_chips);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).type_chips);
        fs::write(&path, r#"{"typeChips": true}"#).unwrap();
        assert!(Settings::load_from(&path).type_chips);
        let on = Settings {
            type_chips: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""typeChips": true"#));
        assert!(Settings::load_from(&path).type_chips);
    }

    #[test]
    fn media_columns_are_hidden_until_chosen_and_old_files_keep_them_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let defaults = Settings::default();
        assert!(!defaults.show_dimensions && !defaults.show_length);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        let old = Settings::load_from(&path);
        assert!(!old.show_dimensions && !old.show_length);
        let on = Settings {
            show_dimensions: true,
            show_length: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""showDimensions": true"#));
        assert!(text.contains(r#""showLength": true"#));
        assert_eq!(Settings::load_from(&path), on);
    }

    #[test]
    fn the_folder_view_is_grid_until_one_is_picked_and_the_old_view_key_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(Settings::default().view, ViewMode::Grid);
        fs::write(&path, r#"{"view": "list"}"#).unwrap();
        assert_eq!(Settings::load_from(&path).view, ViewMode::Grid);
        fs::write(&path, r#"{"folderView": "list"}"#).unwrap();
        assert_eq!(Settings::load_from(&path).view, ViewMode::List);
    }

    #[test]
    fn one_value_that_cannot_be_read_resets_only_its_own_setting() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(
            &path,
            r#"{"tray": 2, "folderView": 3, "showLength": true, "springDelay": "huge"}"#,
        )
        .unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.tray, 2);
        assert_eq!(loaded.view, ViewMode::Grid);
        assert!(loaded.show_length);
        assert_eq!(loaded.spring_delay, Delay::Normal);
    }

    #[test]
    fn a_file_that_is_not_json_is_kept_as_bad_and_survives_the_next_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let bad = tmp.path().join("settings.json.bad");
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
        let s = Settings {
            tray: 3,
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
        assert_eq!(Settings::load_from(&path), s);
    }

    #[test]
    fn json_that_is_not_an_object_is_kept_as_bad() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let bad = tmp.path().join("settings.json.bad");
        fs::write(&path, "[1, 2]").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        assert_eq!(fs::read_to_string(&bad).unwrap(), "[1, 2]");
    }

    #[test]
    fn a_readable_or_missing_file_makes_no_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let bad = tmp.path().join("settings.json.bad");
        assert_eq!(Settings::load_from(&path), Settings::default());
        assert!(!bad.exists());
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert_eq!(Settings::load_from(&path).tray, 1);
        assert!(!bad.exists());
    }

    #[test]
    fn a_path_bar_in_each_pane_is_off_until_chosen_and_old_files_keep_it_off() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert!(!Settings::default().path_bar_per_pane);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).path_bar_per_pane);
        let on = Settings {
            path_bar_per_pane: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), on);
    }

    #[test]
    fn the_preview_panel_is_off_until_chosen_and_old_files_keep_it_off() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert!(!Settings::default().preview_panel);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).preview_panel);
        let on = Settings {
            preview_panel: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""previewPanel": true"#));
        assert_eq!(Settings::load_from(&path), on);
    }

    #[test]
    fn the_theme_is_that_of_the_system_until_chosen_and_each_choice_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(Settings::default().theme, ThemeChoice::System);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert_eq!(Settings::load_from(&path).theme, ThemeChoice::System);
        for choice in [
            ThemeChoice::System,
            ThemeChoice::Dark,
            ThemeChoice::Space,
            ThemeChoice::Currant,
            ThemeChoice::Sand,
            ThemeChoice::Mint,
            ThemeChoice::Rolyn,
            ThemeChoice::RolynDark,
            ThemeChoice::Light,
        ] {
            let s = Settings {
                theme: choice,
                ..Default::default()
            };
            s.save_to(&path).unwrap();
            assert_eq!(Settings::load_from(&path).theme, choice);
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""theme": "light""#));
    }

    #[test]
    fn an_unknown_theme_resets_only_the_theme() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"theme": "purple", "showLength": true}"#).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.theme, ThemeChoice::System);
        assert!(loaded.show_length);
    }

    #[test]
    fn the_window_has_islands_until_it_is_chosen_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let layout = || Settings::load_from(&path).window_layout;
        assert_eq!(layout(), WindowLayout::Islands);
        for chosen in [WindowLayout::Whole, WindowLayout::Islands] {
            Settings::save_window_layout(&path, chosen).unwrap();
            assert_eq!(layout(), chosen);
        }
        fs::write(&path, r#"{"windowLayout": "round", "tray": 2}"#).unwrap();
        assert_eq!(
            (layout(), Settings::load_from(&path).tray),
            (WindowLayout::Islands, 2)
        );
    }

    #[test]
    fn the_background_is_one_colour_until_another_is_chosen_and_keeps_the_picture() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let kept = || {
            let settings = Settings::load_from(&path);
            (settings.background, settings.background_picture)
        };
        assert_eq!(kept(), (Background::None, String::new()));
        Settings::save_background_picture(&path, "/sea.jpg").unwrap();
        assert_eq!(kept(), (Background::Picture, "/sea.jpg".into()));
        Settings::save_background(&path, Background::Glow).unwrap();
        assert_eq!(kept(), (Background::Glow, "/sea.jpg".into()));
        Settings::save_background(&path, Background::Glass).unwrap();
        assert_eq!(kept(), (Background::Glass, "/sea.jpg".into()));
        fs::write(&path, r#"{"background": "snow"}"#).unwrap();
        assert_eq!(kept(), (Background::None, String::new()));
    }

    #[test]
    fn the_selection_bar_is_on_until_switched_off_and_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert!(Settings::default().selection_bar);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(Settings::load_from(&path).selection_bar);
        fs::write(&path, r#"{"selectionBar": "maybe", "tray": 2}"#).unwrap();
        let bad = Settings::load_from(&path);
        assert!(bad.selection_bar);
        assert_eq!(bad.tray, 2);
        let off = Settings {
            selection_bar: false,
            ..Default::default()
        };
        off.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""selectionBar": false"#));
        assert_eq!(Settings::load_from(&path), off);
    }

    #[test]
    fn rows_are_normal_until_chosen_and_each_choice_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(Settings::default().row_height, RowHeight::Normal);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert_eq!(Settings::load_from(&path).row_height, RowHeight::Normal);
        for choice in [RowHeight::Compact, RowHeight::Normal, RowHeight::Roomy] {
            let s = Settings {
                row_height: choice,
                ..Default::default()
            };
            s.save_to(&path).unwrap();
            assert_eq!(Settings::load_from(&path).row_height, choice);
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""rowHeight": "roomy""#));
    }

    #[test]
    fn an_unknown_row_height_resets_only_the_row_height() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"rowHeight": "huge", "showLength": true}"#).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.row_height, RowHeight::Normal);
        assert!(loaded.show_length);
    }

    #[test]
    fn the_toolbar_is_at_the_top_until_chosen_and_each_place_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(Settings::default().toolbar_place, ToolbarPlace::Top);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert_eq!(Settings::load_from(&path).toolbar_place, ToolbarPlace::Top);
        for (choice, name) in [
            (ToolbarPlace::Top, "top"),
            (ToolbarPlace::Bottom, "bottom"),
            (ToolbarPlace::Left, "left"),
            (ToolbarPlace::Right, "right"),
        ] {
            let s = Settings {
                toolbar_place: choice,
                ..Default::default()
            };
            s.save_to(&path).unwrap();
            assert_eq!(Settings::load_from(&path).toolbar_place, choice);
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!(r#""toolbarPlace": "{name}""#)));
        }
    }

    #[test]
    fn an_unknown_toolbar_place_resets_only_the_toolbar_place() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"toolbarPlace": "middle", "showLength": true}"#).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.toolbar_place, ToolbarPlace::Top);
        assert!(loaded.show_length);
    }

    #[test]
    fn toolbar_shortcuts_are_off_for_an_old_file_and_the_flag_survives_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert!(!Settings::default().toolbar_shortcuts);
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        assert!(!Settings::load_from(&path).toolbar_shortcuts);
        let on = Settings {
            toolbar_shortcuts: true,
            ..Default::default()
        };
        on.save_to(&path).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""toolbarShortcuts": true"#));
        assert!(Settings::load_from(&path).toolbar_shortcuts);
    }

    #[test]
    fn the_three_row_heights_are_24_30_and_38_pixels() {
        assert_eq!(RowHeight::Compact.pixels(), 24.0);
        assert_eq!(RowHeight::Normal.pixels(), 30.0);
        assert_eq!(RowHeight::Roomy.pixels(), 38.0);
    }

    #[test]
    fn extra_sidebar_sections_and_toolbar_buttons_start_hidden_and_survive_a_save() {
        use crate::shown::Visibility;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, r#"{"tray": 1}"#).unwrap();
        let old = Settings::load_from(&path);
        assert!(!old.sidebar_sections.shows(SidebarSection::Tags));
        assert!(!old.toolbar_buttons.shows(ToolbarButton::Shelf));
        let mut on = Settings::default();
        on.sidebar_sections.set(SidebarSection::Tags, true);
        on.toolbar_buttons.set(ToolbarButton::Shelf, true);
        on.save_to(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""sidebarSections": ["#));
        assert!(text.contains(r#""toolbarButtons": ["#));
        assert_eq!(Settings::load_from(&path), on);
        fs::write(
            &path,
            r#"{"sidebarSections": ["nope"], "showLength": true}"#,
        )
        .unwrap();
        let bad = Settings::load_from(&path);
        assert_eq!(bad.sidebar_sections, Shown::default());
        assert!(bad.show_length);
    }
}
