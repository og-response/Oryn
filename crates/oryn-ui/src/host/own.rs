use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use organza::Ui;
use oryn_words::tr;

use super::browser::{Answer, Browser};
use crate::{OwnCommand, RunAt, ShortcutChange};

const SOON: Duration = Duration::from_millis(10);
const LATE: Duration = Duration::from_millis(500);

pub trait KeepCommands: Send + Sync {
    fn read(&self) -> Result<Vec<OwnCommand>, String>;

    fn put(&self, before: Option<&str>, command: &OwnCommand) -> Result<Vec<OwnCommand>, String>;

    fn remove(&self, name: &str) -> Result<Vec<OwnCommand>, String>;

    fn start(&self, name: &str, at: &RunAt) -> Result<Box<dyn Started>, String>;
}

pub trait Started: Send {
    fn has_ended(&mut self) -> bool;

    fn stop(&mut self);

    fn how_it_went(self: Box<Self>) -> Option<String>;
}

pub trait KeepFolders: Send + Sync {
    fn visited(&self, folder: &Path);

    fn often(&self, query: &str, most: usize) -> Vec<PathBuf>;

    fn forget(&self) -> Result<(), String>;
}

pub trait KeepFiles: Send + Sync {
    fn used(&self, files: &[PathBuf], changed: bool);

    fn forget(&self) -> Result<(), String>;
}

pub trait KeepTabs: Send + Sync {
    fn read(&self) -> [Vec<PathBuf>; 2];

    fn keep(&self, pinned: [Vec<PathBuf>; 2]) -> Result<(), String>;
}

struct Program {
    number: u64,
    name: String,
    stop: Sender<()>,
}

#[derive(Default)]
pub(super) struct Programs {
    last: u64,
    running: Vec<Program>,
}

impl Programs {
    fn add(&mut self, name: &str) -> (u64, Receiver<()>) {
        let (stop, stops) = channel();
        self.last += 1;
        self.running.push(Program {
            number: self.last,
            name: name.into(),
            stop,
        });
        (self.last, stops)
    }

    fn stop(&self, number: u64) {
        if let Some(program) = self.running.iter().find(|p| p.number == number) {
            let _ = program.stop.send(());
        }
    }

    fn end(&mut self, number: u64) -> Option<String> {
        let at = self.running.iter().position(|p| p.number == number)?;
        Some(self.running.remove(at).name)
    }

    fn list(&self) -> Vec<(u64, String)> {
        let running = self.running.iter();
        running.map(|p| (p.number, p.name.clone())).collect()
    }
}

