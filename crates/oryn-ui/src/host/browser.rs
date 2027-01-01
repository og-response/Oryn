use std::ffi::{OsStr, OsString};
use std::fs::{DirEntry, Metadata};
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf, is_separator};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::kind::is_app;
use crate::saved::search_path;
use crate::system::{MAC, WINDOWS, trash};
use crate::work::ON_SERVER;
use crate::{
    Again, Call, Contents, Crumb, Disk, EditRequest, EditTask, Edited, ExamineRequest, FarFolder,
    FileView, Finding, Folder, FoundHit, FoundPath, Hurdle, JobRequest, ListRequest, Location,
    Locked, OwnCommand, PageRequest, PictureRequest, PictureTicket, Place, PlaceGroup, PlaceKind,
    ReadRequest, SavedSearch, Search, Searched, Selected, Server, Setting, Settings, Shortcuts,
    SideGroup, SidebarPlace, Solver, Tag, Tags, Traits, Unfinished, View, Window, Work,
};
use organza::{App, FileDialog, FrameInfo, Image, Key, Ui};
use organza_files::{Entry, ListingBuilder, UserFolder, Watch, user_folder};
use oryn_words::{later, tr, translated};

use super::again::look_again;
use super::drives::{Board, Drive};
use super::held::held;
use super::locks::{Hold, Locks};
use super::own::Programs;
use super::packed::{self, Shelf};
use super::picture::{at_once, bring};
use super::read::contents;
use super::repositories::{Looks, Seen};
use super::search::Running;
use super::tagged::tagged;
use super::work::pace::Ways;
use super::work::{News, Pasted, Task, Tools, Worker, why};
use super::{
    Archives, CheckCopies, Compare, Dates, Edit, Examine, Find, FindComparers, Held, KeepCommands,
    KeepFiles, KeepFolders, KeepKeys, KeepPictures, KeepSearches, KeepTabs, KeepTags, Look, Newer,
    Openers, Parts, Permit, Pin, Read, ReadHeld, Remakes, Repositories, Reread, Seals, Set, Start,
    TrashCan, Utilities, Visit, note,
};

const READS: usize = 2;
const REST: u32 = 9;
const LOOK_AGAIN: Duration = Duration::from_secs(4 * 60 * 60);
const LOOK_SOON: Duration = Duration::from_secs(5 * 60);

pub(super) enum Answer {
    Listed {
        ticket: u32,
        visit: bool,
        folder: Result<Folder, String>,
        path: String,
        watch: Option<Watching>,
        took: Duration,
        hold: Option<Hold>,
    },
    Visited(u32, Result<Folder, Hurdle>),
    Pictured(PictureTicket, Option<Image>),
    Kept,
    Read(u32, Result<Contents, String>),
    Page(PageRequest, Option<Image>),
    Edited(u32, Result<Edited, String>),
    Found(u32, Result<FoundPath, String>),
    Examined(u32, Result<Traits, String>),
    Finding(u32, Finding),
    Searched(u32, Option<Searched>),
    LookedAgain(u32, Vec<FoundHit>),
    Closed(String),
    Work(News),
    Locked(Locked, Solver),
    Looked(Result<Option<Newer>, String>),
    Installed(Newer, Result<PathBuf, String>),
    Comparers(Vec<String>),
    Compared(String),
    Held(u64, Result<Held, String>),
    Opened(Result<Option<Vec<String>>, String>),
    Drives(Vec<(String, PathBuf)>),
    Room(PathBuf, Option<Disk>),
    Tags(u32, Tags),
    Git(Seen),
    Commands(Result<Vec<OwnCommand>, String>),
    Searches(Result<Vec<SavedSearch>, String>),
    Ran(u64, Option<String>),
    Often(Vec<String>),
}

#[derive(Default)]
enum Update {
    #[default]
    None,
    Newer(Newer),
    Getting,
    Ready(PathBuf),
}

struct Lookout {
    look: Look,
    next: Option<Instant>,
}

pub enum Leave {
    Quit,
    Restart(PathBuf),
}

pub(super) struct Watching {
    changed: Arc<AtomicBool>,
    _watch: Watch,
}

impl Watching {
    pub(super) fn new(path: &Path, wake: fn()) -> Option<Watching> {
        let changed = Arc::new(AtomicBool::new(false));
        let heard = changed.clone();
        let watch = Watch::new(path, move || {
            if !heard.swap(true, Ordering::AcqRel) {
                wake();
            }
        });
        Some(Watching {
            changed,
            _watch: watch.ok()?,
        })
    }

    pub(super) fn take(&self) -> bool {
        self.changed.swap(false, Ordering::AcqRel)
    }
}

struct Watched {
    path: String,
    watch: Option<Watching>,
    read: Instant,
    took: Duration,
}

#[derive(Clone)]
pub(super) struct Outbox {
    pub(super) sender: Sender<Answer>,
    pub(super) wake: fn(),
}

impl Outbox {
    pub(super) fn send(&self, answer: Answer) {
        let _ = self.sender.send(answer);
        (self.wake)();
    }

    pub(super) fn start(&self, work: impl FnOnce(&Outbox) -> Answer + Send + 'static) {
        let outbox = self.clone();
        thread::spawn(move || outbox.send(work(&outbox)));
    }
}

pub struct Browser {
    pub window: Window,
    pub notes: Option<PathBuf>,
    pub leaves: Option<Leave>,
    pub pin: Option<Pin>,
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
    locks: Option<Arc<Locks>>,
    pub utilities: Option<Arc<dyn Utilities>>,
    pub seals: Option<Arc<dyn Seals>>,
    pub parts: Option<Arc<dyn Parts>>,
    pub remakes: Option<Arc<dyn Remakes>>,
    pub dates: Option<Arc<dyn Dates>>,
    pub can: Option<Arc<dyn TrashCan>>,
    pub held: Option<ReadHeld>,
    copies: u64,
    pub checks: Option<Arc<dyn CheckCopies>>,
    ways: Arc<Ways>,
    pub git: Option<Arc<dyn Repositories>>,
    looks: Looks,
    tags_asked: u32,
    tags_shown: u32,
    tags_used: Vec<Tag>,
    pub find: Option<Find>,
    pub commands: Option<Arc<dyn KeepCommands>>,
    pub searches: Option<Arc<dyn KeepSearches>>,
    pub folders: Option<Arc<dyn KeepFolders>>,
    pub tabs: Option<Arc<dyn KeepTabs>>,
    pub files: Option<Arc<dyn KeepFiles>>,
    pub(super) keep_keys: Option<KeepKeys>,
    pub(super) shortcuts: Shortcuts,
    pub(super) own: Vec<OwnCommand>,
    pub(super) saved: Vec<SavedSearch>,
    pub(super) programs: Programs,
    pub visit: Option<Visit>,
    /// The folders on servers that are being read, each with what stops it.
    calls: Vec<(u32, Arc<AtomicBool>)>,
    search: Option<Running>,
    pub(super) settings: Settings,
    pins: Option<Vec<PathBuf>>,
    drives: Board,
    cut: Vec<PathBuf>,
    update: Update,
    lookout: Option<Lookout>,
    worker: Option<Worker>,
    working: Option<u64>,
    shown: Option<u64>,
    pub(super) outbox: Outbox,
    answers: Receiver<Answer>,
    making: usize,
    making_most: usize,
    reading: usize,
    drawing: bool,
    watched: Vec<Watched>,
}

