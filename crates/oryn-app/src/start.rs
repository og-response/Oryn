use std::env::temp_dir;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use oryn_core::compare::{Comparer, Places, Program, check_command, same_content};
use oryn_core::explorer::folder_argument;
use oryn_core::favorites::Favorites;
use oryn_core::helper::Helpers;
use oryn_core::keymap;
use oryn_core::media::frames::{FrameStore, system_source};
use oryn_core::plain_error::plain_error;
use oryn_core::services::origin::SystemMark;
use oryn_core::settings::{Background, Settings, ThemeChoice, ToolbarPlace, WindowLayout};
use oryn_core::shown::{ToolbarButton, Visibility};
use oryn_core::spring::Delay;
use oryn_core::thumbs::{CAP_BYTES, Cache};
use oryn_core::tools::find::{self, FindQuery, Finder};
use oryn_core::ui::arrange::FoldersOnTop;
use oryn_core::update::{Plan, Release};
use oryn_ui::host::{
    self, Hunt, KeepFiles, KeepFolders, KeepPictures, KeepTabs, Look, Newer, Read, Start,
    SystemShells,
};
use oryn_ui::{
    Accent, Backdrop, ExtraButton, FoldersFirst, Hit, Layout, Removal, Scale, Search, Searched,
    Setting, SideGroup, SpeedLimit, Spring, Theme,
};
use oryn_words::{Language, tr};

use crate::archives::DiskArchives;
use crate::checks::DiskChecks;
use crate::dates::DiskDates;
use crate::draft;
use crate::drives::DiskDrives;
#[cfg(windows)]
use crate::explorer;
use crate::git::DiskRepositories;
use crate::openers::SystemOpeners;
use crate::own::{SavedCommands, SavedFolders, SavedTabs, keep_keys};
use crate::parts::DiskParts;
use crate::pictures::SavedPictures;
use crate::properties::{examine, permit};
use crate::read::Reader;
use crate::recent::SavedFiles;
use crate::remakes::DiskRemakes;
use crate::seals::AgeSeals;
use crate::searches::{SavedSearches, kept, root};
use crate::servers::visit;
use crate::tags::SavedTags;
use crate::texts;
use crate::trash::DiskTrash;
use crate::update::{GitHubUpdates, UpdateSource};
use crate::utilities::DiskUtilities;

const MOST: usize = 10_000;
const MOST_LISTED: usize = 100_000;

pub fn run() -> ! {
    let can_look = std::env::var_os("ORYN_NO_UPDATE_CHECK").is_none();
    let folder = std::env::args_os().nth(1).map(folder_argument);
    let settings = Settings::load();
    let mut start = Start {
        offers_look: offers_look(Settings::path(), &settings, host::was_open()),
        shortcuts: keymap::load(),
        folder,
        pins: pins(),
        pin: Some(Box::new(pin)),
        find: Some(Box::new(find)),
        visit: Some(visit(host::home().join(".ssh"))),
        ..start(settings, sys_locale::get_locales(), can_look)
    };
    offer_explorer(&mut start.settings);
    start.reread = Some(Box::new(offer_explorer));
    host::run(start)
}

/// Read here and not in `start`, so that the tests stay away from the keys of the system.
#[cfg(windows)]
fn offer_explorer(settings: &mut oryn_ui::Settings) {
    let chosen = explorer::state();
    settings.explorer_menu = chosen.map(|chosen| chosen.menu);
    settings.opens_folders = chosen.map(|chosen| chosen.opens);
}

#[cfg(not(windows))]
fn offer_explorer(_: &mut oryn_ui::Settings) {}

/// Whether to ask about the new look now. That is noted before the question is there, so that
/// it never comes twice. Who is new to Oryn, without a file or an old window, is not asked.
fn offers_look(file: Option<PathBuf>, settings: &Settings, was_open: bool) -> bool {
    let Some(file) = file.filter(|_| !settings.new_look_offered) else {
        return false;
    };
    let used = was_open || file.exists();
    Settings::save_new_look_offered(&file).is_ok() && used
}

fn start(settings: Settings, system: impl IntoIterator<Item = String>, can_look: bool) -> Start {
    Start {
        last: settings.left.map(PathBuf::from),
        updates: can_look.then(|| look_in(Arc::new(GitHubUpdates::default()))),
        settings: oryn_ui::Settings {
            language: settings.language.as_deref().and_then(Language::of_code),
            system_language: Language::first_of(system),
            theme: shown_theme(settings.theme),
            system_theme: Theme::default(),
            layout: shown_layout(settings.window_layout),
            backdrop: shown_backdrop(settings.background),
            picture: settings.background_picture,
            accent: *Accent::ALL.get(settings.tray).unwrap_or(&Accent::Blue),
            scale: Scale::of(settings.ui_scale),
            folders: shown_folders(settings.folders_on_top),
            removal: match (settings.use_trash, settings.confirm_delete) {
                (false, _) => Removal::ForGood,
                (true, true) => Removal::AskThenTrash,
                (true, false) => Removal::Trash,
            },
            check_copies: settings.verify_copies,
            start_at_home: settings.start_on_home,
            limit: SpeedLimit(settings.speed_limit),
            spring: match (settings.spring_loading, settings.spring_delay) {
                (false, _) => Spring::Never,
                (true, Delay::Short) => Spring::Short,
                (true, Delay::Normal) => Spring::Normal,
                (true, Delay::Long) => Spring::Long,
            },
            hidden_groups: SideGroup::ALL
                .into_iter()
                .filter(|group| {
                    let mut hidden = settings.sidebar_hidden.iter();
                    hidden.any(|hidden| hidden == group_key(*group))
                })
                .collect(),
            updates: can_look.then_some(settings.check_updates),
            compare: shown_comparer(settings.compare_with),
            comparers: None,
            editor: settings.editor,
            openers: settings.open_with,
            toolbar: shown_place(settings.toolbar_place),
            extras: ExtraButton::ALL
                .into_iter()
                .filter(|extra| settings.toolbar_buttons.shows(saved_button(*extra)))
                .collect(),
            shortcuts: settings.toolbar_shortcuts,
            pane_paths: settings.path_bar_per_pane,
            folder_sizes: settings.auto_folder_sizes,
            explorer_menu: None,
            opens_folders: None,
        },
        set: Some(Box::new(set)),
        keep_keys: Some(Box::new(keep_keys)),
        commands: Some(Arc::new(SavedCommands::here())),
        searches: Some(Arc::new(SavedSearches::here())),
        folders: SavedFolders::here().map(|kept| Arc::new(kept) as Arc<dyn KeepFolders>),
        tabs: SavedTabs::here().map(|kept| Arc::new(kept) as Arc<dyn KeepTabs>),
        files: SavedFiles::here().map(|kept| Arc::new(kept) as Arc<dyn KeepFiles>),
        read: Some(reader()),
        edit: Some(Arc::new(draft::open)),
        comparers: Some(Arc::new(|| names(&Places::here().programs()))),
        compare: Some(Arc::new(|files, with| {
            compare(files, &saved_comparer(with), Places::here)
        })),
        openers: Some(Arc::new(SystemOpeners::here())),
        examine: Some(Arc::new(examine)),
        permit: Some(Arc::new(permit)),
        tags: Some(Arc::new(SavedTags::here())),
        pictures: SavedPictures::here().map(|kept| Arc::new(kept) as Arc<dyn KeepPictures>),
        shells: Some(Rc::new(SystemShells)),
        archives: Some(Arc::new(DiskArchives::new(SystemMark))),
        utilities: Some(Arc::new(DiskUtilities::new(Box::new(Helpers::here())))),
        seals: Some(Arc::new(AgeSeals::new(SystemMark))),
        drives: Some(Arc::new(DiskDrives)),
        checks: Some(Arc::new(DiskChecks)),
        parts: Some(Arc::new(DiskParts::new(SystemMark))),
        remakes: Some(Arc::new(DiskRemakes::new(SystemMark))),
        dates: Some(Arc::new(DiskDates)),
        can: Some(Arc::new(DiskTrash)),
        held: Some(Arc::new(texts::read)),
        git: Some(Arc::new(DiskRepositories)),
        ..Start::default()
    }
}