fn wait_for(mut program: Box<dyn Started>, stops: &Receiver<()>) -> Option<String> {
    let mut wait = SOON;
    while !program.has_ended() {
        match stops.recv_timeout(wait) {
            Ok(()) => program.stop(),
            Err(RecvTimeoutError::Timeout) => wait = (wait * 2).min(LATE),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    program.how_it_went()
}

impl Browser {
    pub(super) fn read_commands(&self) {
        if let Some(commands) = self.commands.clone() {
            self.outbox
                .start(move |_| Answer::Commands(commands.read()));
        }
    }

    pub(super) fn show_commands(
        &mut self,
        ui: &mut Ui,
        commands: Result<Vec<OwnCommand>, String>,
    ) -> bool {
        let (list, trouble) = match commands {
            Ok(list) => (list, None),
            Err(why) => (self.own.clone(), Some(why)),
        };
        self.own.clone_from(&list);
        self.window.set_own_commands(ui, list, trouble.as_deref());
        trouble.is_none()
    }

    pub(super) fn put_command(&mut self, ui: &mut Ui, before: Option<&str>, own: &OwnCommand) {
        let kept = match &self.commands {
            Some(commands) => commands.put(before, own),
            None => Err(tr!("This window does not keep them").into()),
        };
        if !self.show_commands(ui, kept) {
            return;
        }
        let Some(before) = before else {
            return;
        };
        let name = own.name.trim();
        if before != name
            && let Some(keys) = self.shortcuts.get(&run(before)).cloned()
        {
            self.set_keys(ui, &[(run(before), None), (run(name), Some(keys))]);
        }
    }

    pub(super) fn drop_command(&mut self, ui: &mut Ui, name: &str) {
        let kept = match &self.commands {
            Some(commands) => commands.remove(name),
            None => Err(tr!("This window does not keep them").into()),
        };
        if self.show_commands(ui, kept) && self.shortcuts.contains_key(&run(name)) {
            self.set_keys(ui, &[(run(name), None)]);
        }
    }

    pub(super) fn set_keys(&mut self, ui: &mut Ui, changes: &[ShortcutChange]) {
        let kept = match &self.keep_keys {
            Some(keep) => keep(changes),
            None => Err(tr!("This window does not keep them").into()),
        };
        let trouble = match kept {
            Ok(shortcuts) => {
                self.shortcuts = shortcuts;
                None
            }
            Err(why) => Some(tr!("The shortcuts stay as they were. {why}", why = why)),
        };
        let shortcuts = self.shortcuts.clone();
        self.window.set_shortcuts(ui, shortcuts, trouble.as_deref());
    }

    pub(super) fn run_own(&mut self, ui: &mut Ui, name: String, at: RunAt) {
        let Some(commands) = self.commands.clone() else {
            return;
        };
        let (number, stops) = self.programs.add(&name);
        self.window.set_running(self.programs.list());
        self.window.say(ui, tr!("“{name}” is running", name = name));
        self.outbox.start(move |_| {
            let started = commands.start(&name, &at);
            Answer::Ran(
                number,
                started.map_or_else(Some, |program| wait_for(program, &stops)),
            )
        });
    }

    pub(super) fn stop_run(&self, number: u64) {
        self.programs.stop(number);
    }

    pub(super) fn ran(&mut self, ui: &mut Ui, number: u64, words: Option<String>) {
        let Some(name) = self.programs.end(number) else {
            return;
        };
        self.window.set_running(self.programs.list());
        let words = words.unwrap_or_else(|| tr!("“{name}” is done", name = name));
        self.window.say(ui, words);
    }

    pub(super) fn went_to(&self, folder: &Path) {
        if let Some(folders) = self.folders.clone() {
            let folder = folder.to_path_buf();
            std::thread::spawn(move || folders.visited(&folder));
        }
    }

    pub(super) fn find_often(&self, query: String, most: usize) {
        let folders = self.folders.clone();
        self.outbox.start(move |_| {
            let found = folders.map(|folders| folders.often(&query, most));
            let found = found.unwrap_or_default().into_iter();
            Answer::Often(found.map(|path| path.to_string_lossy().into()).collect())
        });
    }

    pub(super) fn used(&self, files: Vec<PathBuf>, changed: bool) {
        if let Some(kept) = self.files.clone() {
            std::thread::spawn(move || kept.used(&files, changed));
        }
    }

    pub(super) fn forget_recent(&mut self, ui: &mut Ui) {
        let files = self.files.as_ref().map_or(Ok(()), |f| f.forget());
        let folders = self.folders.as_ref().map_or(Ok(()), |f| f.forget());
        if let Err(why) = files.and(folders) {
            let words = tr!("The lists are not cleared. {why}", why = why);
            self.window.say(ui, words);
        }
    }

    pub(super) fn show_pins(&mut self, ui: &mut Ui) {
        if let Some(tabs) = &self.tabs {
            let text = |path: PathBuf| path.into_os_string().into_string().ok();
            let pinned = tabs.read();
            let pinned = pinned.map(|side| side.into_iter().filter_map(text).collect());
            self.window.open_pins(ui, pinned);
        }
    }

    pub(super) fn keep_pins(&mut self, ui: &mut Ui, pinned: [Vec<String>; 2]) {
        let path = |side: Vec<String>| side.into_iter().map(PathBuf::from).collect();
        let kept = self
            .tabs
            .as_ref()
            .map_or(Ok(()), |t| t.keep(pinned.map(path)));
        if let Err(why) = kept {
            let words = tr!(
                "The pinned tabs will not be here next time. {why}",
                why = why
            );
            self.window.say(ui, words);
        }
    }

    pub(super) fn forget_folders(&mut self, ui: &mut Ui) {
        let forgot = self.folders.as_ref().map_or(Ok(()), |f| f.forget());
        self.window.say(
            ui,
            match forgot {
                Ok(()) => tr!("The folders that you use often are forgotten").to_string(),
                Err(why) => tr!("The folders are not forgotten. {why}", why = why),
            },
        );
    }
}

fn run(name: &str) -> String {
    format!("run:{name}")
}