fn pasted(ui: &mut Ui) -> Option<Pasted> {
    let text = ui.copied_text().filter(|text| !text.is_empty());
    text.map(Pasted::Text)
        .or_else(|| ui.copied_picture().map(Pasted::Picture))
}

impl Browser {
    pub fn new(
        ui: &mut Ui,
        folder: &Path,
        pins: Option<&[PathBuf]>,
        view: View,
        files: FileView,
        wake: fn(),
    ) -> Browser {
        let home = home();
        let root = home.ancestors().last().unwrap_or(&home);
        let drives = Board::new(root_name(root), root.to_path_buf());
        let mut window = Window::new(ui, places(pins, &drives.known, &[], &[], &[]), view, files);
        window.visit(folder);
        let (sender, answers) = channel();
        Browser {
            window,
            notes: None,
            leaves: None,
            pin: None,
            set: None,
            reread: None,
            read: None,
            edit: None,
            comparers: None,
            compare: None,
            openers: None,
            examine: None,
            permit: None,
            tags: None,
            pictures: None,
            archives: None,
            locks: None,
            utilities: None,
            seals: None,
            parts: None,
            remakes: None,
            dates: None,
            can: None,
            held: None,
            copies: 0,
            checks: None,
            ways: Arc::default(),
            git: None,
            looks: Looks::default(),
            tags_asked: 0,
            tags_shown: 0,
            tags_used: Vec::new(),
            find: None,
            commands: None,
            searches: None,
            folders: None,
            tabs: None,
            files: None,
            keep_keys: None,
            shortcuts: Shortcuts::new(),
            own: Vec::new(),
            saved: Vec::new(),
            programs: Programs::default(),
            visit: None,
            calls: Vec::new(),
            search: None,
            settings: Settings::default(),
            pins: pins.map(<[_]>::to_vec),
            drives,
            cut: Vec::new(),
            update: Update::None,
            lookout: None,
            worker: None,
            working: None,
            shown: None,
            outbox: Outbox { sender, wake },
            answers,
            making: 0,
            making_most: at_once(),
            reading: 0,
            drawing: false,
            watched: Vec::new(),
        }
    }

    pub fn begin(&mut self, ui: &mut Ui, start: Start) {
        self.pin = start.pin;
        self.set = start.set;
        self.reread = start.reread;
        self.read = start.read;
        self.edit = start.edit;
        self.comparers = start.comparers;
        self.compare = start.compare;
        self.openers = start.openers;
        self.examine = start.examine;
        self.permit = start.permit;
        self.tags = start.tags;
        self.pictures = start.pictures;
        self.archives = start.archives;
        self.utilities = start.utilities;
        self.seals = start.seals;
        self.drives.begin(start.drives);
        self.parts = start.parts;
        self.remakes = start.remakes;
        self.dates = start.dates;
        self.can = start.can;
        self.held = start.held;
        self.checks = start.checks;
        self.git = start.git;
        self.find = start.find;
        self.commands = start.commands;
        self.searches = start.searches;
        self.folders = start.folders;
        self.tabs = start.tabs;
        self.files = start.files;
        self.keep_keys = start.keep_keys;
        self.shortcuts = start.shortcuts;
        self.window.set_shortcuts(ui, self.shortcuts.clone(), None);
        self.read_commands();
        self.read_searches();
        if let Some(shells) = start.shells {
            self.window.offer_terminal(ui, shells);
        }
        self.visit = start.visit;
        self.show_settings(ui, start.settings);
        if let Some(look) = start.updates {
            self.look_for_newer(look);
        }
    }

    pub fn show_settings(&mut self, ui: &mut Ui, settings: Settings) {
        self.settings = settings.clone();
        self.show_ways();
        self.window.set_settings(ui, settings, None);
        self.show_places(ui);
    }

    fn speak(&mut self, ui: &mut Ui) {
        self.window.set_settings(ui, self.settings.clone(), None);
        self.show_places(ui);
        let update = std::mem::take(&mut self.update);
        self.offer(ui, update);
    }

    fn show_ways(&self) {
        let checks = self.settings.check_copies;
        self.ways.checks.store(checks, Ordering::Release);
        self.ways.limit.set(self.settings.limit.bytes());
    }

    fn set(&mut self, ui: &mut Ui, setting: Setting) {
        let kept = match &self.set {
            Some(set) => set(&setting),
            None => Err(tr!("This window does not keep it").into()),
        };
        let trouble = kept.err();
        if trouble.is_none() {
            self.settings.apply(&setting);
            self.show_ways();
            match setting {
                Setting::Language(_) => self.speak(ui),
                Setting::Updates(on) => self.look_for_updates(ui, on),
                Setting::Group(..) => self.show_places(ui),
                Setting::ExplorerMenu(_) | Setting::OpensFolders(_) => {
                    if let Some(reread) = &self.reread {
                        reread(&mut self.settings);
                    }
                }
                _ => {}
            }
        }
        let trouble = trouble.map(|why| tr!("The setting stays as it was. {why}", why = why));
        self.window
            .set_settings(ui, self.settings.clone(), trouble.as_deref());
    }

    fn look_for_updates(&mut self, ui: &mut Ui, on: bool) {
        if on {
            let now = Instant::now();
            if let Some(next) = self.lookout.as_mut().and_then(|l| l.next.as_mut()) {
                *next = now;
            }
            self.look_when_due(ui, now);
        } else if matches!(self.update, Update::Newer(_)) {
            self.offer(ui, Update::None);
        }
    }

    fn looks(&self) -> bool {
        self.settings.updates == Some(true)
    }

    pub fn look_for_newer(&mut self, look: Look) {
        let next = Some(Instant::now());
        self.lookout = Some(Lookout { look, next });
    }

    fn look_when_due(&mut self, ui: &mut Ui, now: Instant) {
        if !self.looks() || self.has_taken_update() {
            return;
        }
        let Some(lookout) = &mut self.lookout else {
            return;
        };
        let Some(next) = lookout.next else {
            return;
        };
        if now < next {
            return ui.wake_at(next);
        }
        lookout.next = None;
        let look = lookout.look.clone();
        self.outbox.start(move |_| Answer::Looked(look()));
    }

    fn looked(&mut self, ui: &mut Ui, found: Result<Option<Newer>, String>) {
        let wait = if found.is_ok() { LOOK_AGAIN } else { LOOK_SOON };
        if let Some(lookout) = &mut self.lookout {
            lookout.next = Some(Instant::now() + wait);
        }
        match found {
            _ if !self.looks() => {}
            Ok(_) if self.has_taken_update() => {}
            Ok(found) => self.offer(ui, found.map_or(Update::None, Update::Newer)),
            Err(why) => note(format_args!("Oryn cannot look for a newer version: {why}")),
        }
    }

    fn has_taken_update(&self) -> bool {
        matches!(self.update, Update::Getting | Update::Ready(_))
    }

    fn is_busy(&self) -> bool {
        matches!(self.update, Update::Getting) || self.worker.as_ref().is_some_and(Worker::is_busy)
    }

    fn unfinished(&self) -> Option<Unfinished> {
        if self.is_busy() {
            return Some(Unfinished::Work);
        }
        let program = self.window.runs_in_terminal();
        program.then_some(Unfinished::Program)
    }

