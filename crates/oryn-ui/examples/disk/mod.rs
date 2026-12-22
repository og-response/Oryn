//! A host for the window that reads the disk with `std::fs` and never writes.
//! Oryn's own services take its place once the crate is part of the app.

use std::fs;
use std::os::macos::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use organza::{App, FrameInfo, Key, Ui};
use oryn_ui::{
    Crumb, Entry, Folder, Found, Picture, PictureRequest, PictureTicket, Place, PlaceGroup,
    PlaceKind, SidebarPlace, View, Window,
};

/// The most pictures that are made at the same time. Each needs the whole
/// picture in memory while it is made small.
const PICTURES: usize = 2;
/// The largest file a picture is made of, in bytes.
const LARGEST: u64 = 40 << 20;
/// The `st_flags` bit of a file the system hides.
const HIDDEN: u32 = 0x8000;

enum Answer {
    Listed(u32, Result<Folder, String>),
    Pictured(PictureTicket, Option<Picture>),
}

/// The window and the threads that work for it.
pub struct Browser {
    pub window: Window,
    sender: Sender<Answer>,
    answers: Receiver<Answer>,
    /// The pictures that are being made.
    making: usize,
    /// Asks for a frame, from any thread.
    wake: fn(),
    zone: i64,
}

impl Browser {
    pub fn new(ui: &mut Ui, folder: &Path, view: View, wake: fn()) -> Browser {
        let mut window = Window::new(ui, places(), view);
        window.visit(folder.to_string_lossy());
        let (sender, answers) = channel();
        Browser {
            window,
            sender,
            answers,
            making: 0,
            wake,
            zone: zone(),
        }
    }

    /// Does `work` on a thread of its own and has its answer taken in a frame.
    fn start(&self, work: impl FnOnce() -> Answer + Send + 'static) {
        let (sender, wake) = (self.sender.clone(), self.wake);
        thread::spawn(move || {
            // No one listens once the window has closed.
            let _ = sender.send(work());
            wake();
        });
    }
}

impl App for Browser {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        while let Ok(answer) = self.answers.try_recv() {
            match answer {
                Answer::Listed(ticket, folder) => self.window.listed(ui, ticket, folder),
                Answer::Pictured(ticket, picture) => {
                    self.making -= 1;
                    self.window.pictured(ui, ticket, picture);
                }
            }
        }
        self.window.frame(ui, info);
        while let Some(request) = self.window.next_list() {
            let zone = self.zone;
            self.start(move || Answer::Listed(request.ticket, list(&request.place, zone)));
        }
        while self.making < PICTURES
            && let Some(request) = self.window.next_picture()
        {
            self.making += 1;
            self.start(move || Answer::Pictured(request.ticket, picture(&request)));
        }
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        self.window.key(ui, key)
    }
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

/// Lists a folder without the files the system hides.
pub fn list(place: &Place, zone: i64) -> Result<Folder, String> {
    let path = match place {
        Place::At(path) => PathBuf::from(path),
        Place::Inside { parent, name } => Path::new(parent).join(name),
    };
    let files = fs::read_dir(&path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let mut found = Found::default();
    // A file that goes away while the folder is read is left out.
    for file in files.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        let Ok(facts) = file.metadata() else { continue };
        if name.starts_with('.') || facts.st_flags() & HIDDEN != 0 {
            continue;
        }
        let folder = if facts.is_symlink() {
            file.path().is_dir()
        } else {
            facts.is_dir()
        };
        let modified = facts.st_mtime() + zone;
        found.push(Entry {
            name: &name,
            folder,
            size: facts.len(),
            modified,
        });
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Ok(Folder {
        trail: trail(&path),
        entries: found.sorted(),
        now: now + zone,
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

/// The seconds that local time is ahead of UTC. `std` does not know them.
pub fn zone() -> i64 {
    let read = || {
        let out = Command::new("date").arg("+%z").output().ok()?;
        let offset: i64 = String::from_utf8(out.stdout).ok()?.trim().parse().ok()?;
        Some((offset / 100 * 60 + offset % 100) * 60)
    };
    read().unwrap_or(0)
}

/// Makes a picture small, on the thread that calls. It keeps the middle and
/// takes the mean of the pixels that fall on one.
fn picture(request: &PictureRequest) -> Option<Picture> {
    let path = Path::new(&request.folder).join(&request.file);
    if fs::metadata(&path).ok()?.len() > LARGEST {
        return None;
    }
    let whole = organza_macos::load_image(&path).ok()?;
    let (width, height) = (request.width as usize, request.height as usize);
    let (from_w, from_h) = (whole.width as usize, whole.height as usize);
    let scale = (from_w as f64 / width as f64).min(from_h as f64 / height as f64);
    let left = (from_w as f64 - width as f64 * scale) / 2.;
    let top = (from_h as f64 - height as f64 * scale) / 2.;
    let span = |start: f64, i: usize, end: usize| {
        let from = ((start + i as f64 * scale) as usize).min(end - 1);
        let to = ((start + (i + 1) as f64 * scale) as usize).clamp(from + 1, end);
        from..to
    };
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let (columns, rows) = (span(left, x, from_w), span(top, y, from_h));
            let count = (columns.len() * rows.len()) as u32;
            let mut sum = [0u32; 4];
            for row in rows {
                let line = &whole.pixels[(row * from_w + columns.start) * 4..][..columns.len() * 4];
                for pixel in line.as_chunks::<4>().0 {
                    sum.iter_mut()
                        .zip(pixel)
                        .for_each(|(sum, part)| *sum += u32::from(*part));
                }
            }
            pixels.extend(sum.map(|sum| (sum / count) as u8));
        }
    }
    Some(Picture {
        width: request.width,
        height: request.height,
        pixels,
    })
}