fn reader() -> Read {
    let kept = SavedPictures::here().map(|saved| saved.cache());
    let kept = kept.unwrap_or_else(|| Cache::new(temp_dir().join("oryn-frames"), CAP_BYTES));
    let frames = FrameStore::new(system_source(), kept);
    let reader = Reader::new(Helpers::here(), Box::new(frames));
    Arc::new(move |path, way| reader.read(path, way))
}

fn set(setting: &Setting) -> Result<(), String> {
    #[cfg(windows)]
    match setting {
        Setting::ExplorerMenu(on) => return explorer::set_menu(*on),
        Setting::OpensFolders(on) => return explorer::set_opens(*on),
        _ => {}
    }
    let file = Settings::path().ok_or(tr!("There is no folder to keep it in"))?;
    change_setting(&file, setting).map_err(|error| plain_error(&error.to_string()))?;
    #[cfg(windows)]
    if let Setting::Language(chosen) = setting {
        chosen
            .unwrap_or_else(|| Language::first_of(sys_locale::get_locales()))
            .speak();
        explorer::renew();
    }
    Ok(())
}

fn change_setting(file: &Path, setting: &Setting) -> io::Result<()> {
    match setting {
        Setting::Language(language) => Settings::save_language(file, language.map(Language::code)),
        Setting::Theme(theme) => Settings::save_theme(file, saved_theme(*theme)),
        Setting::Layout(layout) => Settings::save_window_layout(file, saved_layout(*layout)),
        Setting::Backdrop(backdrop) => Settings::save_background(file, saved_backdrop(*backdrop)),
        Setting::Picture(picture) => Settings::save_background_picture(file, picture),
        Setting::Accent(accent) => {
            let tray = Accent::ALL.iter().position(|other| other == accent);
            Settings::save_tray(file, tray.unwrap_or_default())
        }
        Setting::Scale(scale) => Settings::save_ui_scale(file, scale.percent()),
        Setting::Folders(folders) => Settings::save_folders_on_top(file, saved_folders(*folders)),
        Setting::Removal(Removal::ForGood) => Settings::save_use_trash(file, false),
        Setting::Removal(removal) => {
            Settings::save_confirm_delete(file, *removal == Removal::AskThenTrash)?;
            Settings::save_use_trash(file, true)
        }
        Setting::StartAtHome(on) => Settings::save_start_on_home(file, *on),
        Setting::CheckCopies(on) => Settings::save_verify_copies(file, *on),
        Setting::Limit(limit) => Settings::save_speed_limit(file, limit.0),
        Setting::Spring(spring) => {
            let delay = match spring {
                Spring::Never => None,
                Spring::Short => Some(Delay::Short),
                Spring::Normal => Some(Delay::Normal),
                Spring::Long => Some(Delay::Long),
            };
            Settings::save_spring(file, delay)
        }
        Setting::Group(group, shown) => {
            Settings::save_sidebar_hidden(file, group_key(*group), !shown)
        }
        Setting::Updates(on) => Settings::save_check_updates(file, *on),
        Setting::Compare(with) => {
            if let oryn_ui::Comparer::Command(line) = with {
                check_command(line).map_err(io::Error::other)?;
            }
            Settings::save_compare_with(file, &saved_comparer(with))
        }
        Setting::Editor(line) => {
            if !line.is_empty() {
                check_command(line).map_err(io::Error::other)?;
            }
            Settings::save_editor(file, line)
        }
        Setting::Toolbar(place) => Settings::save_toolbar_place(file, saved_place(*place)),
        Setting::Extra(extra, on) => Settings::save_toolbar_button(file, saved_button(*extra), *on),
        Setting::Shortcuts(on) => Settings::save_toolbar_shortcuts(file, *on),
        Setting::PanePaths(on) => Settings::save_path_bar_per_pane(file, *on),
        Setting::FolderSizes(on) => Settings::save_auto_folder_sizes(file, *on),
        // The system keeps these, not the file.
        Setting::ExplorerMenu(_) | Setting::OpensFolders(_) => {
            Err(io::ErrorKind::Unsupported.into())
        }
    }
}