    fn offer(&mut self, ui: &mut Ui, update: Update) {
        let word = match &update {
            Update::Newer(newer) => Some(tr!("Update to {version}", version = newer.version)),
            Update::Ready(_) => Some(tr!("Restart to update").into()),
            Update::None | Update::Getting => None,
        };
        self.update = update;
        self.window.offer_update(ui, word);
    }

    fn go_on_with_update(&mut self, ui: &mut Ui) {
        match std::mem::take(&mut self.update) {
            Update::Newer(newer) => {
                let words = tr!(
                    "Getting Oryn {version}. You can go on working",
                    version = newer.version,
                );
                self.offer(ui, Update::Getting);
                self.window.say(ui, words);
                self.outbox.start(move |_| {
                    let done = (newer.install)();
                    Answer::Installed(newer, done)
                });
            }
            Update::Ready(app) if self.is_busy() => {
                self.update = Update::Ready(app);
                let words = tr!("Oryn is still working. Restart it when that is done");
                self.window.say(ui, words);
            }
            Update::Ready(app) if self.window.runs_in_terminal() => {
                self.update = Update::Ready(app);
                let words = tr!("A program runs in the terminal. Restart Oryn when it has ended");
                self.window.say(ui, words);
            }
            Update::Ready(app) => self.leaves = Some(Leave::Restart(app)),
            update => self.update = update,
        }
    }

    fn work(&mut self, ui: &mut Ui, work: Work) {
        if let Some(why) = work.trouble() {
            return self.window.say(ui, translated(why));
        }
        if let Some(task) = self.task(ui, work) {
            self.start(task);
        }
    }

    /// Does the work, or returns it for the worker. Nothing comes past
    /// [`Work::trouble`] that is on a server, and it does nothing here either.
    fn task(&mut self, ui: &mut Ui, work: Work) -> Option<Task> {
        match work {
            Work::Open(files) => self.open(&files),
            Work::Compare(files) => self.compare(ui, &files),
            Work::OpenWith { files, program } => self.open_with(ui, files, program),
            Work::OpenInEditor(files) => self.open_in_editor(ui, files),
            Work::FindComparers => self.find_comparers(),
            Work::CopyContents(files) => self.read_contents(ui, files),
            Work::PasteAsFile(folder) => match pasted(ui) {
                Some(pasted) => return Some(Task::PasteAsFile { folder, pasted }),
                None => self.window.say(ui, tr!("No text or picture was copied")),
            },
            Work::Copy { files, moves } => {
                let files = files.paths()?;
                ui.copy_files(&files);
                self.copies += 1;
                self.cut = if moves { files } else { Vec::new() };
            }
            Work::FindFolder {
                ticket,
                path,
                opens,
            } => {
                let archives = self.archives.clone().filter(|_| opens);
                let find = move |_: &Outbox| {
                    let at = |path: &str| match opens {
                        true => shown_at(path, archives.as_deref()),
                        false => folder_at(path),
                    };
                    Answer::Found(ticket, find(&path, at))
                };
                self.outbox.start(find);
            }
            Work::FindTarget { ticket, link } => {
                let find = move |_: &Outbox| Answer::Found(ticket, target_of(&link));
                self.outbox.start(find);
            }
            Work::ChooseFolder {
                ticket,
                title,
                button,
                start,
            } => {
                let mut dialog = FileDialog::folder().title(title).button(button);
                if let Some(start) = start.local() {
                    dialog = dialog.start_in(start);
                }
                self.choose(ui, ticket, dialog);
            }
            Work::ChooseFile {
                ticket,
                title,
                start,
            } => {
                let dialog = FileDialog::open().title(title);
                self.choose(ui, ticket, dialog.start_in(start));
            }
            Work::FindOften { query, most } => self.find_often(query, most),
            Work::ForgetFolders => self.forget_folders(ui),
            Work::ForgetRecent => self.forget_recent(ui),
            Work::KeepPins(pinned) => self.keep_pins(ui, pinned),
            Work::SetKeys(changes) => self.set_keys(ui, &changes),
            Work::PutCommand { before, command } => {
                self.put_command(ui, before.as_deref(), &command);
            }
            Work::DropCommand(name) => self.drop_command(ui, &name),
            Work::PutSearch { before, search } => {
                self.put_search(ui, before.as_deref(), &search);
            }
            Work::DropSearch(name) => self.drop_search(ui, &name),
            Work::PutTag { before, tag } => self.put_tag(ui, before.as_deref(), &tag),
            Work::DropTag(name) => {
                self.change_tags(ui, |tags| tags.remove(&name));
            }
            Work::Run { name, at } => self.run_own(ui, name, at),
            Work::StopRun(number) => self.stop_run(number),
            Work::Search { ticket, search } => self.search(ui, ticket, &search),
            Work::Send {
                files,
                moves,
                to,
                checks,
            } => {
                let files = files.paths()?;
                return Some(Task::Put {
                    files,
                    to,
                    moves,
                    checks,
                });
            }
            Work::Stop => {
                let shown = self.worker.as_ref().zip(self.shown);
                shown.into_iter().for_each(|(worker, job)| worker.stop(job));
            }
            Work::PauseWork(job, on) => self.worker.iter().for_each(|w| w.pause(job, on)),
            Work::StopWork(job) => self.worker.iter().for_each(|w| w.stop(job)),
            Work::Pause(on) => {
                let shown = self.worker.as_ref().zip(self.shown);
                shown
                    .into_iter()
                    .for_each(|(worker, job)| worker.pause(job, on));
            }
            Work::Again(Again {
                files,
                to,
                moves,
                checks,
            }) => {
                return Some(Task::Put {
                    files,
                    to,
                    moves,
                    checks,
                });
            }
            Work::Settle(choices) => {
                self.worker.iter().for_each(|w| w.settle(choices.clone()));
            }
            Work::Paste { folder, moves } => {
                let folder = folder.local()?;
                let files = ui.copied_files();
                let pasted = if files.is_empty() { pasted(ui) } else { None };
                match pasted {
                    Some(pasted) => return Some(Task::PasteAsFile { folder, pasted }),
                    None if files.is_empty() => {
                        self.window.say(ui, tr!("There is nothing to paste"));
                    }
                    None => {
                        let cut = std::mem::take(&mut self.cut) == files;
                        return Some(Task::Put {
                            files,
                            to: folder,
                            moves: moves || cut,
                            checks: None,
                        });
                    }
                }
            }
            Work::Put { files, to, moves } => {
                let to = to.location().local()?;
                return Some(Task::Put {
                    files,
                    to,
                    moves,
                    checks: None,
                });
            }
            Work::NewFolder { folder, name } => {
                let folder = folder.local()?;
                return Some(Task::NewFolder { folder, name });
            }
            Work::SetDate { files, at } => return Some(Task::Date(files.paths()?, at)),
            Work::Link(files) => return files.paths().map(Task::Link),
            Work::NewFile { folder, name } => {
                let folder = folder.local()?;
                return Some(Task::NewFile { folder, name });
            }
            Work::Gather { files, name } => {
                let files = files.paths()?;
                return Some(Task::Gather { files, name });
            }
            Work::Rename { folder, names } => {
                let folder = folder.local()?;
                return Some(Task::Rename { folder, names });
            }
            Work::Extract(files) => return files.paths().map(Task::Extract),
            Work::Compress {
                files,
                name,
                packing,
                password,
            } => {
                let files = files.paths()?;
                return Some(Task::Compress {
                    files,
                    name,
                    packing,
                    password,
                });
            }
            Work::Encrypt { files, with } => {
                let files = files.paths()?;
                return Some(Task::Encrypt { files, with });
            }
            Work::Decrypt { files, with } => {
                let files = files.paths()?;
                return Some(Task::Decrypt { files, with });
            }
            Work::Split { file, size } => return Some(Task::Split { file, size }),
            Work::Join(first) => return Some(Task::Join(first)),
            Work::Remake { files, how } => return Some(Task::Remake(files.paths()?, how)),
            Work::Trash(files) => return files.paths().map(Task::Trash),
            Work::TrashSpares(spares) => return Some(Task::TrashSpares(spares)),
            Work::Restore(items) => return Some(Task::Restore(items)),
            Work::Purge(items) => return Some(Task::Purge(items)),
            Work::Sync(all) => return Some(Task::Sync(all)),
            Work::Rewrite(all) => return Some(Task::Rewrite(all)),
            Work::KeepSums { folder, name, sums } => {
                let folder = folder.local()?;
                return Some(Task::KeepSums { folder, name, sums });
            }
            Work::Delete(files) => return files.paths().map(Task::Delete),
            Work::Permit { files, change } => return Some(Task::Permit(files.paths()?, change)),
            Work::Undo(number) => return Some(Task::Undo(number)),
            Work::Redo => return Some(Task::Redo(None)),
            Work::Pin { folder, on } => self.pin(ui, &folder.location().local()?, on),
            Work::Tag { files, tag, on } => self.tag(ui, &files.paths()?, &tag, on),
            Work::Set(setting) => self.set(ui, setting),
            Work::Update => self.go_on_with_update(ui),
            Work::Quit => self.leaves = Some(Leave::Quit),
            Work::Leave => self.leave(ui),
        }
        None
    }

