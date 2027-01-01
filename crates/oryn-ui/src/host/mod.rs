mod again;
mod browser;
mod drives;
mod held;
mod locks;
mod openers;
mod own;
mod packed;
mod picture;
mod read;
mod repositories;
mod saved;
mod search;
#[cfg(test)]
mod shed;
mod state;
mod tagged;
mod terminal;
mod work;

use std::fmt::Display;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime};

use organza::{App, FrameInfo, Key, Ui, WindowIcon, WindowOptions};
use oryn_words::tr;

use crate::header::WINDOW_BUTTONS;
use crate::remake::Remake;
use crate::system::{MAC, WINDOWS};
use crate::{
    Call, Change, Comparer, Draft, FarFolder, Finding, Found, GitState, Hit, Hurdle, Job, Location,
    Locked, Mode, Moment, OtherPane, Packing, Rewrite, Seal, Search, Searched, Secret, Seen,
    Setting, Settings, Shells, ShortcutChange, Shortcuts, Spares, Sum, Tag, Tags, Theme, Thrown,
    TitleBar, Traits, Troubles, Unseal, Way, archive_stem,
};
use browser::Leave;
use packed::Shelf;
use state::State;
use work::unfinished;

pub use organza::Image;

pub use browser::{Browser, home, list};
pub use drives::{Drives, drives};
pub use openers::Openers;
#[cfg(target_os = "macos")]
pub use organza_macos::PageAlloc;
pub use own::{KeepCommands, KeepFiles, KeepFolders, KeepTabs, Started};
pub use picture::{Keep, KeepPictures};
pub use saved::KeepSearches;
pub use terminal::SystemShells;

const STATE: &str = "state";

#[derive(Default)]
pub struct Start {
    pub folder: Option<PathBuf>,
    pub last: Option<PathBuf>,
    pub pins: Option<Vec<PathBuf>>,
    pub pin: Option<Pin>,
    pub updates: Option<Look>,
    pub settings: Settings,
    pub set: Option<Set>,
    pub reread: Option<Reread>,
    pub read: Option<Read>,
    pub edit: Option<Edit>,
    pub comparers: Option<FindComparers>,
    pub compare: Option<Compare>,
    pub openers: Option<Arc<dyn Openers>>,
    pub examine: Option<Examine>,
    pub permit: Option<Permit>,
    pub tags: Option<Arc<dyn KeepTags>>,
    pub pictures: Option<Arc<dyn KeepPictures>>,
    pub archives: Option<Arc<dyn Archives>>,
    pub utilities: Option<Arc<dyn Utilities>>,
    pub seals: Option<Arc<dyn Seals>>,
    pub drives: Option<Arc<dyn Drives>>,
    pub parts: Option<Arc<dyn Parts>>,
    pub remakes: Option<Arc<dyn Remakes>>,
    pub dates: Option<Arc<dyn Dates>>,
    pub can: Option<Arc<dyn TrashCan>>,
    pub held: Option<ReadHeld>,
    pub checks: Option<Arc<dyn CheckCopies>>,
    pub git: Option<Arc<dyn Repositories>>,
    pub find: Option<Find>,
    pub shortcuts: Shortcuts,
    pub keep_keys: Option<KeepKeys>,
    pub commands: Option<Arc<dyn KeepCommands>>,
    pub searches: Option<Arc<dyn KeepSearches>>,
    pub folders: Option<Arc<dyn KeepFolders>>,
    pub tabs: Option<Arc<dyn KeepTabs>>,
    pub files: Option<Arc<dyn KeepFiles>>,
    pub shells: Option<Rc<dyn Shells>>,
    pub visit: Option<Visit>,
    pub theme: Option<Theme>,
    pub mode: Option<Mode>,
    /// Whether to ask if the user wants the new look.
    pub offers_look: bool,
}

pub type Pin = Box<dyn Fn(&Path, bool, &[PathBuf]) -> Result<Vec<PathBuf>, String>>;

pub type Set = Box<dyn Fn(&Setting) -> Result<(), String>>;

/// Reads again what the system keeps, after a change of one choice may have changed more.
pub type Reread = Box<dyn Fn(&mut Settings)>;

pub type KeepKeys = Box<dyn Fn(&[ShortcutChange]) -> Result<Shortcuts, String>>;

pub type FindComparers = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

