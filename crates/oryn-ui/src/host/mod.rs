mod browser;
mod state;
mod work;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use organza::{App, FrameInfo, Key, Ui, WindowOptions};

use crate::{Mode, Theme};
use browser::Leave;
use state::State;
use work::unfinished;

pub use browser::{Browser, home, list};
pub use organza_macos::PageAlloc;

#[derive(Default)]
pub struct Start {
    pub folder: Option<PathBuf>,
    pub last: Option<PathBuf>,
    /// The folders in the sidebar, or none to show the usual ones.
    pub pins: Option<Vec<PathBuf>>,
    pub updates: Option<Box<dyn FnOnce() -> Option<Newer> + Send>>,
    pub theme: Option<Theme>,
    pub mode: Option<Mode>,
}

pub struct Newer {
    pub version: String,
    pub install: Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>,
}

pub fn run(start: Start) -> ! {
    let notes = home().join("Library/Application Support/com.kaventro.Oryn.window");
    let file = notes.join("state");
    let State { mut view, folder } = State::load(&file);
    if !organza_macos::dark_appearance() {
        view.theme = Theme::Light;
    }
    view.theme = start.theme.unwrap_or(view.theme);
    view.mode = start.mode.unwrap_or(view.mode);
    let folder = first_folder([start.folder, folder, start.last]);
    let options = WindowOptions {
        title: "Oryn".into(),
        width: 1440.,
        height: 900.,
        clear: view.theme.window_color(),
        min_size: Some((640., 420.)),
        ..Default::default()
    };
    organza_macos::run(options, move |ui| {
        let wake = || organza_macos::on_main(|ui| ui.wake_at(Instant::now()));
        let mut browser = Browser::new(ui, &folder, start.pins.as_deref(), view, wake);
        browser.notes = Some(notes.clone());
        if let Some(look) = start.updates {
            browser.look_for_newer(look);
        }
        std::thread::spawn(move || unfinished::clear(&notes));
        Box::new(Program { browser, file })
    })
}

fn first_folder(wanted: [Option<PathBuf>; 3]) -> PathBuf {
    let there = wanted
        .into_iter()
        .flatten()
        .filter_map(|folder| folder.canonicalize().ok());
    let mut folders = there.filter(|folder| folder.is_dir());
    folders.next().unwrap_or_else(home)
}

struct Program {
    browser: Browser,
    file: PathBuf,
}

impl Program {
    fn leave(&mut self, ui: &mut Ui, leave: Leave) -> ! {
        self.closing(ui);
        if let Leave::Restart(app) = leave {
            let waits = r#"while kill -0 "$0" 2>/dev/null; do sleep 0.1; done; open "$1""#;
            let opens = Command::new("/bin/sh")
                .args(["-c", waits, &std::process::id().to_string()])
                .arg(app)
                .spawn();
            if let Err(error) = opens {
                eprintln!("Oryn does not open again: {error}");
            }
        }
        std::process::exit(0)
    }
}

impl App for Program {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        self.browser.frame(ui, info);
        if let Some(leave) = self.browser.leaves.take() {
            self.leave(ui, leave);
        }
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        self.browser.key(ui, key)
    }

    fn closing(&mut self, ui: &mut Ui) {
        self.browser.closing(ui);
        let window = &self.browser.window;
        let state = State {
            view: window.view(),
            folder: window.path().map(PathBuf::from),
        };
        if let Err(error) = state.save(&self.file) {
            eprintln!("the look of the window is not kept: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_folder_that_is_there_opens() {
        let there = std::env::temp_dir().canonicalize().expect("a folder");
        let gone = || Some(there.join("no such folder"));
        let file = std::env::current_exe().ok();
        let wanted = [gone(), Some(there.clone()), Some("/".into())];
        assert_eq!(first_folder(wanted), there);
        assert_eq!(
            first_folder([file, None, Some("/".into())]),
            PathBuf::from("/")
        );
        assert_eq!(first_folder([gone(), None, None]), home());
    }
}