    fn choose(&self, ui: &mut Ui, ticket: u32, dialog: FileDialog) {
        let outbox = self.outbox.clone();
        ui.choose_files(dialog, move |_, chosen| {
            let chosen = chosen.into_iter().next().map(FoundPath::from);
            outbox.send(Answer::Found(ticket, chosen.ok_or_else(String::new)));
        });
    }

    fn search(&mut self, ui: &mut Ui, ticket: u32, search: &Search) {
        let hunt = match &self.find {
            Some(find) => find(search),
            None => Err(tr!("This window does not search").into()),
        };
        let hunt = match hunt {
            Ok(hunt) => hunt,
            Err(why) => return self.window.search_begins(ui, ticket, Err(why)),
        };
        self.window.search_begins(ui, ticket, Ok(now()));
        if self.window.searching() == Some(ticket) {
            let (running, work) = Running::new(ticket, hunt, self.outbox.wake);
            self.search = Some(running);
            self.outbox.start(move |_| Answer::Searched(ticket, work()));
        }
    }

    fn end_unwanted_search(&mut self) {
        let wanted = self.window.searching();
        self.search.take_if(|search| Some(search.ticket) != wanted);
    }

    fn bring_hits(&mut self, ui: &mut Ui) {
        if let Some(search) = &mut self.search {
            let hits = search.take_when_due(ui, Instant::now());
            if !hits.is_empty() {
                self.window.hits(ui, search.ticket, hits);
            }
        }
    }

    fn pin(&mut self, ui: &mut Ui, folder: &Path, on: bool) {
        let usual = || usual_folders().into_iter().map(|(_, path)| path).collect();
        let shown = self.pins.clone().unwrap_or_else(usual);
        let pinned = match &self.pin {
            Some(pin) => pin(folder, on, &shown),
            None => Err(tr!("This window does not keep them").into()),
        };
        let words = match pinned {
            Ok(pins) => {
                self.pins = Some(pins);
                self.show_places(ui);
                let name = folder.file_name().unwrap_or(folder.as_os_str());
                let name = name.to_string_lossy();
                if on {
                    tr!("Added {name} to Favourites", name = name)
                } else {
                    tr!("Removed {name} from Favourites", name = name)
                }
            }
            Err(why) => tr!("The Favourites stay as they were. {why}", why = why),
        };
        self.window.say(ui, words);
    }

    fn tag(&mut self, ui: &mut Ui, files: &[PathBuf], tag: &str, on: bool) {
        let tagged = match &self.tags {
            Some(tags) => tags.set(files, tag, on),
            None => Err(tr!("This window does not keep them").into()),
        };
        match tagged {
            Ok(tags) => {
                self.tags_asked += 1;
                self.show_tags(ui, self.tags_asked, tags);
            }
            Err(why) => {
                (self.window).say(ui, tr!("The tags stay as they were. {why}", why = why));
                self.read_tags();
            }
        }
    }

    fn put_tag(&mut self, ui: &mut Ui, before: Option<&str>, tag: &Tag) {
        let kept = self.change_tags(ui, |tags| tags.put(before, tag));
        if let Some(before) = before.filter(|_| kept) {
            self.window.tag_renamed(ui, before, &tag.name);
        }
    }

    fn change_tags(
        &mut self,
        ui: &mut Ui,
        change: impl FnOnce(&dyn KeepTags) -> Result<Tags, String>,
    ) -> bool {
        let changed = match &self.tags {
            Some(tags) => change(&**tags),
            None => Err(tr!("This window does not keep them").into()),
        };
        let trouble = match changed {
            Ok(tags) => {
                self.tags_asked += 1;
                self.show_tags(ui, self.tags_asked, tags);
                None
            }
            Err(why) => {
                self.read_tags();
                Some(why)
            }
        };
        self.window.tag_kept(ui, trouble.as_deref());
        trouble.is_none()
    }

    fn read_tags(&mut self) {
        if let Some(tags) = self.tags.clone() {
            self.tags_asked += 1;
            let number = self.tags_asked;
            self.outbox
                .start(move |_| Answer::Tags(number, tags.read()));
        }
    }

    fn show_tags(&mut self, ui: &mut Ui, number: u32, tags: Tags) {
        if number > self.tags_shown {
            self.tags_shown = number;
            self.tags_used = tags.used();
            self.show_places(ui);
            self.window.set_tags(ui, tags);
        }
    }

    pub(super) fn show_places(&mut self, ui: &mut Ui) {
        let mut places = places(
            self.pins.as_deref(),
            &self.drives.known,
            &self.saved,
            &self.tags_used,
            &self.settings.hidden_groups,
        );
        if self.files.is_some() {
            places[0].places.push(recent());
        }
        self.window.set_places(ui, places);
    }

    fn start(&mut self, task: Task) {
        let locks = self.locks();
        let (outbox, notes) = (&self.outbox, &self.notes);
        let worker = self.worker.get_or_insert_with(|| {
            let tools = Tools {
                permit: self.permit.clone(),
                tags: self.tags.clone(),
                archives: locks.map(|locks| locks as Arc<dyn Archives>),
                utilities: self.utilities.clone(),
                seals: self.seals.clone(),
                parts: self.parts.clone(),
                remakes: self.remakes.clone(),
                dates: self.dates.clone(),
                can: self.can.clone(),
                checks: self.checks.clone(),
            };
            let outbox = outbox.clone();
            Worker::start(notes.clone(), tools, self.ways.clone(), move |news| {
                outbox.send(Answer::Work(news));
            })
        });
        worker.ask(task);
    }