pub type Compare = Arc<dyn Fn(&[PathBuf; 2], &Comparer) -> String + Send + Sync>;

pub type ReadHeld = Arc<dyn Fn(&[PathBuf]) -> Result<Held, String> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    Text {
        text: String,
        lines: usize,
    },
    Picture {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
}

pub type Read = Arc<dyn Fn(&Path, Way) -> Result<Found, String> + Send + Sync>;

pub type Edit = Arc<dyn Fn(&Path) -> Result<(Arc<dyn Draft>, String), String> + Send + Sync>;

pub type Examine = Arc<dyn Fn(&[PathBuf], &AtomicBool, &mut Tell) + Send + Sync>;
pub type Tell<'a> = dyn FnMut(Result<Traits, String>) + 'a;

pub type Permit = Arc<dyn Fn(&Path, Change, &mut Permitted) + Send + Sync>;
pub type Permitted<'a> = dyn FnMut(&Path, Option<io::Result<()>>) -> bool + 'a;

pub trait Utilities: Send + Sync {
    fn run(&self, job: &Job, stop: &AtomicBool, tell: &mut dyn FnMut(Finding));

    fn may_go(&self, spares: &Spares, index: usize) -> Result<(), String>;

    fn is_as_seen(&self, path: &Path, seen: Option<Seen>) -> Result<(), String>;

    fn rewrite(&self, file: &Rewrite) -> Result<Rewrite, String>;

    fn list(&self, sums: &[Sum]) -> Vec<u8>;
}

pub trait Seals: Send + Sync {
    fn seal(&self, file: &Path, to: &Path, with: &Seal, step: &mut Step) -> Result<(), String>;

    fn unseal(&self, file: &Path, to: &Path, with: &Unseal, step: &mut Step) -> Result<(), String>;
}

pub trait CheckCopies: Send + Sync {
    fn is_same(&self, file: &Path, copy: &Path, step: &mut Step) -> io::Result<bool>;
}

pub trait Parts: Send + Sync {
    fn split(
        &self,
        file: &Path,
        size: u64,
        to: &Path,
        step: &mut Step,
    ) -> Result<Vec<PathBuf>, String>;

    fn weigh(&self, first: &Path) -> u64;

    fn join(&self, first: &Path, to: &Path, step: &mut Step) -> Result<Joined, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joined {
    pub parts: usize,
    pub checked: bool,
}

pub trait Dates: Send + Sync {
    fn time_of(&self, at: Moment) -> Result<SystemTime, String>;

    fn set(&self, path: &Path, at: SystemTime) -> io::Result<SystemTime>;
}

pub trait TrashCan: Send + Sync {
    fn note(&self, before: &Path, now: &Path);

    fn is_as_listed(&self, item: &Thrown) -> Result<(), String>;
}

pub trait Remakes: Send + Sync {
    fn remake(
        &self,
        files: &[PathBuf],
        how: Remake,
        to: &Path,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(usize, Result<(), String>),
    );

    fn png(&self, picture: Vec<u8>) -> Result<Vec<u8>, String>;
}

pub trait Repositories: Send + Sync {
    fn find(&self, folder: &Path) -> Vec<PathBuf>;

    fn look(&self, folder: &Path, stop: &AtomicBool) -> Option<GitState>;
}

pub trait KeepTags: Send + Sync {
    fn read(&self) -> Tags;

    fn set(&self, files: &[PathBuf], tag: &str, on: bool) -> Result<Tags, String>;

    fn put(&self, before: Option<&str>, tag: &Tag) -> Result<Tags, String>;

    fn remove(&self, name: &str) -> Result<Tags, String>;

    fn go_along(&self, moves: &[(PathBuf, PathBuf)]) -> Result<Vec<Tagged>, String>;

    fn go_back(&self, moves: &[(PathBuf, PathBuf)], lost: &[Tagged]) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Locked(Locked),
    Failed(String),
}

impl From<String> for Refusal {
    fn from(why: String) -> Refusal {
        Refusal::Failed(why)
    }
}

impl From<Refusal> for String {
    fn from(refusal: Refusal) -> String {
        match refusal {
            Refusal::Locked(_) => tr!("it is locked with a password").into(),
            Refusal::Failed(why) => why,
        }
    }
}

pub trait Archives: Send + Sync {
    fn extract(&self, archive: &Path, to: &Path, step: &mut Step) -> Result<Troubles, Refusal>;

