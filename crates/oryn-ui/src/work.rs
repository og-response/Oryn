//! What the user wants done, mostly with files. The window only asks: the host
//! does it and tells how it went.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::date::Moment;
use crate::folder::Place;
use crate::format::items;
use crate::pack::Packing;
use crate::programs::{OwnCommand, RunAt};
use crate::remake::Remake;
use crate::rights::Change;
use crate::saved::SavedSearch;
use crate::seal::{Seal, Secret, Unseal};
use crate::search::Search;
use crate::settings::Setting;
use crate::shortcuts::ShortcutChange;
use crate::tags::Tag;
use crate::utility::{Bring, Rewrite, Spares, Sum, Thrown};

/// Files and folders of one folder, by their names. Those of more than one have
/// no `folder`, and their whole paths for names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selected {
    pub folder: String,
    pub names: Vec<String>,
}

impl Selected {
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        let folder = Path::new(&self.folder);
        self.names.iter().map(|name| folder.join(name)).collect()
    }

    /// Whether the paths of all are whole.
    fn is_whole(&self) -> bool {
        let whole = |path: &String| Path::new(path).is_absolute();
        let of_many = self.folder.is_empty() && !self.names.is_empty();
        whole(&self.folder) || of_many && self.names.iter().all(whole)
    }

    /// The name of a single one, or how many there are.
    pub(crate) fn words(&self) -> String {
        match &self.names[..] {
            [name] => name.clone(),
            names => items(names.len()),
        }
    }
}