    fn open(&mut self, files: &Selected) {
        let Some(paths) = files.paths() else { return };
        let (outbox, words) = (self.outbox.clone(), files.words());
        let (locks, shelf) = (self.locks(), self.shelf());
        let kept = self.files.clone();
        thread::spawn(move || {
            let packed = locks.and_then(|locks| locks.copy(&paths, shelf));
            let kept = kept.filter(|_| packed.is_none());
            let whole = kept.is_some().then(|| paths.clone());
            let paths = packed.unwrap_or(Ok(paths));
            let opened =
                paths.and_then(|paths| organza_files::open(&paths).map_err(|error| why(&error)));
            if let Some((kept, files)) = kept.zip(whole).filter(|_| opened.is_ok()) {
                kept.used(&files, false);
            }
            if let Err(why) = opened {
                outbox.send(Answer::Closed(tr!(
                    "Cannot open {what}: {why}",
                    what = words,
                    why = why
                )));
            }
        });
    }

    fn locks(&mut self) -> Option<Arc<Locks>> {
        let archives = self.archives.as_ref()?;
        let locks = self.locks.get_or_insert_with(|| {
            let outbox = self.outbox.clone();
            let ask = move |locked, solved| outbox.send(Answer::Locked(locked, solved));
            let notes = self.notes.as_deref();
            Arc::new(Locks::new(archives.clone(), notes, self.outbox.wake, ask))
        });
        Some(locks.clone())
    }

    fn lock_what_was_left(&self) {
        if let Some(locks) = &self.locks {
            let window = &self.window;
            locks.sweep(|archive| {
                let mut folders = window.folders();
                folders.any(|folder| Path::new(folder).starts_with(archive))
            });
        }
    }

    fn shelf(&self) -> Shelf {
        Shelf::new(self.notes.as_deref())
    }

    fn find_comparers(&self) {
        let find = self.comparers.clone();
        self.outbox
            .start(move |_| Answer::Comparers(find.map_or_else(Vec::new, |find| find())));
    }

    fn compare(&mut self, ui: &mut Ui, files: &[Place; 2]) {
        let [Some(left), Some(right)] = files.each_ref().map(|file| file.location().local()) else {
            return;
        };
        let Some(compare) = self.compare.clone() else {
            return self
                .window
                .say(ui, tr!("This window does not compare files"));
        };
        self.window.say(ui, tr!("Comparing two files"));
        let with = self.settings.compare.clone();
        self.outbox
            .start(move |_| Answer::Compared(compare(&[left, right], &with)));
    }

    fn read_contents(&mut self, ui: &mut Ui, files: Vec<PathBuf>) {
        let Some(read) = self.held.clone() else {
            return self.window.say(ui, tr!("This window reads no files"));
        };
        self.copies += 1;
        let copy = self.copies;
        self.outbox.start(move |_| Answer::Held(copy, read(&files)));
    }

    fn copy_contents(&mut self, ui: &mut Ui, read: Result<Held, String>) {
        let words = match read {
            Ok(Held::Text { text, lines }) => {
                ui.copy_text(&text);
                tr!(
                    "Copied {count} line of text",
                    "Copied {count} lines of text",
                    count = lines
                )
            }
            Ok(Held::Picture { png, width, height }) => {
                ui.copy_picture(&png);
                tr!(
                    "Copied a picture of {width} × {height}",
                    width = width,
                    height = height
                )
            }
            Err(why) => why,
        };
        self.window.say(ui, words);
    }

    fn list(&mut self, ui: &mut Ui, request: ListRequest) {
        if !request.again {
            self.read_tags();
        }
        let location = request.place.location();
        let name = match &location {
            Location::Here(path) => path.clone(),
            Location::There { server, path } => {
                let call = Call {
                    server: server.clone(),
                    path: path.clone(),
                    reply: request.reply,
                };
                return self.call(ui, request.ticket, call);
            }
        };
        let known = self.watched.iter().find(|w| w.path == name);
        let known = known.filter(|_| request.again);
        let watched = known.is_some_and(|w| w.watch.is_some());
        let rest = known.map_or(Duration::ZERO, |w| {
            (w.took * REST).saturating_sub(w.read.elapsed())
        });
        let (tags, archives, locks) = (self.tags.clone(), self.archives.clone(), self.locks());
        let asks = !request.again && !request.beside;
        self.outbox.start(move |outbox| {
            thread::sleep(rest);
            // Only a path of this computer can lead into an archive.
            let path = location.local();
            let split = path.as_deref().zip(archives.as_ref());
            let archive = split.and_then(|(path, archives)| archives.split(path));
            let there = archive.as_ref().and_then(|(archive, _)| archive.parent());
            let to_watch = there.or(path.as_deref()).filter(|_| !watched);
            let watch = to_watch.and_then(|path| Watching::new(path, outbox.wake));
            let start = Instant::now();
            let locks = locks.zip(archive.as_ref());
            let hold = locks.as_ref().map(|(locks, (file, _))| locks.hold(file));
            let packed = split.filter(|_| archive.is_some());
            let packed = packed.and_then(|(path, archives)| match locks {
                Some((locks, _)) if asks => packed::list(&*locks, path),
                _ => packed::list(&**archives, path),
            });
            let folder = match (packed, &path) {
                (Some(folder), _) => folder,
                (None, Some(path)) => list(path),
                (None, None) => {
                    let tags = tags.map(|tags| tags.read()).unwrap_or_default();
                    Ok(tagged(&tags, location.tag().unwrap_or_default(), now()))
                }
            };
            let is_folder = path.is_some() && archive.is_none();
            Answer::Listed {
                ticket: request.ticket,
                visit: asks && is_folder && folder.is_ok(),
                folder,
                path: name,
                watch,
                took: start.elapsed(),
                hold,
            }
        });
    }