    fn compress(
        &self,
        files: &[PathBuf],
        to: &Path,
        packing: Packing,
        password: Option<&Secret>,
        step: &mut Step,
    ) -> Result<(), String>;

    fn split(&self, path: &Path) -> Option<(PathBuf, String)>;

    fn list(&self, archive: &Path, folder: &str) -> Result<Vec<Packed>, String>;

    fn weigh(&self, files: &Inside) -> Result<Weight, String>;

    fn take_out(&self, files: &Inside, to: &Path, step: &mut Step) -> Result<Troubles, Refusal>;

    fn is_locked(&self, archive: &Path) -> bool;

    fn remember(&self, archive: &Path, password: &Secret);

    fn forget(&self, archive: &Path);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packed {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inside {
    pub archive: PathBuf,
    pub folder: String,
    pub names: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub read: u64,
    pub written: u64,
}

pub type Step<'a> = dyn FnMut(u64) -> bool + 'a;

pub type Tagged = (PathBuf, Vec<String>);

pub type Find = Box<dyn Fn(&Search) -> Result<Hunt, String>>;

pub type Hunt = Box<dyn FnOnce(&AtomicBool, &mut dyn FnMut(Hit)) -> Searched + Send>;

/// Reads a folder on a server, or says what the user has to answer before it can. It may
/// take a while. Nobody waits for it once the flag is set.
pub type Visit = Arc<dyn Fn(&Call, &AtomicBool) -> Result<FarFolder, Hurdle> + Send + Sync>;

pub type Look = Arc<dyn Fn() -> Result<Option<Newer>, String> + Send + Sync>;

pub struct Newer {
    pub version: String,
    pub install: Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>,
}

pub fn run(mut start: Start) -> ! {
    start.settings.speaks().speak();
    let notes = notes();
    let file = notes.join(STATE);
    let State {
        mut view,
        mut files,
        folder,
        other,
        own,
    } = State::load(&file);
    if !organza_desktop::dark_appearance() {
        start.settings.system_theme = Theme::Light;
    }
    start.settings.theme = start.theme.or(start.settings.theme);
    view = view.with(start.settings.skin());
    files.mode = start.mode.unwrap_or(files.mode);
    let at_home = start.settings.start_at_home;
    let folder = opening(start.folder.take(), [folder, start.last.take()], at_home);
    let other = other.map(|other| with_folder(other, at_home));
    let options = WindowOptions {
        title: "Oryn".into(),
        width: 1440.,
        height: 900.,
        clear: view.skin().window_color(),
        min_size: Some((640., 420.)),
        icon: if MAC { None } else { icon() },
        fit_screen: !MAC,
        decorations: TitleBar::HERE == TitleBar::System,
        window_buttons: (TitleBar::HERE == TitleBar::Mac).then_some(WINDOW_BUTTONS),
        ..Default::default()
    };
    organza_desktop::run(options, move |ui| {
        let wake = || organza_desktop::on_main(|ui| ui.wake_at(Instant::now()));
        let mut browser = Browser::new(ui, &folder, start.pins.as_deref(), view, files, wake);
        browser.notes = Some(notes.clone());
        browser.window.set_folder_views(own);
        let offers_look = start.offers_look;
        browser.begin(ui, start);
        if let Some(other) = other {
            browser.window.open_other(ui, other);
        }
        browser.show_pins(ui);
        if offers_look {
            browser.window.offer_new_look(ui);
        }
        std::thread::spawn(move || {
            unfinished::clear(&notes);
            Shelf::new(Some(&notes)).clear();
            locks::clear(&notes);
        });
        Box::new(Program { browser, file })
    })
}

/// Whether the window was open before on this computer.
pub fn was_open() -> bool {
    notes().join(STATE).exists()
}

fn icon() -> Option<WindowIcon> {
    WindowIcon::new(64, 64, include_bytes!("icon.rgba").to_vec())
}

fn notes() -> PathBuf {
    let set = |name| {
        let folder = std::env::var_os(name).map(PathBuf::from);
        folder.filter(|folder| folder.is_absolute())
    };
    if MAC {
        home().join("Library/Application Support/com.kaventro.Oryn.window")
    } else if WINDOWS {
        let local = set("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"));
        local.join("Oryn").join("Window")
    } else {
        let data = set("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share"));
        data.join("Oryn/window")
    }
}

fn opening(named: Option<PathBuf>, kept: [Option<PathBuf>; 2], at_home: bool) -> PathBuf {
    let [now, before] = if at_home { [None, None] } else { kept };
    first_folder([named, now, before])
}

fn first_folder(wanted: [Option<PathBuf>; 3]) -> PathBuf {
    let there = |folder: PathBuf| {
        if Location::from(folder.as_path()).tag().is_some() {
            return Some(folder);
        }
        let folder = organza_files::real_path(outside(&folder)).ok();
        folder.filter(|folder| folder.is_dir())
    };
    let mut folders = wanted.into_iter().flatten().filter_map(there);
    folders.next().unwrap_or_else(home)
}

fn outside(folder: &Path) -> &Path {
    let archive = folder.ancestors().find(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        archive_stem(&name).is_some() && path.is_file()
    });
    archive.and_then(Path::parent).unwrap_or(folder)
}