/// One thing the host should do. It says with [`Window::working`] what it is at,
/// and answers with [`Window::worked`].
///
/// [`Window::working`]: crate::Window::working
/// [`Window::worked`]: crate::Window::worked
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// Open the files in the applications that are made for them.
    Open(Selected),
    CopyContents(Vec<PathBuf>),
    PasteAsFile(PathBuf),
    SetDate {
        files: Selected,
        at: Moment,
    },
    OpenWith {
        files: Vec<PathBuf>,
        program: String,
    },
    OpenInEditor(Vec<PathBuf>),
    /// Say whether two files have the same content, and open them in the program
    /// for that when they do not, the first one on the left. The host answers
    /// with [`Window::say`].
    ///
    /// [`Window::say`]: crate::Window::say
    Compare([Place; 2]),
    /// Hold the files for [`Work::Paste`], here and in other applications. That
    /// moves them if `moves`, whatever it says itself.
    Copy {
        files: Selected,
        moves: bool,
    },
    /// Put the files that were copied into this folder, or move them there.
    Paste {
        folder: String,
        moves: bool,
    },
    /// Copy or move files that were dragged to a folder.
    Put {
        files: Vec<PathBuf>,
        to: Place,
        moves: bool,
    },
    /// Look for the folder with the path that the user typed. If the window
    /// `opens` it, the path of a file leads to its folder, and the folder has
    /// to be one that can be read. The answer goes to [`Window::found`].
    ///
    /// [`Window::found`]: crate::Window::found
    FindFolder {
        ticket: u32,
        path: String,
        opens: bool,
    },
    /// Have the user choose a folder in the dialog of the system, which starts
    /// in `start`. The answer goes to [`Window::found`].
    ///
    /// [`Window::found`]: crate::Window::found
    ChooseFolder {
        ticket: u32,
        title: String,
        button: String,
        start: String,
    },
    ChooseFile {
        ticket: u32,
        title: String,
        start: String,
    },
    /// Search in a folder and in all below it. The host says at once with
    /// [`Window::search_begins`] whether it does. What it finds goes to
    /// [`Window::hits`], a batch at a time, and then comes [`Window::searched`].
    /// It goes on only while [`Window::searching`] gives its ticket.
    ///
    /// [`Window::search_begins`]: crate::Window::search_begins
    /// [`Window::hits`]: crate::Window::hits
    /// [`Window::searched`]: crate::Window::searched
    /// [`Window::searching`]: crate::Window::searching
    Search {
        ticket: u32,
        search: Search,
    },
    /// Find the folders that the user goes to often and that fit the query. The
    /// answer goes to [`Window::found_often`].
    ///
    /// [`Window::found_often`]: crate::Window::found_often
    FindOften {
        query: String,
        most: usize,
    },
    ForgetFolders,
    ForgetRecent,
    KeepPins([Vec<String>; 2]),
    /// Keep these changes of the shortcuts, each with its keys or with none for
    /// the usual ones. The answer goes to [`Window::set_shortcuts`].
    ///
    /// [`Window::set_shortcuts`]: crate::Window::set_shortcuts
    SetKeys(Vec<ShortcutChange>),
    /// Keep a command of the user in place of the one with the name `before`. The
    /// answer goes to [`Window::set_own_commands`].
    ///
    /// [`Window::set_own_commands`]: crate::Window::set_own_commands
    PutCommand {
        before: Option<String>,
        command: OwnCommand,
    },
    DropCommand(String),
    PutSearch {
        before: Option<String>,
        search: SavedSearch,
    },
    DropSearch(String),
    PutTag {
        before: Option<String>,
        tag: Tag,
    },
    DropTag(String),
    /// Run the command of the user with this name.
    Run {
        name: String,
        at: RunAt,
    },
    /// Stop the program with this number: see [`Window::set_running`].
    ///
    /// [`Window::set_running`]: crate::Window::set_running
    StopRun(u64),
    /// Copy or move the files to this folder.
    Send {
        files: Selected,
        moves: bool,
        to: PathBuf,
        checks: Option<bool>,
    },
    /// Make a folder.
    NewFolder {
        folder: String,
        name: String,
    },
    Link(Selected),
    FindTarget {
        ticket: u32,
        link: PathBuf,
    },
    NewFile {
        folder: String,
        name: String,
    },
    Gather {
        files: Selected,
        name: String,
    },
    /// Give files of a folder other names: each old one with its new one.
    Rename {
        folder: String,
        names: Vec<(String, String)>,
    },
    Extract(Selected),
    Compress {
        files: Selected,
        name: String,
        packing: Packing,
        password: Option<Secret>,
    },
    Encrypt {
        files: Selected,
        with: Seal,
    },
    Decrypt {
        files: Selected,
        with: Unseal,
    },
    Split {
        file: PathBuf,
        size: u64,
    },
    Join(PathBuf),
    Remake {
        files: Selected,
        how: Remake,
    },
    Trash(Selected),
    TrashSpares(Vec<Spares>),
    Restore(Vec<Thrown>),
    Purge(Vec<Thrown>),
    Sync(Vec<Bring>),
    Rewrite(Vec<Rewrite>),
    KeepSums {
        folder: String,
        name: String,
        sums: Vec<Sum>,
    },
    /// Delete the files for good. The user has been asked.
    Delete(Selected),
    /// Change what may be done with the files.
    Permit {
        files: Selected,
        change: Change,
    },
    /// Take back the last thing that was done, if it is the one with this
    /// number: see [`Outcome::undo`].
    Undo(Option<u64>),
    Redo,
    /// Add a folder to the Favourites in the sidebar, or take it away.
    Pin {
        folder: Place,
        on: bool,
    },
    /// Give the files the tag with this name, or take it away. The host answers
    /// with [`Window::set_tags`].
    ///
    /// [`Window::set_tags`]: crate::Window::set_tags
    Tag {
        files: Selected,
        tag: String,
        on: bool,
    },
    /// Keep a value that the user changed in the Settings panel. The host answers
    /// with [`Window::set_settings`].
    ///
    /// [`Window::set_settings`]: crate::Window::set_settings
    Set(Setting),
    /// Look for the programs that can compare files. The host answers with
    /// [`Window::set_comparers`].
    ///
    /// [`Window::set_comparers`]: crate::Window::set_comparers
    FindComparers,
    /// Stop what is being done.
    Stop,
    Pause(bool),
    PauseWork(u64, bool),
    StopWork(u64),
    Again(Again),
    /// The answer to [`Window::ask`]: what to do with each of the files, or
    /// None to leave them all.
    ///
    /// [`Window::ask`]: crate::Window::ask
    Settle(Option<Vec<Choice>>),
    /// Do what the button of [`Window::offer_update`] says.
    ///
    /// [`Window::offer_update`]: crate::Window::offer_update
    Update,
    /// Quit, whatever the host is at: see [`Window::ask_to_quit`].
    ///
    /// [`Window::ask_to_quit`]: crate::Window::ask_to_quit
    Quit,
    Leave,
}

