//! The host of the window: it reads the disk for it, watches the open folders
//! and hands on what the user wants done with files.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use organza::{App, FrameInfo, Image, Key, Ui};
use organza_files::Watch;
use organza_macos::SystemClipboard;
use oryn_ui::{
    Crumb, Folder, ListRequest, PictureRequest, PictureTicket, Place, PlaceGroup, PlaceKind,
    Selected, SidebarPlace, View, Window, Work, items,
};

use crate::work::{News, Task, Worker};

/// The most pictures that are made at the same time.
const PICTURES: usize = 2;
/// How long to leave a folder that keeps changing alone, counted in the time
/// that reading it takes. So it takes a tenth of a processor at most.
const REST: u32 = 9;

enum Answer {
    Listed {
        ticket: u32,
        folder: Result<Folder, String>,
        path: String,
        /// A new watch on the folder, unless it was only read again.
        watch: Option<Watching>,
        took: Duration,
    },
    Pictured(PictureTicket, Option<Image>),
    /// The user has chosen where files go.
    Chosen(Task),
    /// The files did not open.
    Closed(String),
    Work(News),
}

/// Hears the changes of a folder.
struct Watching {
    changed: Arc<AtomicBool>,
    _watch: Watch,
}

impl Watching {
    /// None when the system does not tell of the changes of this folder.
    fn new(path: &Path, wake: fn()) -> Option<Watching> {
        let changed = Arc::new(AtomicBool::new(false));
        let heard = changed.clone();
        // Many changes are one until a frame sees them, also while the window is hidden.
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

/// An open folder.
struct Watched {
    path: String,
    watch: Option<Watching>,
    /// When it was read last, and how long that took.
    read: Instant,
    took: Duration,
}

/// Where the threads bring their answers.
#[derive(Clone)]
struct Outbox {
    sender: Sender<Answer>,
    /// Asks for a frame, from any thread.
    wake: fn(),
}

impl Outbox {
    fn send(&self, answer: Answer) {
        // No one listens once the window has closed.
        let _ = self.sender.send(answer);
        (self.wake)();
    }

    /// Does `work` on a thread of its own and has its answer taken in a frame.
    fn start(&self, work: impl FnOnce(&Outbox) -> Answer + Send + 'static) {
        let outbox = self.clone();
        thread::spawn(move || outbox.send(work(&outbox)));
    }
}

/// The window and the threads that work for it.
pub struct Browser {
    pub window: Window,
    /// Where files are copied to and pasted from.
    pub clipboard: SystemClipboard,
    /// The folder in which it notes the copies that run, to clear up if they end in the middle.
    pub notes: Option<PathBuf>,
    /// Begins with the first work.
    worker: Option<Worker>,
    outbox: Outbox,
    answers: Receiver<Answer>,
    /// How many pictures are being made.
    making: usize,
    /// The folders that are open.
    watched: Vec<Watched>,
}

impl Browser {
    pub fn new(ui: &mut Ui, folder: &Path, view: View, wake: fn()) -> Browser {
        let mut window = Window::new(ui, places(), view);
        window.visit(folder.to_string_lossy());
        let (sender, answers) = channel();
        Browser {
            window,
            clipboard: SystemClipboard::general(),
            notes: None,
            worker: None,
            outbox: Outbox { sender, wake },
            answers,
            making: 0,
            watched: Vec::new(),
        }
    }

    /// Does what the user wants done with files, or hands it on.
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

    /// Opens files in the applications that are made for them.
    fn open(&self, files: &Selected) {
        let (outbox, paths) = (self.outbox.clone(), paths(files));
        let words = match &files.names[..] {
            [name] => format!("Cannot open {name}"),
            names => format!("Cannot open {}", items(names.len())),
        };
        thread::spawn(move || {
            // Each path starts with a "/", so none is taken for an option.
            let opened = Command::new("/usr/bin/open").args(paths).output();
            let why = match opened {
                Ok(output) if output.status.success() => return,
                Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_string(),
                Err(error) => error.to_string(),
            };
            // The system says it in many lines, the reason first.
            let why = why.lines().next().unwrap_or_default().to_string();
            outbox.send(Answer::Closed(format!("{words}: {why}")));
        });
    }

    /// Asks for the folder that the files go to.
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

    /// Has a folder listed on another thread, and watched unless it is only read again.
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
            // It is there before the folder is read, so that no change is missed.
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
                        // Another tab may show the folder as it was before the
                        // new watch. The old one has heard all since then.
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
            Answer::Work(News::Working(words)) => self.window.working(ui, words),
            Answer::Work(News::Ask(clashes)) => self.window.ask(ui, clashes),
            Answer::Work(News::Done(outcome)) => {
                self.window.worked(ui, outcome);
                // The system does not tell of the changes in these.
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
        // A tab may have been closed, or gone to another folder.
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
        self.window.key(ui, key)
    }

    fn closing(&mut self, _: &mut Ui) {
        if let Some(worker) = self.worker.take() {
            worker.close();
        }
    }
}

fn paths(files: &Selected) -> Vec<PathBuf> {
    let folder = Path::new(&files.folder);
    files.names.iter().map(|name| folder.join(name)).collect()
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

/// Lists a folder without the files the system hides.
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

/// The folders on the way to `path`, from the home folder or else from the disk.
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

fn places() -> Vec<PlaceGroup> {
    let place = |kind, label: &str, path: PathBuf| SidebarPlace {
        kind,
        label: label.into(),
        path: path.to_string_lossy().into(),
        note: String::new(),
    };
    let group = |title: &str, places| PlaceGroup {
        title: title.into(),
        places,
    };
    let pinned = [
        (PlaceKind::Desktop, "Desktop"),
        (PlaceKind::Documents, "Documents"),
        (PlaceKind::Downloads, "Downloads"),
        (PlaceKind::Pictures, "Pictures"),
    ];
    vec![
        group("", vec![place(PlaceKind::Home, "Home", home())]),
        group(
            "Pinned",
            pinned
                .map(|(kind, name)| place(kind, name, home().join(name)))
                .into(),
        ),
        group(
            "Disks and servers",
            vec![place(PlaceKind::Disk, "Macintosh HD", "/".into())],
        ),
    ]
}