    /// Reads a folder on a server.
    fn call(&mut self, ui: &mut Ui, ticket: u32, call: Call) {
        let Some(visit) = self.visit.clone() else {
            let why = Err(tr!("This window does not connect to servers").into());
            return self.window.listed(ui, ticket, why);
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.calls.push((ticket, stop.clone()));
        self.outbox.start(move |_| {
            let visited = visit(&call, &stop);
            Answer::Visited(ticket, visited.map(|folder| shown(&call.server, &folder)))
        });
    }

    /// Stops reading the folders on servers that no tab waits for any more.
    fn end_unwanted_calls(&mut self) {
        let window = &self.window;
        self.calls.retain(|(ticket, stop)| {
            let wanted = window.awaits(*ticket);
            stop.fetch_or(!wanted, Ordering::Relaxed);
            wanted
        });
    }

    /// Brings the window what came of [`Browser::call`].
    fn visited(&mut self, ui: &mut Ui, ticket: u32, how: Result<Folder, Hurdle>) {
        self.calls.retain(|(call, _)| *call != ticket);
        match how {
            Err(Hurdle::Ask(question)) => self.window.ask_about_server(ui, ticket, question),
            Err(Hurdle::Failed(why)) => self.window.listed(ui, ticket, Err(why)),
            Ok(folder) => self.window.listed(ui, ticket, Ok(folder)),
        }
    }

    fn picture(&mut self, request: PictureRequest) {
        self.making += 1;
        let (outbox, kept) = (self.outbox.clone(), self.pictures.clone());
        thread::spawn(move || {
            let size = (request.width, request.height);
            let show = |image| outbox.send(Answer::Pictured(request.ticket, image));
            match request.folder.local() {
                Some(folder) => bring(kept, &folder.join(&request.file), size, show),
                None => show(None),
            }
            outbox.send(Answer::Kept);
        });
    }

    fn read(&mut self, request: ReadRequest) {
        self.reading += 1;
        let (read, locks, shelf) = (self.read.clone(), self.locks(), self.shelf());
        self.outbox.start(move |_| {
            let Some(folder) = request.folder.local() else {
                let why = tr!("Files on a server cannot be read yet");
                return Answer::Read(request.ticket, Err(why.into()));
            };
            let path = folder.join(&request.file);
            let look = |path: &Path| match &read {
                Some(read) => contents(read, path, request.way, request.room),
                None => Err(tr!("This window does not read files").into()),
            };
            let packed = locks.and_then(|locks| {
                let file = packed::inside(&*locks, std::slice::from_ref(&path))?;
                let _hold = locks.hold(&file.archive);
                let shelf = locks.shelf(&file.archive, shelf);
                Some(shelf.and_then(|shelf| shelf.take_to_look_at(&*locks, &file)))
            });
            let found = match packed {
                Some(taken) => taken.and_then(|taken| Ok(held(look(&taken.files[0])?, taken))),
                None => look(&path),
            };
            Answer::Read(request.ticket, found)
        });
    }

    fn edit(&self, request: EditRequest) {
        let edit = self.edit.clone();
        self.outbox.start(move |_| {
            let done = match (request.task, edit) {
                (EditTask::Save { draft, text, over }, _) => {
                    draft.save(&text, over).map(Edited::Saved)
                }
                (EditTask::Open { folder, file }, Some(edit)) => match folder.local() {
                    Some(folder) => {
                        let opened = edit(&folder.join(file));
                        opened.map(|(draft, text)| Edited::Opened(draft, text))
                    }
                    None => Err(tr!("Files on a server cannot be read yet").into()),
                },
                (EditTask::Open { .. }, None) => {
                    Err(tr!("This window does not change files").into())
                }
            };
            Answer::Edited(request.ticket, done)
        });
    }

    fn asks_to_quit(&mut self, ui: &mut Ui) -> bool {
        let what = self.unfinished();
        what.is_some_and(|what| self.window.ask_to_quit(ui, what))
    }

    fn leave(&mut self, ui: &mut Ui) {
        if !self.asks_to_quit(ui) {
            self.leaves = Some(Leave::Quit);
            ui.request_frame();
        }
    }

    fn draw(&mut self, request: PageRequest) {
        self.drawing = true;
        self.outbox.start(move |_| {
            let image = request.pages.draw(request.page, request.width).ok();
            Answer::Page(request, image)
        });
    }

    fn examine(&self, request: ExamineRequest) {
        let (outbox, examine) = (self.outbox.clone(), self.examine.clone());
        thread::spawn(move || {
            let ExamineRequest {
                ticket,
                files,
                stop,
            } = request;
            let mut tell = |found| outbox.send(Answer::Examined(ticket, found));
            match (examine, files.paths()) {
                (Some(examine), Some(files)) => examine(&files, &stop, &mut tell),
                (_, None) => tell(Err(translated(ON_SERVER).into())),
                (None, _) => tell(Err(tr!("This window knows no more about files").into())),
            }
        });
    }

    fn run(&self, request: JobRequest) {
        let (outbox, utilities) = (self.outbox.clone(), self.utilities.clone());
        thread::spawn(move || {
            let JobRequest { ticket, job, stop } = request;
            let mut tell = |finding| outbox.send(Answer::Finding(ticket, finding));
            let Some(utilities) = utilities else {
                return tell(Finding::Failed(tr!("This window cannot do it").into()));
            };
            let work = || utilities.run(&job, &stop, &mut tell);
            if catch_unwind(AssertUnwindSafe(work)).is_err() {
                let words = tr!("Something in Oryn went wrong");
                tell(Finding::Failed(words.into()));
            }
        });
    }

    fn take(&mut self, ui: &mut Ui, answer: Answer) {
        match answer {
            Answer::Listed {
                ticket,
                visit,
                folder,
                path,
                watch,
                took,
                hold: _hold,
            } => {
                if visit {
                    self.went_to(Path::new(&path));
                }
                let has_git = matches!(&folder, Ok(folder) if folder.archive.is_none())
                    && Location::from(&path[..]).tag().is_none();
                self.window.listed(ui, ticket, folder);
                if let Some(git) = self.git.as_ref().filter(|_| has_git) {
                    self.looks.want(&path, git, &self.outbox);
                }
                let read = Instant::now();
                let tabs = self.window.folders().filter(|f| *f == path).count();
                match self.watched.iter_mut().find(|w| w.path == path) {
                    Some(w) => {
                        (w.read, w.took) = (read, took);
                        if watch.is_some() && (tabs == 1 || w.watch.is_none()) {
                            w.watch = watch;
                        }
                    }
                    None => self.watched.push(Watched {
                        path,
                        watch,
                        read,
                        took,
                    }),
                }
            }
            Answer::Visited(ticket, how) => self.visited(ui, ticket, how),
            Answer::Pictured(ticket, image) => self.window.pictured(ui, ticket, image),
            Answer::Kept => self.making -= 1,
            Answer::Read(ticket, contents) => {
                self.reading -= 1;
                self.window.read(ui, ticket, contents);
            }
            Answer::Page(request, image) => {
                self.drawing = false;
                self.window.page_drawn(ui, &request, image);
            }
            Answer::Edited(ticket, done) => self.window.edited(ui, ticket, done),
            Answer::Found(ticket, found) => self.window.found(ui, ticket, found),
            Answer::Examined(ticket, found) => self.window.examined(ui, ticket, found),
            Answer::Finding(ticket, finding) => self.window.finding(ui, ticket, finding),
            Answer::Closed(words) | Answer::Compared(words) => self.window.say(ui, words),
            Answer::Held(copy, read) if copy == self.copies => self.copy_contents(ui, read),
            Answer::Held(..) => {}
            Answer::Opened(done) => self.opened(ui, done),
            Answer::Comparers(found) => {
                self.settings.comparers = Some(found.clone());
                self.window.set_comparers(ui, found);
            }
            Answer::Searched(ticket, how) => {
                if let Some(search) = self.search.take_if(|search| search.ticket == ticket) {
                    self.window.hits(ui, ticket, search.take());
                    self.window.searched(ui, ticket, how);
                }
            }
            Answer::LookedAgain(ticket, found) => self.window.looked_again(ui, ticket, found),
            Answer::Looked(found) => self.looked(ui, found),
            Answer::Installed(newer, Ok(app)) => {
                self.offer(ui, Update::Ready(app));
                let words = tr!(
                    "Oryn {version} is in place. Restart to use it",
                    version = newer.version,
                );
                self.window.say(ui, words);
            }
            Answer::Installed(newer, Err(why)) => {
                let again = if self.looks() {
                    Update::Newer(newer)
                } else {
                    Update::None
                };
                self.offer(ui, again);
                self.window
                    .say(ui, tr!("Oryn is not updated. {why}", why = why));
            }
            Answer::Drives(drives) => {
                if self.drives.listed(&self.outbox, drives) {
                    self.show_places(ui);
                }
            }
            Answer::Room(drive, room) => {
                if self.drives.measured(&drive, room) {
                    self.show_places(ui);
                }
            }
            Answer::Commands(commands) => {
                self.show_commands(ui, commands);
            }
            Answer::Searches(searches) => self.show_searches(ui, searches),
            Answer::Ran(number, words) => self.ran(ui, number, words),
            Answer::Often(folders) => self.window.found_often(ui, folders),
            Answer::Tags(number, tags) => self.show_tags(ui, number, tags),
            Answer::Git(seen) => {
                let git = self.git.as_ref();
                let seen = git.and_then(|git| self.looks.take(seen, git, &self.outbox));
                if let Some((folder, state)) = seen {
                    self.window.set_git(ui, &folder, state);
                }
            }
            Answer::Work(News::Working { job, words, paused }) => {
                self.working = Some(job);
                match paused {
                    true => self.window.paused(ui, words),
                    false => self.window.working(ui, words),
                }
            }
            Answer::Locked(locked, solved) => self.window.ask_password(ui, locked, solved),
            Answer::Work(News::Works(works)) => self.window.set_works(ui, works),
            Answer::Work(News::Ask(clashes)) => self.window.ask(ui, clashes),
            Answer::Work(News::Done(outcome)) => {
                self.working = None;
                self.drives.look_at_once();
                if let Some(made) = outcome.made.as_ref().and_then(Selected::paths) {
                    self.used(made, true);
                }
                self.window.worked(ui, outcome);
                self.read_tags();
                for folder in self.watched.iter().filter(|w| w.watch.is_none()) {
                    self.window.changed(&folder.path);
                }
            }
        }
    }
}

impl App for Browser {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        self.shown = self.working;
        while let Ok(answer) = self.answers.try_recv() {
            self.take(ui, answer);
        }
        self.bring_hits(ui);
        self.look_when_due(ui, info.time);
        for folder in &self.watched {
            if folder.watch.as_ref().is_some_and(Watching::take) {
                self.window.changed(&folder.path);
                self.drives.expire();
            }
        }
        if self.settings.shows(SideGroup::Disks)
            && let Some(next) = self.drives.look(&self.outbox, info.time)
        {
            ui.wake_at(next);
        }
        if let Some(git) = &self.git {
            self.looks.look_at_changed(git, &self.outbox);
        }
        self.window.frame(ui, info);
        self.end_unwanted_search();
        self.lock_what_was_left();
        self.end_unwanted_calls();
        let window = &self.window;
        self.watched
            .retain(|w| window.folders().any(|path| path == w.path));
        self.looks
            .keep(|path| window.folders().any(|open| open == path));
        while let Some(work) = self.window.next_work() {
            self.work(ui, work);
        }
        while let Some(asked) = self.window.next_look() {
            let ticket = asked.ticket;
            self.outbox
                .start(move |_| Answer::LookedAgain(ticket, look_again(asked)));
        }
        while let Some(request) = self.window.next_list() {
            self.list(ui, request);
        }
        while let Some(folder) = self.window.next_entered() {
            self.went_to(Path::new(&folder));
        }
        while let Some(request) = self.window.next_examine() {
            self.examine(request);
        }
        while let Some(request) = self.window.next_job() {
            self.run(request);
        }
        while self.making < self.making_most
            && let Some(request) = self.window.next_picture()
        {
            self.picture(request);
        }
        while self.reading < READS
            && let Some(request) = self.window.next_read()
        {
            self.read(request);
        }
        if let Some(request) = self.window.next_edit() {
            self.edit(request);
        }
        if !self.drawing
            && let Some(request) = self.window.next_page(ui)
        {
            self.draw(request);
        }
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        if is_quit(key) {
            if !self.may_close(ui) {
                return true;
            }
            if !MAC {
                self.leaves = Some(Leave::Quit);
                ui.request_frame();
                return true;
            }
        }
        self.window.key(ui, key)
    }

