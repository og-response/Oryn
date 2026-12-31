use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;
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
    let name = &program.name;
    let mut child = program.open(files).map_err(|why| cannot(name, &why))?;
    if program.tells_how_it_went() {
        return went(name, child.wait());
    }
    thread::spawn(move || child.wait());
    Ok(())
}

fn went(name: &str, how: io::Result<ExitStatus>) -> Result<(), String> {
    match how.map_err(|why| cannot(name, &why))?.success() {
        true => Ok(()),
        false => Err(tr!("{name} did not open. Is the name right?", name = name)),
    }
}

fn cannot(name: &str, why: &io::Error) -> String {
    plain_error(&tr!("Cannot start {name}: {why}", name = name, why = why))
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

    #[test]
    fn a_program_that_ends_badly_or_does_not_start_is_told() {
        assert_eq!(went("Zed", Ok(ExitStatus::default())), Ok(()));
        let lost = went("Zed", Err(io::Error::other("it is lost")));
        assert_eq!(lost, Err("Cannot start Zed: it is lost".into()));
        #[cfg(unix)]
        {
            let bad = std::os::unix::process::ExitStatusExt::from_raw(256);
            let why = went("Zed", Ok(bad)).expect_err("it ended badly");
            assert!(why.starts_with("Zed did not open"));
        }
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
