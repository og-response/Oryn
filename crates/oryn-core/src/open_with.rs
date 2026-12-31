use std::path::{Path, PathBuf};

use oryn_words::tr;

use crate::compare::{Places, Program};
use crate::tools::launch::Os;

const OPEN: &str = "/usr/bin/open";

impl Places {
    pub fn app(&self, line: &str) -> Result<Program, String> {
        let line = line.trim();
        if line.is_empty() {
            return Err(tr!("Enter the name of a program").into());
        }
        match self.os {
            Os::Mac => Ok(opener(line, &["-a", line])),
            Os::Windows | Os::Linux => self.command(line),
        }
    }

    pub fn editor(&self, line: &str) -> Result<Program, String> {
        let line = line.trim();
        let system = tr!("the text editor");
        match (self.os, line.is_empty()) {
            (Os::Mac, true) => Ok(opener(system, &["-t"])),
            (Os::Windows, true) => self.command("notepad.exe"),
            (Os::Linux, true) => self.command("xdg-open"),
            (Os::Mac, false) => self.command(line).or_else(|_| self.app(line)),
            (Os::Windows | Os::Linux, false) => self.command(line),
        }
        .map(|program| match line.is_empty() {
            true => Program {
                name: system.into(),
                ..program
            },
            false => program,
        })
    }
}

impl Program {
    pub fn tells_how_it_went(&self) -> bool {
        self.path == Path::new(OPEN)
    }
}

fn opener(name: &str, args: &[&str]) -> Program {
    Program {
        name: name.into(),
        path: PathBuf::from(OPEN),
        args: args.iter().map(|arg| arg.to_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn places(os: Os, folder: &Path) -> Places {
        for name in ["gimp", "gimp.exe", "notepad.exe", "xdg-open", "code"] {
            let file = folder.join(name);
            fs::write(&file, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        Places {
            os,
            apps: Vec::new(),
            path: vec![folder.into()],
        }
    }

    fn told(program: Result<Program, String>) -> (String, String, Vec<String>) {
        let program = program.unwrap();
        let file = program.path.file_name().unwrap().to_string_lossy();
        (program.name, file.into_owned(), program.args)
    }

    fn right(name: &str, file: &str, args: &[&str]) -> (String, String, Vec<String>) {
        let args = args.iter().map(|arg| arg.to_string()).collect();
        (name.into(), file.into(), args)
    }

    #[test]
    fn a_mac_opens_with_an_app_and_the_others_with_a_command() {
        let room = tempfile::tempdir().unwrap();
        let of = |os| places(os, room.path());
        let app = "Visual Studio Code";
        assert_eq!(told(of(Os::Mac).app(app)), right(app, "open", &["-a", app]));
        assert_eq!(
            told(of(Os::Linux).app(" gimp --new ")),
            right("gimp", "gimp", &["--new"])
        );
        assert_eq!(
            told(of(Os::Windows).app("gimp")),
            right("gimp", "gimp.exe", &[])
        );
        assert!(of(Os::Mac).app(app).unwrap().tells_how_it_went());
        assert!(!of(Os::Linux).app("gimp").unwrap().tells_how_it_went());
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            assert!(of(os).app(" ").is_err());
        }
        assert!(of(Os::Linux).app("missing").is_err());
        assert!(of(Os::Windows).app("tool.bat").is_err());
    }

    #[test]
    fn no_editor_is_the_one_of_the_system() {
        let room = tempfile::tempdir().unwrap();
        let name = "the text editor";
        for (os, file, args) in [
            (Os::Mac, "open", &["-t"][..]),
            (Os::Windows, "notepad.exe", &[]),
            (Os::Linux, "xdg-open", &[]),
        ] {
            let editor = places(os, room.path()).editor(" ");
            assert_eq!(told(editor), right(name, file, args));
        }
    }

    #[test]
    fn an_editor_is_a_command_and_on_a_mac_an_app_too() {
        let room = tempfile::tempdir().unwrap();
        let of = |os| places(os, room.path());
        for os in [Os::Mac, Os::Linux] {
            assert_eq!(
                told(of(os).editor("code -w")),
                right("code", "code", &["-w"])
            );
        }
        let app = "Zed Preview";
        assert_eq!(
            told(of(Os::Mac).editor(app)),
            right(app, "open", &["-a", app])
        );
        assert!(of(Os::Linux).editor(app).is_err());
    }
}