    fn may_close(&mut self, ui: &mut Ui) -> bool {
        self.window.may_leave(ui) && !self.asks_to_quit(ui)
    }

    fn closing(&mut self, _: &mut Ui) {
        self.search = None;
        self.window.ask_no_password();
        if let Some(worker) = self.worker.take() {
            worker.close();
        }
        if let Some(locks) = self.locks.take() {
            locks.close();
        }
    }
}

fn is_quit(key: &Key) -> bool {
    key.name == "q" && key.command && !key.shift && !key.option && !key.control
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

pub fn list(path: &Path) -> Result<Folder, String> {
    let entries = organza_files::list(path, |_| true).map_err(|e| {
        tr!(
            "Cannot open {what}: {why}",
            what = path.display(),
            why = why(&e)
        )
    })?;
    Ok(Folder {
        trail: trail(path),
        entries,
        parents: Vec::new(),
        now: now(),
        archive: None,
        left_out: 0,
    })
}

/// A folder on a server as the window shows it.
fn shown(server: &Server, folder: &FarFolder) -> Folder {
    let mut entries = ListingBuilder::default();
    for file in &folder.files {
        entries.push(Entry {
            name: &file.name,
            folder: file.folder,
            link: file.link,
            // There it is only the name that hides a file.
            hidden: file.name.starts_with('.'),
            size: file.size,
            modified: file.modified,
        });
    }
    Folder {
        trail: Location::trail(server, &folder.path),
        entries: entries.build(),
        parents: Vec::new(),
        now: now(),
        archive: None,
        left_out: folder.left_out,
    }
}

pub fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs() as i64)
}

fn find(path: &str, at: impl Fn(&str) -> Result<FoundPath, String>) -> Result<FoundPath, String> {
    let bare = path.trim();
    let inside = |quote| bare.strip_prefix(quote)?.strip_suffix(quote);
    let bare = inside('"').or_else(|| inside('\'')).unwrap_or(bare);
    if bare != path
        && !WINDOWS
        && let Ok(found) = at(path)
    {
        return Ok(found);
    }
    at(bare)
}

fn folder_at(path: &str) -> Result<FoundPath, String> {
    let path = whole(path)?;
    let cannot = |error| cannot_open(&error, tr!("There is no such folder."));
    if !path.metadata().map_err(cannot)?.is_dir() {
        return Err(tr!("This is a file, not a folder.").into());
    }
    Ok(tidy(&path).map_err(cannot)?.into())
}

fn shown_at(path: &str, archives: Option<&dyn Archives>) -> Result<FoundPath, String> {
    let path = whole(path)?;
    if let Some(found) = archives.and_then(|archives| packed::find(archives, &path)) {
        return found;
    }
    let cannot = |error| cannot_open(&error, tr!("There is no such folder or file."));
    let facts = path.metadata().or_else(|_| path.symlink_metadata());
    let folder = facts.map_err(cannot)?.is_dir();
    let name = path.file_name();
    let file = name.filter(|name| !folder || is_app(&name.to_string_lossy()));
    let Some((name, parent)) = file.zip(path.parent()) else {
        let folder = tidy(&path).map_err(cannot)?;
        folder.read_dir().map_err(cannot)?;
        return Ok(folder.into());
    };
    let name = own_name(parent, name).map_err(cannot)?;
    Ok(FoundPath {
        folder: tidy(parent).map_err(cannot)?,
        file: Some(name.to_string_lossy().into()),
    })
}

