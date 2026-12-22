//! Oryn's window as a program: `oryn-window [folder] [--light | --dark] [--list | --grid]`
//!
//! It opens where it was closed, or in the home folder.

#[cfg(target_os = "macos")]
mod browser;
#[cfg(target_os = "macos")]
mod state;
#[cfg(target_os = "macos")]
mod work;

/// Gives large blocks back to the system as soon as they are free.
#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: organza_macos::PageAlloc = organza_macos::PageAlloc;

#[cfg(target_os = "macos")]
fn main() {
    let folder = browser::home().join("Library/Application Support/com.kaventro.Oryn.window");
    program::run(folder);
}

#[cfg(target_os = "macos")]
mod program {
    use std::path::PathBuf;
    use std::time::Instant;

    use organza::{App, FrameInfo, Key, Ui, WindowOptions};
    use oryn_ui::{Mode, Theme};

    use crate::browser::{self, Browser};
    use crate::state::State;
    use crate::work::unfinished;

    /// The window, whose look goes to `file` when it closes.
    struct Program {
        browser: Browser,
        file: PathBuf,
    }

    impl App for Program {
        fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
            self.browser.frame(ui, info);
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

    /// Runs the window as the files in `notes` and the arguments say.
    pub fn run(notes: PathBuf) -> ! {
        let file = notes.join("state");
        let mut state = State::load(&file);
        if !organza_macos::dark_appearance() {
            state.view.theme = Theme::Light;
        }
        for argument in std::env::args().skip(1) {
            match argument.as_str() {
                "--light" => state.view.theme = Theme::Light,
                "--dark" => state.view.theme = Theme::Dark,
                "--list" => state.view.mode = Mode::List,
                "--grid" => state.view.mode = Mode::Grid,
                _ => state.folder = Some(PathBuf::from(argument)),
            }
        }
        let folder = state.folder.and_then(|folder| folder.canonicalize().ok());
        let folder = folder.filter(|folder| folder.is_dir());
        let folder = folder.unwrap_or_else(browser::home);
        let view = state.view;
        let options = WindowOptions {
            title: "Oryn".into(),
            width: 1440.,
            height: 900.,
            clear: view.theme.window_color(),
            min_size: Some((640., 420.)),
            ..Default::default()
        };
        organza_macos::run(options, move |ui| {
            // The frame is drawn only if the news changes what is shown.
            let wake = || organza_macos::on_main(|ui| ui.wake_at(Instant::now()));
            let mut browser = Browser::new(ui, &folder, view, wake);
            browser.notes = Some(notes.clone());
            std::thread::spawn(move || unfinished::clear(&notes));
            Box::new(Program { browser, file })
        })
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("the window runs on macOS");
    std::process::exit(1);
}
