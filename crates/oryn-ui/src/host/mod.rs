mod browser;
mod packed;
mod read;
mod search;
#[cfg(test)]
mod shed;
mod state;
mod tagged;
mod work;

use std::fmt::Display;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use organza::{App, FrameInfo, Key, Ui, WindowIcon, WindowOptions};

use crate::folder::tag_at;
use crate::header::WINDOW_BUTTONS;
use crate::system::{MAC, WINDOWS};
use crate::{
    Change, Comparer, Found, Hit, Mode, OtherPane, Packing, Search, Searched, Setting, Settings,
    Tags, Theme, Traits, Troubles, Way, archive_stem,
};
use browser::Leave;
use packed::Shelf;
use state::State;
use work::unfinished;

pub use browser::{Browser, home, list};
#[cfg(target_os = "macos")]
pub use organza_macos::PageAlloc;

#[derive(Default)]
pub struct Start {
    pub folder: Option<PathBuf>,
    pub last: Option<PathBuf>,
    /// The Favourites in the sidebar, or none to show the usual folders.
    pub pins: Option<Vec<PathBuf>>,
    pub pin: Option<Pin>,
    pub updates: Option<Look>,
    pub settings: Settings,
    pub set: Option<Set>,
    pub read: Option<Read>,
    pub comparers: Option<FindComparers>,
    pub compare: Option<Compare>,
    pub examine: Option<Examine>,
    pub permit: Option<Permit>,
    pub tags: Option<Arc<dyn KeepTags>>,
    pub archives: Option<Arc<dyn Archives>>,
    pub find: Option<Find>,
    pub theme: Option<Theme>,
    pub mode: Option<Mode>,
}

/// Adds a folder to the Favourites that are kept, or takes it away, and returns
/// them all. They start as the folders in the last argument when none are kept
/// yet. The window waits for it.
pub type Pin = Box<dyn Fn(&Path, bool, &[PathBuf]) -> Result<Vec<PathBuf>, String>>;

/// Keeps a value that the user changed in the Settings panel. The window waits for it.
pub type Set = Box<dyn Fn(&Setting) -> Result<(), String>>;

/// Finds the names of the programs that can compare files, the one to use without a choice of the
/// user first. It may take a while.
pub type FindComparers = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Compares two files, opens them in a program when they differ, and returns what there is to say.
/// It may take a while.
pub type Compare = Arc<dyn Fn(&[PathBuf; 2], &Comparer) -> String + Send + Sync>;

/// Finds what Quick View shows of a file, or says why it cannot be read. It may take a while.
pub type Read = Arc<dyn Fn(&Path, Way) -> Result<Found, String> + Send + Sync>;

/// Finds what Properties shows of files, and tells it each time it knows more,
/// until the flag is set. It may take a while.
pub type Examine = Arc<dyn Fn(&[PathBuf], &AtomicBool, &mut Tell) + Send + Sync>;
pub type Tell<'a> = dyn FnMut(Result<Traits, String>) + 'a;

/// Changes what may be done with a file, and tells of each one that is changed
/// or why it is not. It ends when it is told so. A link in a folder is passed
/// over, with None. A folder that is changed, but whose contents cannot be
/// read, is told of twice in a row.
pub type Permit = Arc<dyn Fn(&Path, Change, &mut Permitted) + Send + Sync>;
pub type Permitted<'a> = dyn FnMut(&Path, Option<io::Result<()>>) -> bool + 'a;

/// Keeps the tags of files.
pub trait KeepTags: Send + Sync {
    /// Reads them as they are now. It may take a while.
    fn read(&self) -> Tags;

    /// Gives the files the tag with this name, or takes it away, and returns all
    /// as they are then. The window waits for it.
    fn set(&self, files: &[PathBuf], tag: &str, on: bool) -> Result<Tags, String>;

    /// Has the tags go along with files that went from the first path of each
    /// pair to the second, one after the other, with all that is in them. What
    /// had been at a second path loses its tags, which are returned.
    fn go_along(&self, moves: &[(PathBuf, PathBuf)]) -> Result<Vec<Tagged>, String>;