fn target_of(link: &Path) -> Result<FoundPath, String> {
    let cannot = |error| cannot_open(&error, tr!("What the link leads to is not there."));
    let target = link.read_link().map_err(cannot)?;
    let target = link.parent().unwrap_or(link).join(target);
    target.symlink_metadata().map_err(cannot)?;
    let target = match target.file_name() {
        Some(_) => target,
        None => target.canonicalize().map_err(cannot)?,
    };
    let Some((name, parent)) = target.file_name().zip(target.parent()) else {
        return Ok(tidy(&target).map_err(cannot)?.into());
    };
    Ok(FoundPath {
        folder: tidy(parent).map_err(cannot)?,
        file: Some(name.to_string_lossy().into()),
    })
}

fn whole(path: &str) -> Result<PathBuf, String> {
    let in_home = path.strip_prefix('~');
    let in_home = in_home.filter(|rest| rest.is_empty() || rest.starts_with(is_separator));
    let path: PathBuf = match in_home {
        Some(rest) => home().join(rest.trim_start_matches(is_separator)),
        None => path.into(),
    };
    if path.is_absolute() {
        return Ok(path);
    }
    Err(if WINDOWS {
        tr!(r"Write the whole path, such as C:\Work.").into()
    } else {
        tr!("Write the whole path, starting with / or ~.").into()
    })
}

fn cannot_open(error: &io::Error, none: &str) -> String {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => none.into(),
        _ => tr!("Cannot open this folder: {why}", why = why(error)),
    }
}

fn tidy(folder: &Path) -> io::Result<PathBuf> {
    let folder: PathBuf = folder.components().collect();
    let real = organza_files::real_path(&folder);
    if folder.components().any(|part| part == Component::ParentDir) {
        return real;
    }
    let Ok(real) = real else { return Ok(folder) };
    let folded = |path: &Path| crate::system::folded(&path.to_string_lossy());
    if folded(&real) == folded(&folder) {
        return Ok(real);
    }
    let plain = |path: &&Path| path.file_name().is_some() && !path.is_symlink();
    let below = folder.ancestors().take_while(plain).count();
    let start = folder.ancestors().nth(below).unwrap_or(&folder);
    let mut names: Vec<&OsStr> = real.iter().rev().take(below).collect();
    names.reverse();
    let mut own = start.to_path_buf();
    own.extend(names);
    Ok(own)
}

fn own_name(folder: &Path, name: &OsStr) -> io::Result<OsString> {
    let file = folder.join(name).symlink_metadata()?;
    let folded = |name: &OsStr| crate::system::folded(&name.to_string_lossy());
    let (mut alike, mut same) = (None, None);
    for entry in folder.read_dir()?.flatten() {
        if entry.file_name() == name {
            return Ok(name.to_owned());
        }
        if folded(&entry.file_name()) == folded(name) {
            alike = Some(entry.file_name());
        } else if is_same(&entry, &file) {
            same = Some(entry.file_name());
        }
    }
    let real = || {
        let path = (!file.is_symlink()).then(|| folder.join(name))?;
        let real = organza_files::real_path(&path).ok()?;
        real.file_name().map(OsStr::to_owned)
    };
    let own = alike.or(same).or_else(real);
    Ok(own.unwrap_or_else(|| name.to_owned()))
}

#[cfg(unix)]
fn is_same(entry: &DirEntry, file: &Metadata) -> bool {
    use std::os::unix::fs::{DirEntryExt, MetadataExt};

    entry.ino() == file.ino()
}

#[cfg(not(unix))]
fn is_same(_: &DirEntry, _: &Metadata) -> bool {
    false
}

pub fn trail(path: &Path) -> Vec<Crumb> {
    let home = home();
    let mut trail: Vec<Crumb> = path
        .ancestors()
        .take_while(|p| p.starts_with(&home) || !path.starts_with(&home))
        .map(|p| Crumb {
            label: p
                .file_name()
                .map_or_else(|| root_name(p), |n| n.to_string_lossy().into()),
            path: p.into(),
        })
        .collect();
    trail.reverse();
    trail
}

const FILE_SYSTEM: &str = later!("File System");

fn root_name(root: &Path) -> String {
    let own = root.to_string_lossy();
    match own.trim_end_matches(std::path::MAIN_SEPARATOR) {
        "" if MAC => "Macintosh HD".into(),
        "" => translated(FILE_SYSTEM).into(),
        own => own.into(),
    }
}

fn usual_folders() -> Vec<(PlaceKind, PathBuf)> {
    let usual = [
        (PlaceKind::Desktop, UserFolder::Desktop),
        (PlaceKind::Documents, UserFolder::Documents),
        (PlaceKind::Downloads, UserFolder::Downloads),
        (PlaceKind::Pictures, UserFolder::Pictures),
    ];
    let there = usual.into_iter();
    there
        .filter_map(|(kind, which)| Some((kind, user_folder(which)?)))
        .collect()
}

fn recent() -> SidebarPlace {
    SidebarPlace {
        kind: PlaceKind::Recent,
        label: tr!("Recent").into(),
        path: Location::default(),
        note: String::new(),
        room: None,
        pinned: false,
    }
}

fn places(
    pins: Option<&[PathBuf]>,
    drives: &[Drive],
    searches: &[SavedSearch],
    tags: &[Tag],
    hidden: &[SideGroup],
) -> Vec<PlaceGroup> {
    let place = |kind, label: &str, path: &Path| SidebarPlace {
        kind,
        label: label.into(),
        path: path.into(),
        note: String::new(),
        room: None,
        pinned: false,
    };
    let group = |of: SideGroup, places: Vec<_>| PlaceGroup {
        title: translated(of.name()).into(),
        places: if hidden.contains(&of) {
            Vec::new()
        } else {
            places
        },
    };
    let of_tag = |tag: &Tag| SidebarPlace {
        path: Location::of_tag(&tag.name),
        ..place(PlaceKind::Tag(tag.color), &tag.name, Path::new(""))
    };
    let of_search = |saved: &SavedSearch| {
        let path = search_path(&saved.name);
        place(PlaceKind::Search, &saved.name, Path::new(&path))
    };
    let home = home();
    let usual = usual_folders();
    let pin = |path: &PathBuf| {
        let known = usual.iter().find(|(_, usual)| usual == path);
        let kind = known.map_or(PlaceKind::Folder, |(kind, _)| *kind);
        let name = path.file_name().unwrap_or(path.as_os_str());
        SidebarPlace {
            pinned: true,
            ..place(kind, &name.to_string_lossy(), path)
        }
    };
    let pinned = match pins {
        Some(pins) => pins.iter().map(pin).collect(),
        None => usual.iter().map(|(_, path)| pin(path)).collect(),
    };
    let mut groups = vec![
        PlaceGroup {
            title: String::new(),
            places: vec![place(PlaceKind::Home, tr!("Home"), &home)],
        },
        group(SideGroup::Favourites, pinned),
        group(
            SideGroup::Disks,
            drives
                .iter()
                .map(|Drive { name, path, room }| {
                    let known = name == FILE_SYSTEM;
                    let name = if known { translated(FILE_SYSTEM) } else { name };
                    SidebarPlace {
                        room: *room,
                        ..place(PlaceKind::Disk, name, path)
                    }
                })
                .collect(),
        ),
        group(
            SideGroup::Searches,
            searches.iter().map(of_search).collect(),
        ),
        group(SideGroup::Tags, tags.iter().map(of_tag).collect()),
        PlaceGroup {
            title: String::new(),
            ..group(
                SideGroup::Trash,
                vec![place(PlaceKind::Trash, trash(), Path::new(""))],
            )
        },
    ];
    groups.retain(|group| !group.places.is_empty());
    groups
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
