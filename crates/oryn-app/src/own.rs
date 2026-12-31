use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use oryn_core::frecency::Frecency;
use oryn_core::keymap;
use oryn_core::pinned_tabs::PinnedTabs;
use oryn_core::plain_error::plain_error;
use oryn_core::recent::now_ms;
use oryn_core::user_commands::{Place, Running, UserCommand, UserCommands};
use oryn_ui::host::{KeepCommands, KeepFolders, KeepTabs, Started};
use oryn_ui::{OwnCommand, RunAt, ShortcutChange, Shortcuts};
use oryn_words::tr;

pub fn keep_keys(changes: &[ShortcutChange]) -> Result<Shortcuts, String> {
    let file = keymap::path().ok_or(tr!("There is no folder to keep them in"))?;
    keymap::change(&file, changes).map_err(|error| plain_error(&error.to_string()))
}

pub struct SavedCommands(Option<PathBuf>);

impl SavedCommands {
    pub fn here() -> SavedCommands {
        SavedCommands(UserCommands::path())
    }

    fn file(&self) -> Result<&Path, String> {
        let file = self.0.as_deref();
        file.ok_or_else(|| tr!("There is no folder to keep them in").into())
    }

    fn change<T>(
        &self,
        change: impl FnOnce(&mut UserCommands) -> Result<T, String>,
    ) -> Result<Vec<OwnCommand>, String> {
        let changed = UserCommands::change(self.file()?, change);
        changed.map(shown).map_err(|why| plain_error(&why))
    }
}

fn shown(commands: UserCommands) -> Vec<OwnCommand> {
    let shown = |command: UserCommand| OwnCommand {
        line: command.line(),
        name: command.name,
    };
    commands.list.into_iter().map(shown).collect()
}

fn gone(name: &str) -> String {
    tr!("There is no command “{name}” any more", name = name)
}

impl KeepCommands for SavedCommands {
    fn read(&self) -> Result<Vec<OwnCommand>, String> {
        let Some(file) = &self.0 else {
            return Ok(Vec::new());
        };
        let commands = UserCommands::load_from(file);
        commands.map(shown).map_err(|why| plain_error(&why))
    }

    fn put(&self, before: Option<&str>, command: &OwnCommand) -> Result<Vec<OwnCommand>, String> {
        self.change(|commands| {
            let index = match before {
                Some(name) => Some(commands.position(name).ok_or_else(|| gone(name))?),
                None => None,
            };
            commands.put(index, &command.name, &command.line)
        })
    }

    fn remove(&self, name: &str) -> Result<Vec<OwnCommand>, String> {
        self.change(|commands| {
            if let Some(index) = commands.position(name) {
                commands.remove(index);
            }
            Ok(())
        })
    }

    fn start(&self, name: &str, at: &RunAt) -> Result<Box<dyn Started>, String> {
        let commands = UserCommands::load_from(self.file()?).map_err(|why| plain_error(&why))?;
        let index = commands.position(name).ok_or_else(|| gone(name))?;
        let place = Place {
            file: at.file.clone(),
            selected: at.selected.clone(),
            dir: at.folder.clone(),
            other: at.other.clone(),
        };
        let started = commands.list[index].start(&place);
        let running = started.map_err(|why| plain_error(&why))?;
        Ok(Box::new(Program(running)))
    }
}

struct Program(Running);

impl Started for Program {
    fn has_ended(&mut self) -> bool {
        self.0.ended()
    }

    fn stop(&mut self) {
        self.0.stop();
    }

    fn how_it_went(self: Box<Self>) -> Option<String> {
        self.0.finish()
    }
}

pub struct SavedFolders {
    file: PathBuf,
    saves: Mutex<()>,
}

impl SavedFolders {
    pub fn here() -> Option<SavedFolders> {
        Frecency::path().map(SavedFolders::new)
    }

    fn new(file: PathBuf) -> SavedFolders {
        SavedFolders {
            file,
            saves: Mutex::default(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Frecency)) -> Result<(), String> {
        let _saves = self.saves.lock().unwrap_or_else(PoisonError::into_inner);
        let mut folders = Frecency::load_from(&self.file);
        change(&mut folders);
        let saved = folders.save_to(&self.file);
        saved.map_err(|error| plain_error(&error.to_string()))
    }
}

pub struct SavedTabs(PathBuf);

impl SavedTabs {
    pub fn here() -> Option<SavedTabs> {
        PinnedTabs::path().map(SavedTabs)
    }
}

impl KeepTabs for SavedTabs {
    fn read(&self) -> [Vec<PathBuf>; 2] {
        let PinnedTabs { left, right } = PinnedTabs::load_from(&self.0);
        [left, right]
    }

    fn keep(&self, [left, right]: [Vec<PathBuf>; 2]) -> Result<(), String> {
        let saved = PinnedTabs { left, right }.save_to(&self.0);
        saved.map_err(|error| plain_error(&error.to_string()))
    }
}

impl KeepFolders for SavedFolders {
    fn visited(&self, folder: &Path) {
        let _ = self.change(|folders| folders.visit(folder, now_ms()));
    }

    fn often(&self, query: &str, most: usize) -> Vec<PathBuf> {
        Frecency::load_from(&self.file).query(query, now_ms(), most)
    }