    /// Has the tags go back with the files in the same way, and gives what came
    /// back to a place that they had taken the tags that it had `lost`.
    fn go_back(&self, moves: &[(PathBuf, PathBuf)], lost: &[Tagged]) -> Result<(), String>;
}

pub trait Archives: Send + Sync {
    fn extract(&self, archive: &Path, to: &Path, step: &mut Step) -> Result<Troubles, String>;

    fn compress(
        &self,
        files: &[PathBuf],
        to: &Path,
        packing: Packing,
        step: &mut Step,
    ) -> Result<(), String>;

    fn split(&self, path: &Path) -> Option<(PathBuf, String)>;

    fn list(&self, archive: &Path, folder: &str) -> Result<Vec<Packed>, String>;

    fn weigh(&self, files: &Inside) -> Result<Weight, String>;

    fn take_out(&self, files: &Inside, to: &Path, step: &mut Step) -> Result<Troubles, String>;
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

/// The path of a file and the names of its tags.
pub type Tagged = (PathBuf, Vec<String>);

/// Reads what the user searches for, and says why when it cannot be searched for.
/// The window waits for it, so the search itself comes back to be done later.
pub type Find = Box<dyn Fn(&Search) -> Result<Hunt, String>>;

/// Searches until the end or until it is told to stop, on a thread of its own, and
/// passes on what it finds.
pub type Hunt = Box<dyn FnOnce(&AtomicBool, &mut dyn FnMut(Hit)) -> Searched + Send>;

/// Looks for an Oryn that is newer than this one. It may take a while.
pub type Look = Arc<dyn Fn() -> Result<Option<Newer>, String> + Send + Sync>;

pub struct Newer {
    pub version: String,
    pub install: Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>,
}

pub fn run(mut start: Start) -> ! {
    let notes = notes();
    let file = notes.join("state");
    let State {
        mut view,
        mut files,
        folder,
        other,
    } = State::load(&file);
    if !organza_desktop::dark_appearance() {
        view.theme = Theme::Light;
    }
    view.theme = start.theme.unwrap_or(view.theme);
    files.mode = start.mode.unwrap_or(files.mode);
    let folder = first_folder([start.folder.take(), folder, start.last.take()]);
    let other = other.map(with_folder);
    let options = WindowOptions {
        title: "Oryn".into(),
        width: 1440.,
        height: 900.,
        clear: view.theme.window_color(),
        min_size: Some((640., 420.)),
        icon: if MAC { None } else { icon() },
        fit_screen: !MAC,
        decorations: !MAC,
        window_buttons: MAC.then_some(WINDOW_BUTTONS),
        ..Default::default()
    };
    organza_desktop::run(options, move |ui| {
        let wake = || organza_desktop::on_main(|ui| ui.wake_at(Instant::now()));
        let mut browser = Browser::new(ui, &folder, start.pins.as_deref(), view, files, wake);
        browser.notes = Some(notes.clone());
        browser.begin(ui, start);
        if let Some(other) = other {
            browser.window.open_other(ui, other);
        }
        std::thread::spawn(move || {
            unfinished::clear(&notes);
            Shelf::new(Some(&notes)).clear();
        });
        Box::new(Program { browser, file })
    })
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

/// The first of them that is there. The files of a tag can always be listed.
fn first_folder(wanted: [Option<PathBuf>; 3]) -> PathBuf {
    let there = |folder: PathBuf| {
        if folder.to_str().and_then(tag_at).is_some() {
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

/// The pane with a folder that is there: its own, or else the home folder.
fn with_folder(other: OtherPane) -> OtherPane {
    let folder = first_folder([other.folder.map(PathBuf::from), None, None]);
    OtherPane {
        folder: Some(folder.to_string_lossy().into()),
        ..other
    }
}

/// Writes a line to stderr if it is there. `eprintln!` ends the program when it is not, as after the
/// terminal that started Oryn has closed.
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
        let tag = PathBuf::from("tag:Red");
        assert_eq!(first_folder([gone(), Some(tag.clone()), Some(root)]), tag);
        for (folder, right) in [(there.clone(), &there), (there.join("no"), &home())] {
            let other = OtherPane {
                folder: folder.to_str().map(String::from),
                ..OtherPane::default()
            };
            assert_eq!(with_folder(other).folder.as_deref(), right.to_str());
        }
    }
}