impl Work {
    /// Whether the paths of all files and folders in it are whole. The others
    /// would start in the folder that Oryn runs in.
    pub(crate) fn is_whole(&self) -> bool {
        let whole = |folder: &str| Path::new(folder).is_absolute();
        match self {
            Work::Open(files) | Work::Trash(files) | Work::Delete(files) => files.is_whole(),
            Work::Extract(files) | Work::Compress { files, .. } => files.is_whole(),
            Work::Encrypt { files, .. } | Work::Decrypt { files, .. } => files.is_whole(),
            Work::Permit { files, .. } | Work::Remake { files, .. } => files.is_whole(),
            Work::Copy { files, .. } | Work::Tag { files, .. } => files.is_whole(),
            Work::Link(files) | Work::SetDate { files, .. } => files.is_whole(),
            Work::FindTarget { link, .. } => link.is_absolute(),
            Work::PasteAsFile(folder) => folder.is_absolute(),
            Work::CopyContents(files) => files.iter().all(|file| file.is_absolute()),
            Work::Gather { files, .. } => files.is_whole(),
            Work::Send { files, to, .. } => files.is_whole() && to.is_absolute(),
            Work::Put { files, to, .. } => {
                files.iter().all(|file| file.is_absolute()) && to.path().is_absolute()
            }
            Work::Split { file, .. } | Work::Join(file) => file.is_absolute(),
            Work::Compare(files) => files.iter().all(|file| file.path().is_absolute()),
            Work::TrashSpares(spares) => {
                let mut paths = spares.iter().flat_map(Spares::paths);
                paths.all(|path| path.is_absolute())
            }
            Work::Sync(all) => all.iter().all(|sync| {
                let from = sync.from.as_ref().map(|half| &half.path);
                sync.to.is_absolute() && from.is_none_or(|from| from.is_absolute())
            }),
            Work::Restore(items) | Work::Purge(items) => items.iter().all(|item| {
                let place = item.place.as_ref();
                item.path.is_absolute() && place.is_none_or(|place| place.is_absolute())
            }),
            Work::Rewrite(all) => all.iter().all(|file| file.path.is_absolute()),
            Work::KeepSums { folder, .. }
            | Work::Paste { folder, .. }
            | Work::NewFolder { folder, .. }
            | Work::NewFile { folder, .. } => whole(folder),
            Work::Rename { folder, names } => {
                let mut both = names.iter().flat_map(|(old, new)| [old, new]);
                whole(folder) || folder.is_empty() && both.all(|path| whole(path))
            }
            Work::FindFolder { .. }
            | Work::ChooseFolder { .. }
            | Work::ChooseFile { .. }
            | Work::Search { .. }
            | Work::FindComparers
            | Work::Undo(_)
            | Work::Redo
            | Work::Pin { .. }
            | Work::Set(_)
            | Work::Stop
            | Work::Pause(_)
            | Work::PauseWork(..)
            | Work::StopWork(_)
            | Work::Settle(_)
            | Work::Update
            | Work::Quit
            | Work::Leave
            | Work::FindOften { .. }
            | Work::ForgetFolders
            | Work::ForgetRecent
            | Work::KeepPins(_)
            | Work::SetKeys(_)
            | Work::PutCommand { .. }
            | Work::DropCommand(_)
            | Work::PutSearch { .. }
            | Work::DropSearch(_)
            | Work::PutTag { .. }
            | Work::DropTag(_)
            | Work::StopRun(_) => true,
            Work::OpenWith { files, .. } | Work::OpenInEditor(files) => {
                files.iter().all(|file| file.is_absolute())
            }
            Work::Again(again) => again.to.is_absolute(),
            Work::Run { at, .. } => at.folder.is_absolute(),
        }
    }
}