fn with_folder(other: OtherPane, at_home: bool) -> OtherPane {
    let folder = other.folder.filter(|_| !at_home).map(PathBuf::from);
    let folder = first_folder([folder, None, None]);
    OtherPane {
        folder: Some(folder.to_string_lossy().into()),
        ..other
    }
}

fn note(line: impl Display) {
    let _ = writeln!(io::stderr(), "{line}");
}

struct Program {
    browser: Browser,
    file: PathBuf,
}

impl Program {
    fn leave(&mut self, ui: &mut Ui, leave: Leave) -> ! {
        self.closing(ui);
        if let Leave::Restart(app) = leave
            && let Err(error) = start_again(&app)
        {
            note(format_args!("Oryn does not open again: {error}"));
        }
        std::process::exit(0)
    }
}

fn start_again(app: &Path) -> io::Result<Child> {
    if !MAC {
        return Command::new(app).spawn();
    }
    let waits = r#"while kill -0 "$0" 2>/dev/null; do sleep 0.1; done; open "$1""#;
    Command::new("/bin/sh")
        .args(["-c", waits, &std::process::id().to_string()])
        .arg(app)
        .spawn()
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

    fn may_close(&mut self, ui: &mut Ui) -> bool {
        self.browser.may_close(ui)
    }

    fn closing(&mut self, ui: &mut Ui) {
        self.browser.closing(ui);
        let state = State::of(&self.browser.window);
        if let Err(error) = state.save(&self.file) {
            note(format_args!("the look of the window is not kept: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_folder_that_is_there_opens() {
        let there = organza_files::real_path(&std::env::temp_dir()).expect("a folder");
        let root = there.ancestors().last().expect("a disk").to_path_buf();
        let gone = || Some(there.join("no such folder"));
        let file = std::env::current_exe().ok();
        let wanted = [gone(), Some(there.clone()), Some(root.clone())];
        assert_eq!(first_folder(wanted), there);
        assert_eq!(first_folder([file, None, Some(root.clone())]), root);
        assert_eq!(first_folder([gone(), None, None]), home());
        let archive = there.join(format!("oryn-first-{}.zip", std::process::id()));
        std::fs::write(&archive, "").expect("a file");
        for inside in [archive.clone(), archive.join("docs/deep")] {
            assert_eq!(first_folder([Some(inside), None, None]), there);
        }
        std::fs::remove_file(&archive).expect("the file goes");
        let kept = [Some(there.clone()), None];
        assert_eq!(opening(None, kept.clone(), false), there);
        assert_eq!(opening(None, kept.clone(), true), home());
        assert_eq!(opening(Some(root.clone()), kept, true), root);
        // A pane with a server is kept without a folder.
        let far = OtherPane {
            shown: true,
            ..OtherPane::default()
        };
        let other = with_folder(far, false);
        assert!(other.shown);
        assert_eq!(other.folder.map(PathBuf::from), Some(home()));
        let tag = PathBuf::from("tag:Red");
        assert_eq!(first_folder([gone(), Some(tag.clone()), Some(root)]), tag);
        for (folder, right) in [(there.clone(), &there), (there.join("no"), &home())] {
            let other = OtherPane {
                folder: folder.to_str().map(String::from),
                ..OtherPane::default()
            };
            let shown = with_folder(other.clone(), false).folder;
            assert_eq!(shown.as_deref(), right.to_str());
            assert_eq!(with_folder(other, true).folder.as_deref(), home().to_str());
        }
    }
}