fn saved_button(extra: ExtraButton) -> ToolbarButton {
    match extra {
        ExtraButton::Together => ToolbarButton::Sync,
        ExtraButton::AllFiles => ToolbarButton::Flat,
        ExtraButton::Shelf => ToolbarButton::Shelf,
    }
}

fn group_key(group: SideGroup) -> &'static str {
    match group {
        SideGroup::Favourites => "favourites",
        SideGroup::Disks => "disks",
        SideGroup::Searches => "searches",
        SideGroup::Tags => "tags",
        SideGroup::Trash => "trash",
    }
}

fn shown_theme(theme: ThemeChoice) -> Option<Theme> {
    match theme {
        ThemeChoice::Light => Some(Theme::Light),
        ThemeChoice::Dark => Some(Theme::Dark),
        ThemeChoice::Space => Some(Theme::Space),
        ThemeChoice::Currant => Some(Theme::Currant),
        ThemeChoice::Sand => Some(Theme::Sand),
        ThemeChoice::Mint => Some(Theme::Mint),
        ThemeChoice::Rolyn => Some(Theme::Rolyn),
        ThemeChoice::RolynDark => Some(Theme::RolynDark),
        ThemeChoice::System => None,
    }
}

fn saved_theme(theme: Option<Theme>) -> ThemeChoice {
    match theme {
        Some(Theme::Light) => ThemeChoice::Light,
        Some(Theme::Dark) => ThemeChoice::Dark,
        Some(Theme::Space) => ThemeChoice::Space,
        Some(Theme::Currant) => ThemeChoice::Currant,
        Some(Theme::Sand) => ThemeChoice::Sand,
        Some(Theme::Mint) => ThemeChoice::Mint,
        Some(Theme::Rolyn) => ThemeChoice::Rolyn,
        Some(Theme::RolynDark) => ThemeChoice::RolynDark,
        None => ThemeChoice::System,
    }
}

fn shown_backdrop(background: Background) -> Backdrop {
    match background {
        Background::None => Backdrop::None,
        Background::Glow => Backdrop::Glow,
        Background::Picture => Backdrop::Picture,
        Background::Glass => Backdrop::Glass,
    }
}

fn saved_backdrop(backdrop: Backdrop) -> Background {
    match backdrop {
        Backdrop::None => Background::None,
        Backdrop::Glow => Background::Glow,
        Backdrop::Picture => Background::Picture,
        Backdrop::Glass => Background::Glass,
    }
}

fn shown_layout(layout: WindowLayout) -> Layout {
    match layout {
        WindowLayout::Islands => Layout::Islands,
        WindowLayout::Whole => Layout::Whole,
    }
}

fn saved_layout(layout: Layout) -> WindowLayout {
    match layout {
        Layout::Islands => WindowLayout::Islands,
        Layout::Whole => WindowLayout::Whole,
    }
}

fn shown_folders(folders: FoldersOnTop) -> FoldersFirst {
    match folders {
        FoldersOnTop::Always => FoldersFirst::Always,
        FoldersOnTop::ExceptDate => FoldersFirst::ExceptByDate,
        FoldersOnTop::Never => FoldersFirst::Never,
    }
}

fn saved_folders(folders: FoldersFirst) -> FoldersOnTop {
    match folders {
        FoldersFirst::Always => FoldersOnTop::Always,
        FoldersFirst::ExceptByDate => FoldersOnTop::ExceptDate,
        FoldersFirst::Never => FoldersOnTop::Never,
    }
}

fn shown_place(place: ToolbarPlace) -> oryn_ui::ToolbarPlace {
    match place {
        ToolbarPlace::Top => oryn_ui::ToolbarPlace::Top,
        ToolbarPlace::Bottom => oryn_ui::ToolbarPlace::Bottom,
        ToolbarPlace::Left => oryn_ui::ToolbarPlace::Left,
        ToolbarPlace::Right => oryn_ui::ToolbarPlace::Right,
    }
}

fn saved_place(place: oryn_ui::ToolbarPlace) -> ToolbarPlace {
    match place {
        oryn_ui::ToolbarPlace::Top => ToolbarPlace::Top,
        oryn_ui::ToolbarPlace::Bottom => ToolbarPlace::Bottom,
        oryn_ui::ToolbarPlace::Left => ToolbarPlace::Left,
        oryn_ui::ToolbarPlace::Right => ToolbarPlace::Right,
    }
}

fn shown_comparer(with: Comparer) -> oryn_ui::Comparer {
    match with {
        Comparer::Automatic => oryn_ui::Comparer::Automatic,
        Comparer::Program(name) => oryn_ui::Comparer::Program(name),
        Comparer::Command(line) => oryn_ui::Comparer::Command(line),
    }
}

fn saved_comparer(with: &oryn_ui::Comparer) -> Comparer {
    match with {
        oryn_ui::Comparer::Automatic => Comparer::Automatic,
        oryn_ui::Comparer::Program(name) => Comparer::Program(name.clone()),
        oryn_ui::Comparer::Command(line) => Comparer::Command(line.clone()),
    }
}

fn names(programs: &[Program]) -> Vec<String> {
    programs
        .iter()
        .map(|program| program.name.clone())
        .collect()
}

fn compare([left, right]: &[PathBuf; 2], with: &Comparer, places: impl Fn() -> Places) -> String {
    match same_content(left, right) {
        Err(why) => return plain_error(&why),
        Ok(true) => return tr!("The two files are the same").into(),
        Ok(false) => {}
    }
    let program = match with {
        Comparer::Command(line) => places().command(line),
        Comparer::Automatic => (places().programs().into_iter().next())
            .ok_or_else(|| tr!("Choose a program to open them with in Settings").into()),
        Comparer::Program(name) => (places().programs().into_iter())
            .find(|program| program.name == *name)
            .ok_or_else(|| {
                tr!(
                    "{name} was not found. Choose a program in Settings",
                    name = name
                )
            }),
    };
    let started = program.and_then(|program| match program.start(left, right) {
        Ok(()) => Ok(tr!("Opening them in {name}", name = program.name)),
        Err(why) => Err(plain_error(&tr!(
            "Cannot start {name}: {why}",
            name = program.name,
            why = why
        ))),
    });
    tr!(
        "The files differ. {then}",
        then = started.unwrap_or_else(|why| why)
    )
}

