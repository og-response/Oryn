mod browser;
mod state;
mod work;

use std::cell::RefCell;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Instant;

use organza::{App, FrameInfo, Key, Ui, WindowOptions};

use crate::{Mode, Theme};
use browser::Remote;
use state::State;
use work::{Duty, unfinished};

pub use browser::{Browser, list};

#[derive(Clone, Debug, Default)]
pub struct Start {
    pub folder: Option<PathBuf>,
    pub theme: Option<Theme>,
    pub mode: Option<Mode>,
}

thread_local! {
    static REMOTE: RefCell<Option<Remote>> = const { RefCell::new(None) };
    static DUTY: Duty = Duty::default();
}

pub fn run(start: Start) -> ! {
    let launch = Launch::new(start);
    organza_macos::run(launch.options(), move |ui| launch.build(ui))
}

pub fn open(folder: &Path, quit: impl Fn() + 'static) -> io::Result<()> {
    if organza_macos::bring_to_front() {
        REMOTE.with_borrow(|remote| remote.iter().for_each(|r| r.visit(folder)));
        return Ok(());
    }
    let launch = Launch::new(Start {
        folder: Some(folder.into()),
        ..Start::default()
    });
    match organza_macos::open(launch.options(), quit, move |ui| launch.build(ui)) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        opened => opened,
    }
}

pub fn unfinished() -> usize {
    DUTY.with(Duty::unfinished)
}

struct Launch {
    notes: PathBuf,
    state: State,
    folder: PathBuf,
}

impl Launch {
    fn new(start: Start) -> Launch {
        let notes = browser::home().join("Library/Application Support/com.kaventro.Oryn.window");
        let mut state = State::load(&notes.join("state"));
        if !organza_macos::dark_appearance() {
            state.view.theme = Theme::Light;
        }
        state.view.theme = start.theme.unwrap_or(state.view.theme);
        state.view.mode = start.mode.unwrap_or(state.view.mode);
        let folder = start.folder.or(state.folder.take());
        let folder = folder.and_then(|folder| folder.canonicalize().ok());
        let folder = folder.filter(|folder| folder.is_dir());
        Launch {
            folder: folder.unwrap_or_else(browser::home),
            notes,
            state,
        }
    }

    fn options(&self) -> WindowOptions {
        WindowOptions {
            title: "Oryn".into(),
            width: 1440.,
            height: 900.,
            clear: self.state.view.theme.window_color(),
            min_size: Some((640., 420.)),
            ..Default::default()
        }
    }

    fn build(self, ui: &mut Ui) -> Box<dyn App> {
        let Launch {
            notes,
            state,
            folder,
        } = self;
        let wake = || organza_macos::on_main(|ui| ui.wake_at(Instant::now()));
        let mut browser = Browser::new(ui, &folder, state.view, wake);
        browser.notes = Some(notes.clone());
        browser.duty = DUTY.with(Duty::clone);
        REMOTE.set(Some(browser.remote()));
        let file = notes.join("state");
        std::thread::spawn(move || unfinished::clear(&notes));
        Box::new(Program { browser, file })
    }
}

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
        REMOTE.set(None);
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
