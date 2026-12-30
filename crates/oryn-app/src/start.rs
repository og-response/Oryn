use std::path::PathBuf;
use std::sync::Arc;

use oryn_core::favorites::Favorites;
use oryn_core::plain_error::plain_error;
use oryn_core::settings::Settings;
use oryn_core::update::{Plan, Release};
use oryn_ui::host::{self, Look, Newer, Start};

use crate::update::{GitHubUpdates, UpdateSource};

pub fn run() -> ! {
    let settings = Settings::load();
    let looks = settings.check_updates && std::env::var_os("ORYN_NO_UPDATE_CHECK").is_none();
    host::run(Start {
        folder: std::env::args_os().nth(1).map(PathBuf::from),
        last: settings.left.map(PathBuf::from),
        pins: pins(),
        updates: looks.then(|| look_in(Arc::new(GitHubUpdates::default()))),
        ..Start::default()
    })
}

/// The saved favourites. A list that the user has emptied stays empty.
fn pins() -> Option<Vec<PathBuf>> {
    let path = Favorites::path().filter(|path| path.is_file())?;
    Some(Favorites::load_from(&path, &host::home()).paths)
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