fn pins() -> Option<Vec<PathBuf>> {
    let path = Favorites::path().filter(|path| path.is_file())?;
    Some(Favorites::load_from(&path, &host::home()).paths)
}

fn pin(folder: &Path, on: bool, shown: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let file = Favorites::path().ok_or(tr!("There is no folder to keep them in"))?;
    change_favourites(&file, folder, on, shown).map_err(|error| plain_error(&error.to_string()))
}

fn change_favourites(
    file: &Path,
    folder: &Path,
    on: bool,
    shown: &[PathBuf],
) -> io::Result<Vec<PathBuf>> {
    let mut favourites = match File::open(file) {
        Ok(_) => Favorites::load_from(file, &host::home()),
        Err(error) if error.kind() == ErrorKind::NotFound => Favorites {
            paths: shown.to_vec(),
        },
        Err(error) => return Err(error),
    };
    let changed = if on {
        favourites.add(folder)
    } else {
        favourites.remove(folder)
    };
    if changed {
        favourites.save_to(file)?;
    }
    Ok(favourites.paths)
}

fn find(search: &Search) -> Result<Hunt, String> {
    let root = root(search)?;
    let query = match search.all {
        true => FindQuery {
            root: root.clone(),
            hidden: search.hidden,
            limit: MOST_LISTED,
            all: true,
            ..FindQuery::default()
        },
        false => FindQuery {
            limit: MOST,
            ..kept("", search)?.query()?
        },
    };
    let finder = Finder::new(query)?;
    Ok(Box::new(move |stop, pass_on| {
        let done = finder.run(stop, |found| pass_on(hit(&found)));
        Searched {
            more: done.more,
            unread: done.unread,
            gone: done.unread > 0 && root.read_dir().is_err(),
        }
    }))
}

fn hit(found: &find::Hit) -> Hit {
    let path = &found.path;
    let name = path.file_name().unwrap_or(path.as_os_str());
    let parent = path.parent().unwrap_or(path);
    Hit {
        parent: parent.into(),
        name: name.to_string_lossy().into(),
        folder: found.is_dir || (found.is_link && path.is_dir()),
        link: found.is_link,
        hidden: found.hidden,
        size: found.size,
        modified: found.modified,
    }
}

fn look_in(source: Arc<dyn UpdateSource>) -> Look {
    Arc::new(move || newer(source.clone()))
}

fn newer(source: Arc<dyn UpdateSource>) -> Result<Option<Newer>, String> {
    let release = source.latest().map_err(|error| format!("{error:#}"))?;
    Ok(release.map(|release| Newer {
        version: release.version.clone(),
        install: Arc::new(move || install(source.as_ref(), &release)),
    }))
}