    fn forget(&self) -> Result<(), String> {
        self.change(Frecency::clear)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::start::tests::Room;

    fn own(name: &str, line: &str) -> OwnCommand {
        OwnCommand {
            name: name.into(),
            line: line.into(),
        }
    }

    fn commands(room: &Room) -> SavedCommands {
        SavedCommands(Some(room.0.join("commands.json")))
    }

    fn end(mut program: Box<dyn Started>) -> Option<String> {
        let start = Instant::now();
        while !program.has_ended() {
            assert!(start.elapsed() < Duration::from_secs(30), "it goes on");
            std::thread::sleep(Duration::from_millis(5));
        }
        program.how_it_went()
    }

    #[test]
    fn the_commands_of_the_old_window_are_there_and_can_be_changed() {
        let room = Room::new("own-commands");
        let saved =
            r#"{"list":[{"name":"Zip","program":"zip","args":["-r","my files.zip","%s"]}]}"#;
        std::fs::write(room.0.join("commands.json"), saved).expect("a file");
        let kept = commands(&room);
        let zip = own("Zip", r#"zip -r "my files.zip" %s"#);
        assert_eq!(kept.read(), Ok(vec![zip.clone()]));
        let tar = own("Tar", "tar -cf a.tar %s");
        assert_eq!(kept.put(None, &tar), Ok(vec![zip.clone(), tar.clone()]));
        let taken = kept.put(Some("Tar"), &own("zip", "zip"));
        assert_eq!(taken, Err("A command named “zip” already exists.".into()));
        assert_eq!(kept.put(Some("Gone"), &tar), Err(gone("Gone")));
        let pack = own("Pack", "tar %d");
        assert_eq!(kept.put(Some("Tar"), &pack), Ok(vec![zip.clone(), pack]));
        assert_eq!(kept.remove("Pack"), Ok(vec![zip.clone()]));
        assert_eq!(kept.remove("Pack"), Ok(vec![zip]), "it is gone already");
    }

    #[test]
    fn a_damaged_file_is_put_aside_and_told() {
        let room = Room::new("damaged-commands");
        std::fs::write(room.0.join("commands.json"), "{").expect("a file");
        let kept = commands(&room);
        assert!(kept.read().unwrap_err().contains("commands.json.bad"));
        assert_eq!(kept.read(), Ok(Vec::new()));
        assert_eq!(SavedCommands(None).read(), Ok(Vec::new()));
        assert!(SavedCommands(None).remove("a").is_err());
    }

    #[test]
    fn a_missing_program_and_a_failed_one_say_so() {
        let room = Room::new("missing-program");
        let kept = commands(&room);
        kept.put(None, &own("None", "oryn-no-such-program"))
            .expect("it is kept");
        let fails = if cfg!(windows) {
            "cmd /c exit 3"
        } else {
            "sh -c 'exit 3'"
        };
        kept.put(None, &own("Fails", fails)).expect("it is kept");
        let at = RunAt {
            folder: room.0.clone(),
            ..RunAt::default()
        };
        let why = kept.start("None", &at).err().expect("no program");
        assert!(why.starts_with("Could not start “oryn-no-such-program”"));
        assert!(!why.contains("os error"), "{why}");
        assert_eq!(kept.start("Gone", &at).err(), Some(gone("Gone")));
        let program = kept.start("Fails", &at).expect("it starts");
        assert_eq!(end(program).as_deref(), Some("“Fails” ended with error 3."));
    }

    #[test]
    fn a_program_that_goes_on_can_be_stopped() {
        let room = Room::new("endless-program");
        let kept = commands(&room);
        let line = if cfg!(windows) {
            "ping -n 60 127.0.0.1"
        } else {
            "sleep 60"
        };
        kept.put(None, &own("Long", line)).expect("it is kept");
        let at = RunAt {
            folder: std::env::temp_dir(),
            ..RunAt::default()
        };
        let mut program = kept.start("Long", &at).expect("it starts");
        assert!(!program.has_ended());
        program.stop();
        assert_eq!(end(program).as_deref(), Some("Stopped “Long”."));
    }

    #[test]
    fn the_pinned_tabs_of_the_old_window_are_there_and_can_be_changed() {
        let room = Room::new("own-tabs");
        let file = room.0.join("pinned_tabs.json");
        let kept = SavedTabs(file.clone());
        assert!(kept.read().iter().all(Vec::is_empty));
        std::fs::write(&file, r#"{"left":["/a"],"right":["/b","/c"]}"#).expect("a file");
        let [left, right] = kept.read();
        assert_eq!(left, [PathBuf::from("/a")]);
        assert_eq!(right, [PathBuf::from("/b"), PathBuf::from("/c")]);
        let pinned = [right, left];
        assert_eq!(kept.keep(pinned.clone()), Ok(()));
        assert_eq!(kept.read(), pinned);
        let nowhere = SavedTabs(file.join("inside.json"));
        assert!(nowhere.keep(pinned).is_err());
    }

    #[test]
    fn folders_are_offered_by_how_often_they_are_opened() {
        let room = Room::new("often");
        let kept = SavedFolders::new(room.0.join("frecency.json"));
        let folders = ["Alpha", "Beta"].map(|name| room.0.join(name));
        for folder in &folders {
            std::fs::create_dir(folder).expect("a folder");
            kept.visited(folder);
        }
        kept.visited(&folders[1]);
        kept.visited(&room.0.join("gone"));
        let [alpha, beta] = folders;
        assert_eq!(kept.often("", 9), [beta.clone(), alpha.clone()]);
        assert_eq!(kept.often("", 1), [beta]);
        assert_eq!(kept.often("alp", 9), [alpha]);
        kept.forget().expect("they are forgotten");
        assert!(kept.often("", 9).is_empty());
    }
}
