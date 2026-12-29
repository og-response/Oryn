use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{
    Crumb, Folder, ListRequest, PictureRequest, PictureTicket, Place, PlaceGroup, PlaceKind,
    Selected, SidebarPlace, View, Window, Work, items,
};
use organza::{App, FrameInfo, Image, Key, Ui};
use organza_files::Watch;
use organza_macos::SystemClipboard;

use super::Newer;
use super::work::{News, Task, Worker};

const PICTURES: usize = 2;
const REST: u32 = 9;

enum Answer {
    Listed {
        ticket: u32,
        folder: Result<Folder, String>,
        path: String,
        watch: Option<Watching>,
        took: Duration,
    },
    Pictured(PictureTicket, Option<Image>),
    Chosen(Task),
    Closed(String),
    Work(News),
    Newer(Newer),
    Installed(Newer, Result<PathBuf, String>),
}

#[derive(Default)]
enum Update {
    #[default]
    None,
    Newer(Newer),
    Getting,
    Ready(PathBuf),
}

pub enum Leave {
    Quit,
    Restart(PathBuf),
}

struct Watching {
    changed: Arc<AtomicBool>,
    _watch: Watch,
}

impl Watching {
    fn new(path: &Path, wake: fn()) -> Option<Watching> {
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

    fn take(&self) -> bool {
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
struct Outbox {
    sender: Sender<Answer>,
    wake: fn(),
}

impl Outbox {
    fn send(&self, answer: Answer) {
        let _ = self.sender.send(answer);
        (self.wake)();
    }

    fn start(&self, work: impl FnOnce(&Outbox) -> Answer + Send + 'static) {
        let outbox = self.clone();
        thread::spawn(move || outbox.send(work(&outbox)));
    }
}

pub struct Browser {
    pub window: Window,
    pub clipboard: SystemClipboard,
    pub notes: Option<PathBuf>,
    pub leaves: Option<Leave>,
    update: Update,
    worker: Option<Worker>,
    outbox: Outbox,
    answers: Receiver<Answer>,
    making: usize,
    watched: Vec<Watched>,
}

impl Browser {
    pub fn new(
        ui: &mut Ui,
        folder: &Path,
        pins: Option<&[PathBuf]>,
        view: View,
        wake: fn(),
    ) -> Browser {
        let mut window = Window::new(ui, places(pins), view);
        window.visit(folder.to_string_lossy());
        let (sender, answers) = channel();
        Browser {
            window,
            clipboard: SystemClipboard::general(),
            notes: None,
            leaves: None,
            update: Update::None,
            worker: None,
            outbox: Outbox { sender, wake },
            answers,
            making: 0,
            watched: Vec::new(),
        }
    }

    pub fn look_for_newer(&self, look: impl FnOnce() -> Option<Newer> + Send + 'static) {
        let outbox = self.outbox.clone();
        thread::spawn(move || {
            if let Some(newer) = look() {
                outbox.send(Answer::Newer(newer));
            }
        });
    }

    fn is_busy(&self) -> bool {
        matches!(self.update, Update::Getting) || self.worker.as_ref().is_some_and(Worker::is_busy)
    }

    fn offer(&mut self, ui: &mut Ui, update: Update) {
        let word = match &update {
            Update::Newer(newer) => Some(format!("Update to {}", newer.version)),
            Update::Ready(_) => Some("Restart to update".into()),
            Update::None | Update::Getting => None,
        };
        self.update = update;
        self.window.offer_update(ui, word);
    }

    fn go_on_with_update(&mut self, ui: &mut Ui) {
        match std::mem::take(&mut self.update) {
            Update::Newer(newer) => {
                let words = format!("Getting Oryn {}. You can go on working", newer.version);
                self.offer(ui, Update::Getting);
                self.window.say(ui, words);
                self.outbox.start(move |_| {
                    let done = (newer.install)();
                    Answer::Installed(newer, done)
                });
            }
            Update::Ready(app) if self.is_busy() => {
                self.update = Update::Ready(app);
                let words = "Oryn is still working. Restart it when that is done";
                self.window.say(ui, words);
            }
            Update::Ready(app) => self.leaves = Some(Leave::Restart(app)),
            update => self.update = update,
        }
    }

    fn work(&mut self, ui: &mut Ui, work: Work) {
        let task = match work {
            Work::Open(files) => return self.open(&files),
            Work::Copy(files) => return self.clipboard.set_files(&paths(&files)),
            Work::Send { files, moves } => return self.send(&files, moves),
            Work::Stop => return self.worker.iter().for_each(Worker::stop),
            Work::Settle(choices) => {
                return self.worker.iter().for_each(|w| w.settle(choices.clone()));
            }
            Work::Paste { folder, moves } => {
                let files = self.clipboard.files();
                if files.is_empty() {
                    return self.window.say(ui, "There are no files to paste");
                }
                Task::Put {
                    files,
                    to: folder.into(),
                    moves,
                }
            }
            Work::NewFolder { folder, name } => Task::NewFolder {
                folder: folder.into(),
                name,
            },
            Work::Rename { folder, names } => Task::Rename {
                folder: folder.into(),
                names,
            },
            Work::Trash(files) => Task::Trash(paths(&files)),
            Work::Undo(number) => Task::Undo(number),
            Work::Update => return self.go_on_with_update(ui),
            Work::Quit => return self.leaves = Some(Leave::Quit),
        };
        self.start(task);
    }

    fn start(&mut self, task: Task) {
        let (outbox, notes) = (&self.outbox, &self.notes);
        let worker = self.worker.get_or_insert_with(|| {
            let outbox = outbox.clone();
            Worker::start(notes.clone(), move |news| outbox.send(Answer::Work(news)))
        });
        worker.ask(task);
    }

    fn open(&self, files: &Selected) {
        let (outbox, paths) = (self.outbox.clone(), paths(files));
        let words = match &files.names[..] {
            [name] => format!("Cannot open {name}"),
            names => format!("Cannot open {}", items(names.len())),
        };
        thread::spawn(move || {
            let opened = Command::new("/usr/bin/open").args(paths).output();
            let why = match opened {
                Ok(output) if output.status.success() => return,
                Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_string(),
                Err(error) => error.to_string(),
            };
            let why = why.lines().next().unwrap_or_default().to_string();
            outbox.send(Answer::Closed(format!("{words}: {why}")));
        });
    }

    fn send(&self, files: &Selected, moves: bool) {
        let verb = if moves { "Move" } else { "Copy" };
        let message = format!("{verb} {} to:", items(files.names.len()));
        let (outbox, files, start) = (
            self.outbox.clone(),
            paths(files),
            PathBuf::from(&files.folder),
        );
        organza_macos::choose_folder(&message, verb, &start, move |_, to| {
            outbox.send(Answer::Chosen(Task::Put { files, to, moves }));
        });
    }

    fn list(&self, request: ListRequest) {
        let path = match request.place {
            Place::At(path) => PathBuf::from(path),
            Place::Inside { parent, name } => Path::new(&parent).join(name),
        };
        let name = path.to_string_lossy().to_string();
        let last = self.watched.iter().find(|w| w.path == name);
        let rest = last.filter(|_| request.again).map_or(Duration::ZERO, |w| {
            (w.took * REST).saturating_sub(w.read.elapsed())
        });
        self.outbox.start(move |outbox| {
            thread::sleep(rest);
            let watch = if request.again {
                None
            } else {
                Watching::new(&path, outbox.wake)
            };
            let start = Instant::now();
            Answer::Listed {
                ticket: request.ticket,
                folder: list(&path),
                path: name,
                watch,
                took: start.elapsed(),
            }
        });
    }

    fn picture(&mut self, request: PictureRequest) {
        self.making += 1;
        self.outbox.start(move |_| {
            let path = Path::new(&request.folder).join(&request.file);
            let image = organza_macos::load_image_covering(&path, request.width, request.height);
            Answer::Pictured(request.ticket, image.ok())
        });
    }

    fn take(&mut self, ui: &mut Ui, answer: Answer) {
        match answer {
            Answer::Listed {
                ticket,
                folder,
                path,
                watch,
                took,
            } => {
                self.window.listed(ui, ticket, folder);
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
            Answer::Pictured(ticket, image) => {
                self.making -= 1;
                self.window.pictured(ui, ticket, image);
            }
            Answer::Chosen(task) => self.start(task),
            Answer::Closed(words) => self.window.say(ui, words),
            Answer::Newer(newer) => self.offer(ui, Update::Newer(newer)),
            Answer::Installed(newer, Ok(app)) => {
                self.offer(ui, Update::Ready(app));
                let words = format!("Oryn {} is in place. Restart to use it", newer.version);
                self.window.say(ui, words);
            }
            Answer::Installed(newer, Err(why)) => {
                self.offer(ui, Update::Newer(newer));
                self.window.say(ui, format!("Oryn is not updated. {why}"));
            }
            Answer::Work(News::Working(words)) => self.window.working(ui, words),
            Answer::Work(News::Ask(clashes)) => self.window.ask(ui, clashes),
            Answer::Work(News::Done(outcome)) => {
                self.window.worked(ui, outcome);
                for folder in self.watched.iter().filter(|w| w.watch.is_none()) {
                    self.window.changed(&folder.path);
                }
            }
        }
    }
}

impl App for Browser {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        while let Ok(answer) = self.answers.try_recv() {
            self.take(ui, answer);
        }
        for folder in &self.watched {
            if folder.watch.as_ref().is_some_and(Watching::take) {
                self.window.changed(&folder.path);
            }
        }
        self.window.frame(ui, info);
        let window = &self.window;
        self.watched
            .retain(|w| window.folders().any(|path| path == w.path));
        while let Some(work) = self.window.next_work() {
            self.work(ui, work);
        }
        while let Some(request) = self.window.next_list() {
            self.list(request);
        }
        while self.making < PICTURES
            && let Some(request) = self.window.next_picture()
        {
            self.picture(request);
        }
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        if is_quit(key) && self.is_busy() && self.window.ask_to_quit(ui) {
            return true;
        }
        self.window.key(ui, key)
    }

    fn closing(&mut self, _: &mut Ui) {
        if let Some(worker) = self.worker.take() {
            worker.close();
        }
    }
}

fn is_quit(key: &Key) -> bool {
    key.name == "q" && key.command && !key.shift && !key.option && !key.control
}

fn paths(files: &Selected) -> Vec<PathBuf> {
    let folder = Path::new(&files.folder);
    files.names.iter().map(|name| folder.join(name)).collect()
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

pub fn list(path: &Path) -> Result<Folder, String> {
    let entries = organza_files::list(path, |file| !file.hidden)
        .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    Ok(Folder {
        trail: trail(path),
        entries,
        now: now.map_or(0, |d| d.as_secs() as i64),
    })
}

fn trail(path: &Path) -> Vec<Crumb> {
    let home = home();
    let mut trail: Vec<Crumb> = path
        .ancestors()
        .take_while(|p| p.starts_with(&home) || !path.starts_with(&home))
        .map(|p| Crumb {
            label: p
                .file_name()
                .map_or("Macintosh HD".into(), |n| n.to_string_lossy().into()),
            path: p.to_string_lossy().into(),
        })
        .collect();
    trail.reverse();
    trail
}

fn places(pins: Option<&[PathBuf]>) -> Vec<PlaceGroup> {
    let place = |kind, label: &str, path: &Path| SidebarPlace {
        kind,
        label: label.into(),
        path: path.to_string_lossy().into(),
        note: String::new(),
    };
    let group = |title: &str, places| PlaceGroup {
        title: title.into(),
        places,
    };
    let home = home();
    let usual = [
        (PlaceKind::Desktop, home.join("Desktop")),
        (PlaceKind::Documents, home.join("Documents")),
        (PlaceKind::Downloads, home.join("Downloads")),
        (PlaceKind::Pictures, home.join("Pictures")),
    ];
    let pin = |path: &PathBuf| {
        let known = usual.iter().find(|(_, usual)| usual == path);
        let kind = known.map_or(PlaceKind::Folder, |(kind, _)| *kind);
        let name = path.file_name().unwrap_or(path.as_os_str());
        place(kind, &name.to_string_lossy(), path)
    };
    let pinned = match pins {
        Some(pins) => pins.iter().map(pin).collect(),
        None => usual.iter().map(|(_, path)| pin(path)).collect(),
    };
    let mut groups = vec![
        group("", vec![place(PlaceKind::Home, "Home", &home)]),
        group("Pinned", pinned),
        group(
            "Disks and servers",
            vec![place(PlaceKind::Disk, "Macintosh HD", Path::new("/"))],
        ),
    ];
    groups.retain(|group| !group.places.is_empty());
    groups
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