fn install(source: &dyn UpdateSource, release: &Release) -> Result<PathBuf, String> {
    if let Plan::Manual(why) = source.plan(release) {
        source.open_page(&release.url);
        return Err(why.into());
    }
    let done = source.install(release);
    done.map_err(|error| plain_error(&format!("{error:#}")))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use anyhow::{Result, bail};
    use oryn_core::tools::launch::Os;
    use oryn_core::update::{Method, Target};
    use oryn_ui::{Location, Protocol, Server};

    use super::*;

    #[derive(Default)]
    struct Canned {
        release: Option<Release>,
        manual: Option<&'static str>,
        fails: bool,
        pages: Mutex<Vec<String>>,
        installs: Mutex<usize>,
    }

    impl UpdateSource for Canned {
        fn latest(&self) -> Result<Option<Release>> {
            if self.fails {
                bail!("No network");
            }
            Ok(self.release.clone())
        }

        fn plan(&self, release: &Release) -> Plan {
            let app = "/Applications/Oryn.app".into();
            self.manual.map_or_else(
                || {
                    Plan::Automatic(Target {
                        asset: release.version.clone(),
                        checksums: String::new(),
                        method: Method::Bundle { app },
                    })
                },
                Plan::Manual,
            )
        }

        fn install(&self, _: &Release) -> Result<PathBuf> {
            if self.fails {
                bail!("No network");
            }
            *self.installs.lock().unwrap() += 1;
            Ok("/Applications/Oryn.app".into())
        }

        fn open_page(&self, url: &str) {
            self.pages.lock().unwrap().push(url.into());
        }
    }

    fn release() -> Release {
        Release {
            version: "9.9.9".into(),
            url: "page".into(),
            assets: Vec::new(),
        }
    }

    fn canned() -> Canned {
        Canned {
            release: Some(release()),
            ..Canned::default()
        }
    }

    pub(crate) struct Room(pub PathBuf);

    impl Room {
        pub fn new(name: &str) -> Room {
            let room = std::env::temp_dir().join(format!("oryn-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&room).expect("a folder");
            Room(room)
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).expect("the room goes");
        }
    }

    #[test]
    fn the_first_change_of_the_favourites_keeps_the_folders_that_are_shown() {
        let room = Room::new("first-favourite");
        let file = room.0.join("favorites.json");
        let (a, b, c) = (Path::new("/a"), Path::new("/b"), Path::new("/c"));
        let shown = [a.to_path_buf(), b.to_path_buf()];
        let change = |folder, on| change_favourites(&file, folder, on, &shown).expect("it is kept");
        assert_eq!(change(c, true), [a, b, c]);
        assert_eq!(change(c, true), [a, b, c], "it is there already");
        assert_eq!(change(a, false), [b, c]);
        assert_eq!(change(b, false), [c]);
        assert!(change(c, false).is_empty());
        let kept = Favorites::load_from(&file, &host::home());
        assert!(kept.paths.is_empty(), "a list that is emptied stays empty");
        assert_eq!(change(b, true), [b]);
    }

    #[test]
    fn a_change_of_the_favourites_keeps_what_another_window_added() {
        let room = Room::new("two-windows");
        let file = room.0.join("favorites.json");
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        change_favourites(&file, a, true, &[]).expect("it is kept");
        assert_eq!(change_favourites(&file, b, true, &[]).unwrap(), [a, b]);
    }

    #[test]
    fn favourites_that_cannot_be_written_are_told() {
        let room = Room::new("no-favourites");
        let file = room.0.join("file").join("favorites.json");
        std::fs::write(room.0.join("file"), "").expect("a file");
        assert!(change_favourites(&file, Path::new("/a"), true, &[]).is_err());
    }

    #[test]
    fn the_language_is_the_one_that_was_chosen_and_else_that_of_the_system() {
        let room = Room::new("language");
        let file = room.0.join("settings.json");
        let shown = |system: &[&str]| {
            let system = system.iter().map(|code| code.to_string());
            start(Settings::load_from(&file), system, true).settings
        };
        assert_eq!(shown(&["ru-RU", "en-US"]).speaks(), Language::RUSSIAN);
        assert_eq!(shown(&["xx"]).speaks(), Language::ENGLISH);
        for (chosen, speaks) in [
            (Some(Language::ENGLISH), Language::ENGLISH),
            (Some(Language::RUSSIAN), Language::RUSSIAN),
            (None, Language::RUSSIAN),
        ] {
            change_setting(&file, &Setting::Language(chosen)).expect("it is kept");
            let shown = shown(&["ru"]);
            assert_eq!((shown.language, shown.speaks()), (chosen, speaks));
        }
        std::fs::write(&file, r#"{"language": "xx"}"#).expect("a file");
        assert_eq!(shown(&["ru"]).speaks(), Language::RUSSIAN);
    }

    #[test]
    fn a_change_of_the_settings_keeps_what_another_window_saved() {
        let room = Room::new("two-settings");
        let file = room.0.join("settings.json");
        let mut other = Settings::load_from(&file);
        change_setting(&file, &Setting::Updates(false)).expect("it is kept");
        assert!(!Settings::load_from(&file).check_updates, "a new file");
        other.tray = 5;
        other.save_to(&file).expect("it is kept");
        change_setting(&file, &Setting::Updates(false)).expect("it is kept");
        let kept = Settings::load_from(&file);
        assert_eq!((kept.tray, kept.check_updates), (5, false));
    }

    #[test]
    fn settings_that_are_damaged_stay_as_they_are_and_the_user_is_told() {
        let room = Room::new("damaged-settings");
        let file = room.0.join("settings.json");
        std::fs::write(&file, "{ \"tray\": 5, ").expect("a file");
        let error = change_setting(&file, &Setting::Updates(false)).expect_err("it is damaged");
        assert!(error.to_string().contains("settings.json is damaged"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"tray\": 5, ");
    }

    #[test]
    fn the_window_starts_with_the_saved_choice_and_can_look_later_when_it_is_off() {
        for on in [true, false] {
            let saved = Settings {
                check_updates: on,
                ..Settings::default()
            };
            let start = start(saved, [], true);
            assert_eq!(start.settings.updates, Some(on));
            assert!(start.updates.is_some() && start.set.is_some());
            assert!(start.read.is_some() && start.examine.is_some() && start.permit.is_some());
            assert!(
                start.utilities.is_some()
                    && start.parts.is_some()
                    && start.remakes.is_some()
                    && start.dates.is_some()
                    && start.can.is_some()
                    && start.held.is_some()
                    && start.git.is_some()
            );
        }
    }

    #[test]
    fn an_editor_is_kept_and_none_is_that_of_the_system() {
        let room = Room::new("editor");
        let file = room.0.join("settings.json");
        let change = |line: &str| change_setting(&file, &Setting::Editor(line.into()));
        assert!(change("\"kate").is_err());
        assert!(!file.exists());
        for line in ["kate -n", ""] {
            change(line).expect("it is kept");
            let shown = start(Settings::load_from(&file), [], true).settings;
            assert_eq!(shown.editor, line);
        }
    }

    #[test]
    fn the_new_look_is_offered_once_and_only_to_those_who_used_oryn_before() {
        let room = Room::new("new-look");
        let file = room.0.join("settings.json");
        let offers = |was_open| {
            let settings = Settings::load_from(&file);
            offers_look(Some(file.clone()), &settings, was_open)
        };
        assert!(!offers(false), "a new user is not asked");
        assert!(!offers(true), "and neither at the next start");
        std::fs::remove_file(&file).expect("it goes");
        assert!(offers(true), "who kept all settings is asked");
        std::fs::write(&file, r#"{"theme":"mint","fromAnotherVersion":7}"#).expect("a file");
        assert!(offers(false), "and who comes from the old window");
        assert!(!offers(true), "once is enough");
        let kept = std::fs::read_to_string(&file).expect("the file");
        assert!(kept.contains("fromAnotherVersion"), "{kept}");
        assert_eq!(Settings::load_from(&file).theme, ThemeChoice::Mint);
    }

    #[test]
    fn the_new_look_is_not_offered_when_that_cannot_be_noted() {
        let room = Room::new("new-look-unkept");
        let file = room.0.join("a file").join("settings.json");
        std::fs::write(room.0.join("a file"), "").expect("a file");
        assert!(!offers_look(Some(file), &Settings::default(), true));
        assert!(!offers_look(None, &Settings::default(), true));
    }

    #[test]
    fn a_command_that_cannot_be_is_not_kept() {
        let room = Room::new("command");
        let file = room.0.join("settings.json");
        let change = |line: &str| {
            let with = oryn_ui::Comparer::Command(line.into());
            change_setting(&file, &Setting::Compare(with))
        };
        let error = change("\"mydiff").expect_err("no closing quote");
        assert_eq!(error.to_string(), "Missing closing quote.");
        assert!(!file.exists());
        change("mydiff -x").expect("it is kept");
        let shown = start(Settings::load_from(&file), [], true).settings.compare;
        assert_eq!(shown, oryn_ui::Comparer::Command("mydiff -x".into()));
        for with in [
            oryn_ui::Comparer::Program("Meld".into()),
            oryn_ui::Comparer::Automatic,
        ] {
            change_setting(&file, &Setting::Compare(with.clone())).expect("it is kept");
            assert_eq!(
                start(Settings::load_from(&file), [], true).settings.compare,
                with
            );
        }
    }

    fn two_files(room: &Room) -> [PathBuf; 2] {
        ["a.txt", "b.txt"].map(|name| {
            let file = room.0.join(name);
            std::fs::write(&file, name).expect("a file");
            file
        })
    }

    fn nowhere() -> Places {
        Places {
            os: Os::current(),
            apps: Vec::new(),
            path: Vec::new(),
        }
    }

    #[test]
    fn files_that_are_the_same_or_cannot_be_read_open_nothing() {
        let room = Room::new("same");
        let [a, b] = two_files(&room);
        let no_look = || -> Places { panic!("it needs no program") };
        let say = |files| compare(&files, &Comparer::Automatic, no_look);
        std::fs::write(&b, "a.txt").expect("a file");
        assert_eq!(say([a.clone(), b]), "The two files are the same");
        let gone = say([a, room.0.join("gone.txt")]);
        assert!(gone.starts_with("Cannot read gone.txt: "), "{gone}");
        assert!(!gone.contains("os error"), "{gone}");
    }

    #[test]
    fn without_a_program_the_files_are_still_compared() {
        let room = Room::new("no-program");
        let files = two_files(&room);
        for (with, why) in [
            (
                Comparer::Automatic,
                "Choose a program to open them with in Settings",
            ),
            (
                Comparer::Program("Meld".into()),
                "Meld was not found. Choose a program in Settings",
            ),
            (
                Comparer::Command("mydiff -x".into()),
                "There is no program mydiff",
            ),
        ] {
            let said = compare(&files, &with, nowhere);
            assert_eq!(said, format!("The files differ. {why}"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_does_not_start_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let room = Room::new("broken-program");
        let files = two_files(&room);
        let file = room.0.join("code");
        std::fs::write(&file, "#!/no/such/shell\n").expect("a script");
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&file, mode).expect("it may run");
        let places = || Places {
            os: Os::Linux,
            apps: Vec::new(),
            path: vec![room.0.clone()],
        };
        let said = compare(&files, &Comparer::Command("code".into()), places);
        let right = "The files differ. Cannot start code: ";
        assert!(said.starts_with(right), "{said}");
    }

    #[cfg(unix)]
    #[test]
    fn files_that_differ_open_in_the_program_that_is_chosen_the_left_one_first() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};
        let room = Room::new("programs");
        let files = two_files(&room);
        let places = || Places {
            os: Os::Linux,
            apps: Vec::new(),
            path: vec![room.0.clone()],
        };
        let name = |file: &PathBuf| file.display().to_string();
        let paths = format!("{}\n{}\n", name(&files[0]), name(&files[1]));
        for program in ["kdiff3", "code"] {
            let file = room.0.join(program);
            let text = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.new\"\nmv \"$0.new\" \"$0.out\"\n";
            std::fs::write(&file, text).expect("a script");
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&file, mode).expect("it runs");
        }
        for (with, program, title, args) in [
            (Comparer::Automatic, "kdiff3", "KDiff3", ""),
            (
                Comparer::Program("VS Code".into()),
                "code",
                "VS Code",
                "--diff\n",
            ),
            (
                Comparer::Command("code -n 'a b'".into()),
                "code",
                "code",
                "-n\na b\n",
            ),
        ] {
            let end = Instant::now() + Duration::from_secs(20);
            let right = format!("The files differ. Opening them in {title}");
            while compare(&files, &with, places) != right {
                assert!(Instant::now() < end, "{title} does not start");
            }
            let out = room.0.join(format!("{program}.out"));
            while !out.exists() {
                assert!(Instant::now() < end, "{title} writes nothing");
                std::thread::sleep(Duration::from_millis(5));
            }
            let got = std::fs::read_to_string(&out).expect("the arguments");
            assert_eq!(got, format!("{args}{paths}"));
            std::fs::remove_file(out).expect("it goes");
        }
    }

    #[test]
    fn a_place_that_the_old_window_saved_is_shown_and_a_new_one_is_saved_the_same_way() {
        let room = Room::new("toolbar");
        let file = room.0.join("settings.json");
        let shown = || start(Settings::load_from(&file), [], true).settings.toolbar;
        assert_eq!(shown(), oryn_ui::ToolbarPlace::Top);
        for (name, place) in [
            ("bottom", oryn_ui::ToolbarPlace::Bottom),
            ("left", oryn_ui::ToolbarPlace::Left),
            ("right", oryn_ui::ToolbarPlace::Right),
            ("top", oryn_ui::ToolbarPlace::Top),
        ] {
            let text = format!("{{\n  \"toolbarPlace\": \"{name}\"\n}}");
            std::fs::write(&file, &text).expect("a file");
            assert_eq!(shown(), place);
            std::fs::write(&file, "{}").expect("a file");
            change_setting(&file, &Setting::Toolbar(place)).expect("it is kept");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn the_shortcuts_on_the_toolbar_are_saved_as_the_old_window_did() {
        let room = Room::new("shortcuts");
        let file = room.0.join("settings.json");
        let shown = || {
            start(Settings::load_from(&file), [], true)
                .settings
                .shortcuts
        };
        assert!(!shown());
        for on in [true, false] {
            change_setting(&file, &Setting::Shortcuts(on)).expect("it is kept");
            assert_eq!(shown(), on);
            let text = format!("{{\n  \"toolbarShortcuts\": {on}\n}}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn the_path_bar_in_each_pane_is_saved_as_the_old_window_did() {
        let room = Room::new("pane-paths");
        let file = room.0.join("settings.json");
        let shown = || {
            start(Settings::load_from(&file), [], true)
                .settings
                .pane_paths
        };
        assert!(!shown());
        for on in [true, false] {
            change_setting(&file, &Setting::PanePaths(on)).expect("it is kept");
            assert_eq!(shown(), on);
            let text = format!("{{\n  \"pathBarPerPane\": {on}\n}}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn the_sizes_of_folders_are_saved_as_the_old_window_did() {
        let room = Room::new("folder-sizes");
        let file = room.0.join("settings.json");
        let settings = || start(Settings::load_from(&file), [], true).settings;
        assert!(!settings().folder_sizes);
        for on in [true, false] {
            change_setting(&file, &Setting::FolderSizes(on)).expect("it is kept");
            assert_eq!(settings().folder_sizes, on);
            let text = format!("{{\n  \"autoFolderSizes\": {on}\n}}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn the_look_and_the_ways_of_the_files_are_saved_as_the_old_window_did() {
        let room = Room::new("look");
        let file = room.0.join("settings.json");
        let settings = || start(Settings::load_from(&file), [], true).settings;
        let first = settings();
        assert_eq!((first.theme, first.accent), (None, Accent::Blue));
        assert_eq!(
            (first.scale, first.removal),
            (Scale::of(100), Removal::Trash)
        );
        assert_eq!(first.folders, FoldersFirst::Always);
        let group = |shown| Setting::Group(SideGroup::Disks, shown);
        for (setting, saved) in [
            (Setting::Theme(Some(Theme::Light)), r#"{"theme":"light"}"#),
            (Setting::Theme(Some(Theme::Dark)), r#"{"theme":"dark"}"#),
            (Setting::Theme(Some(Theme::Space)), r#"{"theme":"space"}"#),
            (
                Setting::Theme(Some(Theme::Currant)),
                r#"{"theme":"currant"}"#,
            ),
            (Setting::Theme(Some(Theme::Sand)), r#"{"theme":"sand"}"#),
            (Setting::Theme(Some(Theme::Mint)), r#"{"theme":"mint"}"#),
            (Setting::Theme(Some(Theme::Rolyn)), r#"{"theme":"rolyn"}"#),
            (
                Setting::Theme(Some(Theme::RolynDark)),
                r#"{"theme":"rolyndark"}"#,
            ),
            (
                Setting::Layout(Layout::Whole),
                r#"{"windowLayout":"whole"}"#,
            ),
            (
                Setting::Layout(Layout::Islands),
                r#"{"windowLayout":"islands"}"#,
            ),
            (
                Setting::Backdrop(Backdrop::Glow),
                r#"{"background":"glow"}"#,
            ),
            (
                Setting::Backdrop(Backdrop::None),
                r#"{"background":"none"}"#,
            ),
            (
                Setting::Backdrop(Backdrop::Picture),
                r#"{"background":"picture"}"#,
            ),
            (
                Setting::Backdrop(Backdrop::Glass),
                r#"{"background":"glass"}"#,
            ),
            (
                Setting::Picture("/sea.jpg".into()),
                r#"{"backgroundPicture":"/sea.jpg","background":"picture"}"#,
            ),
            (Setting::Theme(None), r#"{"theme":"system"}"#),
            (Setting::Accent(Accent::Ember), r#"{"tray":2}"#),
            (Setting::Accent(Accent::Blue), r#"{"tray":0}"#),
            (Setting::Scale(Scale::of(125)), r#"{"uiScale":125}"#),
            (
                Setting::Folders(FoldersFirst::Never),
                r#"{"foldersOnTop":"never"}"#,
            ),
            (
                Setting::Folders(FoldersFirst::ExceptByDate),
                r#"{"foldersOnTop":"exceptDate"}"#,
            ),
            (
                Setting::Folders(FoldersFirst::Always),
                r#"{"foldersOnTop":"always"}"#,
            ),
            (Setting::Removal(Removal::ForGood), r#"{"useTrash":false}"#),
            (
                Setting::Removal(Removal::AskThenTrash),
                r#"{"confirmDelete":true,"useTrash":true}"#,
            ),
            (
                Setting::Removal(Removal::Trash),
                r#"{"confirmDelete":false,"useTrash":true}"#,
            ),
            (Setting::Spring(Spring::Never), r#"{"springLoading":false}"#),
            (
                Setting::Spring(Spring::Short),
                r#"{"springDelay":"short","springLoading":true}"#,
            ),
            (
                Setting::Spring(Spring::Normal),
                r#"{"springDelay":"normal","springLoading":true}"#,
            ),
            (
                Setting::Spring(Spring::Long),
                r#"{"springDelay":"long","springLoading":true}"#,
            ),
            (Setting::CheckCopies(true), r#"{"verifyCopies":true}"#),
            (Setting::StartAtHome(true), r#"{"startOnHome":true}"#),
            (Setting::Limit(SpeedLimit(25)), r#"{"speedLimit":25}"#),
            (group(false), r#"{"sidebarHidden":["disks"]}"#),
            (group(true), r#"{"sidebarHidden":[]}"#),
        ] {
            std::fs::write(&file, "{}").expect("a file");
            change_setting(&file, &setting).expect("it is kept");
            let text = std::fs::read_to_string(&file).expect("a file");
            let kept: String = text.split_whitespace().collect();
            assert_eq!(kept, saved, "{setting:?}");
            let mut wanted = first.clone();
            wanted.apply(&setting);
            assert_eq!(settings(), wanted, "{setting:?}");
        }
    }

    #[test]
    fn each_group_of_the_sidebar_is_hidden_on_its_own() {
        let room = Room::new("groups");
        let file = room.0.join("settings.json");
        std::fs::write(&file, r#"{"sidebarHidden": ["servers"]}"#).expect("a file");
        for group in SideGroup::ALL {
            change_setting(&file, &Setting::Group(group, false)).expect("it is kept");
        }
        let settings = Settings::load_from(&file);
        assert_eq!(settings.sidebar_hidden[0], "servers");
        assert_eq!(
            start(settings, [], true).settings.hidden_groups,
            SideGroup::ALL
        );
    }

    #[test]
    fn the_buttons_chosen_in_the_old_window_count_again() {
        let room = Room::new("extras");
        let file = room.0.join("settings.json");
        std::fs::write(&file, r#"{"toolbarButtons":["remote","sync"]}"#).expect("a file");
        let shown = || start(Settings::load_from(&file), [], true).settings.extras;
        assert_eq!(shown(), [ExtraButton::Together].into_iter().collect());
        for extra in ExtraButton::ALL {
            change_setting(&file, &Setting::Extra(extra, true)).expect("it is kept");
            assert!(shown().has(extra));
        }
        change_setting(&file, &Setting::Extra(ExtraButton::Together, false)).expect("it is kept");
        let left = [ExtraButton::AllFiles, ExtraButton::Shelf];
        assert_eq!(shown(), left.into_iter().collect());
        let buttons = Settings::load_from(&file).toolbar_buttons;
        assert!(buttons.shows(ToolbarButton::Remote));
    }

    #[test]
    fn nothing_looks_for_updates_when_the_environment_says_no() {
        let start = start(Settings::default(), [], false);
        assert!(start.updates.is_none());
        assert_eq!(start.settings.updates, None);
    }

    fn found(room: &Room, search: Search) -> Result<(Vec<String>, Searched), String> {
        let search = Search {
            folder: room.0.as_path().into(),
            ..search
        };
        let (mut all, mut hits) = (Vec::new(), Vec::new());
        let done = find(&search)?(&AtomicBool::new(false), &mut |hit| hits.push(hit));
        for hit in hits {
            let parent = hit.parent.local().expect("it is on this computer");
            let below = parent.strip_prefix(&room.0);
            let path = below.expect("it is in the room").join(&hit.name);
            let end = if hit.folder { "/" } else { "" };
            all.push(path.to_string_lossy().replace('\\', "/") + end);
        }
        all.sort();
        Ok((all, done))
    }

    #[test]
    fn a_search_finds_what_the_window_asks_for_and_tells_where_it_is() {
        let room = Room::new("search");
        std::fs::create_dir_all(room.0.join("a/.b")).expect("folders");
        for (path, text) in [
            ("same.txt", "one"),
            ("a/same.txt", "two"),
            ("a/.b/same.txt", "two"),
        ] {
            std::fs::write(room.0.join(path), text).expect("a file");
        }
        let named = |name: &str| Search {
            name: name.into(),
            ..Search::default()
        };
        let all = |search| found(&room, search).expect("it can be done").0;
        assert_eq!(all(named("same")), ["a/same.txt", "same.txt"]);
        assert_eq!(all(named("a")), ["a/", "a/same.txt", "same.txt"]);
        let here = Search {
            here: true,
            ..named("a")
        };
        assert_eq!(all(here), ["a/", "same.txt"]);
        let text = Search {
            text: "TWO".into(),
            hidden: true,
            ..Search::default()
        };
        assert_eq!(all(text.clone()), ["a/.b/same.txt", "a/same.txt"]);
        let mut files = Search {
            all: true,
            ..Search::default()
        };
        assert_eq!(all(files.clone()), ["a/same.txt", "same.txt"]);
        files.hidden = true;
        assert_eq!(all(files).len(), 3);
        assert!(all(Search { case: true, ..text }).is_empty());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&room.0, room.0.join("a/link")).expect("a link");
            assert_eq!(all(named("link")), ["a/link/"], "it is not followed");
        }
    }

    #[test]
    fn a_folder_on_a_server_is_not_searched_here() {
        let room = Room::new("far-search");
        std::fs::write(room.0.join("a.txt"), "").expect("a file");
        let server = Server {
            protocol: Protocol::Sftp,
            user: "me".into(),
            host: "box".into(),
            port: 22,
        };
        let path = room.0.to_string_lossy().into();
        let search = Search {
            folder: Location::There { server, path },
            name: "a".into(),
            ..Search::default()
        };
        let why = find(&search).err().expect("it cannot be done");
        assert!(why.contains("server"), "{why}");
    }

    #[test]
    fn a_search_that_cannot_be_done_says_why_before_it_begins() {
        let room = Room::new("no-search");
        let trouble = |search| found(&room, search).expect_err("it cannot be done");
        let blank = trouble(Search::default());
        assert!(blank.starts_with("Type a name"), "{blank}");
        let size = Search {
            size: "10".into(),
            ..Search::default()
        };
        assert!(trouble(size).starts_with("Size: "));
        let modified = Search {
            modified: "soon".into(),
            ..Search::default()
        };
        assert!(trouble(modified).starts_with("Modified: "));
        let name = Search {
            name: "(".into(),
            regex: true,
            ..Search::default()
        };
        assert_eq!(trouble(name), "Name: unclosed group");
    }

    #[test]
    fn a_search_says_when_it_found_too_much() {
        let room = Room::new("too-much");
        for i in 0..=MOST {
            std::fs::write(room.0.join(format!("{i}")), "").expect("a file");
        }
        let all = Search {
            name: "*".into(),
            ..Search::default()
        };
        let (names, done) = found(&room, all).expect("it can be done");
        assert_eq!((names.len(), done.more), (MOST, true));
    }

    #[test]
    fn a_newer_release_is_offered_and_put_in_place() {
        assert!(matches!(newer(Arc::new(Canned::default())), Ok(None)));
        let found = newer(Arc::new(canned())).expect("an answer");
        let found = found.expect("a release");
        assert_eq!(found.version, "9.9.9");
        let app = (found.install)().expect("it is in place");
        assert_eq!(app, Path::new("/Applications/Oryn.app"));
    }

    #[test]
    fn an_update_found_later_goes_where_oryn_started() {
        let source = Arc::new(canned());
        let look = look_in(source.clone());
        for _ in 0..2 {
            let found = look().expect("an answer").expect("a release");
            (found.install)().expect("it is in place");
        }
        assert_eq!(*source.installs.lock().unwrap(), 2);
    }

    #[test]
    fn a_look_that_fails_is_not_taken_for_no_update() {
        let source = Canned {
            fails: true,
            ..canned()
        };
        let trouble = newer(Arc::new(source)).err();
        assert_eq!(trouble.as_deref(), Some("No network"));
    }

    #[test]
    fn an_update_that_fails_says_why() {
        let source = Canned {
            fails: true,
            ..canned()
        };
        let trouble = install(&source, &release()).expect_err("no update");
        assert!(trouble.contains("No network"), "{trouble}");
        assert!(source.pages.lock().unwrap().is_empty());
    }

    #[test]
    fn an_app_that_cannot_update_itself_opens_the_page_of_the_release() {
        let source = Canned {
            manual: Some("Move Oryn to Applications."),
            ..canned()
        };
        let trouble = install(&source, &release()).expect_err("no update");
        assert_eq!(trouble, "Move Oryn to Applications.");
        assert_eq!(*source.pages.lock().unwrap(), ["page"]);
    }
}