/// The folder that a path leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundPath {
    pub folder: PathBuf,
    /// The name of the file in it, if it is the path of a file.
    pub file: Option<String>,
}

impl From<PathBuf> for FoundPath {
    fn from(folder: PathBuf) -> FoundPath {
        FoundPath { folder, file: None }
    }
}

/// How something went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// What was done or why it was not, for the row at the bottom.
    pub words: String,
    /// The number that [`Work::Undo`] takes it back by, if it can be.
    pub undo: Option<u64>,
    /// The files that are new, to select them.
    pub made: Option<Selected>,
    /// What could not be done. The words name the first of it.
    pub troubles: Troubles,
    pub went: Vec<Went>,
    pub again: Option<Again>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Went {
    pub from: PathBuf,
    pub to: PathBuf,
    pub thrown: bool,
}

impl Went {
    pub(crate) fn carry(&self, file: &Path) -> PathBuf {
        let rest = file.strip_prefix(&self.from).unwrap_or(Path::new(""));
        match rest.as_os_str().is_empty() {
            true => self.to.clone(),
            false => self.to.join(rest),
        }
    }
}

pub(crate) struct Steps<'a> {
    all: &'a [Went],
    from: HashMap<&'a Path, Vec<usize>>,
}

impl<'a> Steps<'a> {
    pub fn of(all: &'a [Went]) -> Steps<'a> {
        let mut from: HashMap<&Path, Vec<usize>> = HashMap::new();
        for (at, went) in all.iter().enumerate().filter(|(_, went)| !went.thrown) {
            from.entry(&went.from).or_default().push(at);
        }
        Steps { all, from }
    }

    pub fn after(&self, file: &Path, next: usize) -> Option<(usize, &'a Went)> {
        let steps = file.ancestors().filter_map(|path| self.from.get(path));
        let later = steps.filter_map(|at| at.get(at.partition_point(|&at| at < next)));
        later.min().map(|&at| (at, &self.all[at]))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub job: u64,
    pub words: String,
    pub files: String,
    pub stage: Phase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Runs,
    Paused,
    Waits,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Again {
    pub files: Vec<PathBuf>,
    pub to: PathBuf,
    pub moves: bool,
    pub checks: Option<bool>,
}

/// Files that something could not be done with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Troubles {
    pub count: usize,
    /// These files, or the first ones when there are very many.
    pub list: Vec<Trouble>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub path: String,
    pub why: String,
}

/// Files whose names are taken where they go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clashes {
    pub moves: bool,
    /// The names of the folder they come from and of the one they go to.
    pub from: String,
    pub to: String,
    /// How many files go there, with those whose names are free.
    pub count: usize,
    pub files: Vec<Clash>,
}

/// A name that two files have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub name: String,
    pub coming: Facts,
    pub there: Facts,
}

/// What tells one file from another of the same name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub folder: bool,
    pub size: u64,
    /// The time of the last change, in seconds since 1970 in UTC.
    pub modified: i64,
}

/// What happens to a file whose name is taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// It gets another name.
    #[default]
    KeepBoth,
    /// The file that is there goes to the Trash.
    Replace,
    /// It stays where it is.
    Skip,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_many_folders_are_whole_when_each_path_is() {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        let whole = |folder: &str, names: &[&str]| {
            let files = Selected {
                folder: folder.into(),
                names: names.iter().map(|name| name.to_string()).collect(),
            };
            Work::Trash(files).is_whole()
        };
        let [a, b] = ["a", "b"].map(|name| format!("{root}{name}"));
        assert!(whole(root, &["a"]) && whole("", &[&a, &b]));
        assert!(!whole("", &[&a, "b"]) && !whole("", &[]) && !whole("x", &["a"]));
    }
}
