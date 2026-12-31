use std::path::PathBuf;
use std::slice::from_ref;
use std::thread;

use oryn_core::compare::{Places, Program};
use oryn_core::plain_error::plain_error;
use oryn_core::settings::Settings;
use oryn_core::tools::launch::remember;
use oryn_ui::host::Openers;
use oryn_words::tr;

const MOST: usize = 20;

pub struct SystemOpeners {
    file: Option<PathBuf>,
    places: fn() -> Places,
}

impl SystemOpeners {
    pub fn here() -> SystemOpeners {
        SystemOpeners {
            file: Settings::path(),
            places: Places::here,
        }
    }

    fn remember(&self, line: &str) -> Vec<String> {
        let Some(file) = &self.file else {
            return vec![line.into()];
        };
        let mut recent = Settings::load_from(file).open_with;
        remember(&mut recent, line);
        let _ = Settings::save_open_with(file, &recent);
        recent
    }
}

impl Openers for SystemOpeners {
    fn open_with(&self, line: &str, files: &[PathBuf]) -> Result<Vec<String>, String> {
        let program = (self.places)().app(line)?;
        start(&program, files)?;
        Ok(self.remember(line))
    }

    fn edit(&self, line: &str, files: &[PathBuf]) -> Result<(), String> {
        if files.len() > MOST {
            return Err(tr!(
                "At most {most} files open in the text editor at once",
                most = MOST
            ));
        }
        let program = (self.places)().editor(line)?;
        files
            .iter()
            .try_for_each(|file| start(&program, from_ref(file)))
    }
}

fn start(program: &Program, files: &[PathBuf]) -> Result<(), String> {
    let cannot = |why: std::io::Error| {
        plain_error(&tr!(
            "Cannot start {name}: {why}",
            name = program.name,
            why = why
        ))
    };
    let mut child = program.open(files).map_err(cannot)?;
    if !program.tells_how_it_went() {
        thread::spawn(move || child.wait());
        return Ok(());
    }
    match child.wait().map_err(cannot)?.success() {
        true => Ok(()),
        false => Err(tr!(
            "{name} did not open. Is the name right?",
            name = program.name
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::tests::Room;

    #[test]
    fn a_missing_program_is_told_and_not_remembered() {
        let room = Room::new("no-opener");
        let openers = SystemOpeners {
            file: Some(room.0.join("settings.json")),
            places: Places::here,
        };
        let files = [room.0.join("a.txt")];
        std::fs::write(&files[0], "a").expect("a file");
        assert!(openers.open_with("no-such-program-here", &files).is_err());
        assert!(openers.edit("no-such-program-here", &files).is_err());
        assert!(!room.0.join("settings.json").exists());
        let many = vec![files[0].clone(); MOST + 1];
        assert!(openers.edit("", &many).unwrap_err().contains("20"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_gets_the_files_and_is_remembered() {
        use std::time::{Duration, Instant};
        let room = Room::new("opener");
        let openers = SystemOpeners {
            file: Some(room.0.join("settings.json")),
            places: Places::here,
        };
        let files = [room.0.join("a b.txt"), room.0.join("c.txt")];
        let line = "mkdir";
        assert_eq!(openers.open_with(line, &files), Ok(vec![line.into()]));
        assert_eq!(
            openers.open_with("true -x", &files),
            Ok(vec!["true -x".into(), line.into()])
        );
        let more = [room.0.join("d"), room.0.join("e")];
        assert_eq!(openers.edit("mkdir -p", &more), Ok(()));
        let since = Instant::now();
        while !files.iter().chain(&more).all(|path| path.is_dir()) {
            assert!(since.elapsed() < Duration::from_secs(20), "it got no files");
            thread::sleep(Duration::from_millis(5));
        }
        let kept = Settings::load_from(&room.0.join("settings.json"));
        assert_eq!(kept.open_with, ["true -x", line]);
        let unkept = SystemOpeners {
            file: None,
            places: Places::here,
        };
        assert_eq!(unkept.open_with("true", &files), Ok(vec!["true".into()]));
    }
}
