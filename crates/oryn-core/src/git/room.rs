use std::fs;
use std::path::PathBuf;
use std::process::Command;

use super::program::{freed, program};

pub(super) struct Room {
    pub folder: tempfile::TempDir,
}

impl Room {
    pub fn empty() -> Room {
        Room {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    pub fn new() -> Room {
        let room = Room::empty();
        room.git(&["init", "-q", "-b", "main", "."]);
        for (name, value) in [
            ("user.name", "A"),
            ("user.email", "a@example.com"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            room.git(&["config", name, value]);
        }
        room
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub fn git(&self, args: &[&str]) {
        self.git_in("", args);
    }

    pub fn git_in(&self, folder: &str, args: &[&str]) {
        let mut command = Command::new(program().expect("the tests need Git"));
        freed(&mut command)
            .current_dir(self.path(folder))
            .args(args);
        let done = command.output().unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }

    pub fn put(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "all"]);
    }
}
