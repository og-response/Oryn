use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use oryn_core::compare::{Comparer, Places, Program, check_command};
use oryn_core::favorites::Favorites;
use oryn_core::plain_error::plain_error;
use oryn_core::settings::Settings;
use oryn_core::update::{Plan, Release};
use oryn_ui::Setting;
use oryn_ui::host::{self, Look, Newer, Start};

use crate::read::read;
use crate::update::{GitHubUpdates, UpdateSource};

pub fn run() -> ! {
    let can_look = std::env::var_os("ORYN_NO_UPDATE_CHECK").is_none();
    host::run(Start {
        folder: std::env::args_os().nth(1).map(PathBuf::from),
        pins: pins(),
        pin: Some(Box::new(pin)),
        ..start(Settings::load(), can_look)
    })
}

/// What the window gets from the saved settings. Unless it `can_look`, it looks for no updates,
/// whatever is saved.
fn start(settings: Settings, can_look: bool) -> Start {
    Start {
        last: settings.left.map(PathBuf::from),
        updates: can_look.then(|| look_in(Arc::new(GitHubUpdates::default()))),
        settings: oryn_ui::Settings {
            updates: can_look.then_some(settings.check_updates),
            compare: shown_comparer(settings.compare_with),
            comparers: None,
        },
        set: Some(Box::new(set)),
        read: Some(Arc::new(read)),
        comparers: Some(Arc::new(|| names(&Places::here().programs()))),
        ..Start::default()
    }
}

fn set(setting: &Setting) -> Result<(), String> {
    let file = Settings::path().ok_or("There is no folder to keep it in")?;
    change_setting(&file, setting).map_err(|error| plain_error(&error.to_string()))
}

/// Changes one value in `file`, which another Oryn may have changed since this one read it.
fn change_setting(file: &Path, setting: &Setting) -> io::Result<()> {
    match setting {
        Setting::Updates(on) => Settings::save_check_updates(file, *on),
        Setting::Compare(with) => {
            if let oryn_ui::Comparer::Command(line) = with {
                check_command(line).map_err(io::Error::other)?;
            }
            Settings::save_compare_with(file, &saved_comparer(with))
        }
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

/// The saved favourites. A list that the user has emptied stays empty.
fn pins() -> Option<Vec<PathBuf>> {
    let path = Favorites::path().filter(|path| path.is_file())?;
    Some(Favorites::load_from(&path, &host::home()).paths)
}

fn pin(folder: &Path, on: bool, shown: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let file = Favorites::path().ok_or("There is no folder to keep them in")?;
    change_favourites(&file, folder, on, shown).map_err(|error| plain_error(&error.to_string()))
}

/// Changes the Favourites in `file`, which another Oryn may have changed since this one read them.
/// They start as the folders that are `shown` when there is no such file.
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
        // A list that cannot be read now must not be replaced.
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

/// Every look asks the source that Oryn started with. It knows where the program is, and Linux gives
/// another path once the file has been replaced.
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
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use anyhow::{Result, bail};
    use oryn_core::update::{Method, Target};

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

    /// A folder for one test, which goes with it.
    struct Room(PathBuf);

    impl Room {
        fn new(name: &str) -> Room {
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
        // Its folder is a file.
        let file = room.0.join("file").join("favorites.json");
        std::fs::write(room.0.join("file"), "").expect("a file");
        assert!(change_favourites(&file, Path::new("/a"), true, &[]).is_err());
    }

    #[test]
    fn a_change_of_the_settings_keeps_what_another_window_saved() {
        let room = Room::new("two-settings");
        let file = room.0.join("settings.json");
        let mut other = Settings::load_from(&file);
        change_setting(&file, &Setting::Updates(false)).expect("it is kept");
        assert!(!Settings::load_from(&file).check_updates, "a new file");
        // The other window started before that, and saves a value that this one does not show.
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
            let start = start(saved, true);
            assert_eq!(start.settings.updates, Some(on));
            assert!(start.updates.is_some() && start.set.is_some());
        }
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
        // It may come later, as with a disk that is away.
        change("mydiff -x").expect("it is kept");
        let shown = start(Settings::load_from(&file), true).settings.compare;
        assert_eq!(shown, oryn_ui::Comparer::Command("mydiff -x".into()));
        for with in [
            oryn_ui::Comparer::Program("Meld".into()),
            oryn_ui::Comparer::Automatic,
        ] {
            change_setting(&file, &Setting::Compare(with.clone())).expect("it is kept");
            assert_eq!(
                start(Settings::load_from(&file), true).settings.compare,
                with
            );
        }
    }

    #[test]
    fn nothing_looks_for_updates_when_the_environment_says_no() {
        let start = start(Settings::default(), false);
        assert!(start.updates.is_none());
        assert_eq!(start.settings.updates, None);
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
