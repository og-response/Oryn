//! The programs that show how two files differ: where they are, and how they start.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use oryn_words::{later, tr, translated};
use serde::{Deserialize, Serialize};

use crate::tools::launch::{split_command, Os};

/// What opens two files that differ.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Comparer {
    /// The first program that Oryn finds.
    #[default]
    Automatic,
    /// The program that Oryn finds under this name.
    Program(String),
    /// A command of the user. The two files come at its end.
    Command(String),
}

/// A program as it is on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub path: PathBuf,
    /// What stands before the two files.
    pub args: Vec<String>,
}

struct Known {
    name: &'static str,
    args: &'static [&'static str],
    /// Where it is in one of [`Places::apps`].
    apps: &'static [&'static str],
    /// Where it is in one of [`Places::path`].
    commands: &'static [&'static str],
}

const fn known(
    name: &'static str,
    args: &'static [&'static str],
    apps: &'static [&'static str],
    commands: &'static [&'static str],
) -> Known {
    Known {
        name,
        args,
        apps,
        commands,
    }
}

const MAC: &[Known] = &[
    known("Meld", &[], &["Meld.app/Contents/MacOS/Meld"], &["meld"]),
    known(
        "KDiff3",
        &[],
        &["kdiff3.app/Contents/MacOS/kdiff3"],
        &["kdiff3"],
    ),
    known(
        "Beyond Compare",
        &[],
        &["Beyond Compare.app/Contents/MacOS/bcomp"],
        &["bcomp"],
    ),
    known(
        "VS Code",
        &["--diff"],
        &["Visual Studio Code.app/Contents/Resources/app/bin/code"],
        &["code"],
    ),
    // `/usr/bin/opendiff` is there without Xcode too, and then only offers to install it.
    known("FileMerge", &[], &["usr/bin/opendiff"], &[]),
];

const WINDOWS: &[Known] = &[
    known("Meld", &[], &["Meld/Meld.exe"], &["Meld.exe"]),
    known(
        "KDiff3",
        &[],
        &["KDiff3/kdiff3.exe", "KDiff3/bin/kdiff3.exe"],
        &["kdiff3.exe"],
    ),
    known(
        "Beyond Compare",
        &[],
        &[
            "Beyond Compare 5/BCompare.exe",
            "Beyond Compare 4/BCompare.exe",
        ],
        &["BCompare.exe"],
    ),
    known(
        "VS Code",
        &["--diff"],
        &["Microsoft VS Code/Code.exe"],
        &["code.cmd"],
    ),
];

const LINUX: &[Known] = &[
    known("Meld", &[], &[], &["meld"]),
    known("KDiff3", &[], &[], &["kdiff3"]),
    known("Beyond Compare", &[], &[], &["bcompare"]),
    known("VS Code", &["--diff"], &[], &["code"]),
];

const NO_SCRIPT: &str = later!("Oryn starts no .cmd or .bat file. Enter the .exe that it is for.");

/// Where to look for programs.
pub struct Places {
    pub os: Os,
    /// The folders that hold applications.
    pub apps: Vec<PathBuf>,
    /// The folders that hold commands.
    pub path: Vec<PathBuf>,
}

impl Places {
    /// The places of this computer. On a Mac it asks where Xcode is, which takes a moment.
    pub fn here() -> Places {
        Places::told(Os::current(), |name| env::var_os(name))
    }

    /// The places that the variables of the environment tell.
    fn told(os: Os, value: impl Fn(&str) -> Option<OsString>) -> Places {
        let folder = |name| value(name).map(PathBuf::from);
        let apps = match os {
            Os::Mac => vec![
                Some("/Applications".into()),
                folder("HOME").map(|home| home.join("Applications")),
                xcode(),
            ],
            Os::Windows => vec![
                folder("ProgramFiles"),
                folder("ProgramW6432"),
                folder("ProgramFiles(x86)"),
                folder("LOCALAPPDATA").map(|local| local.join("Programs")),
            ],
            Os::Linux => Vec::new(),
        };
        let mut apps: Vec<PathBuf> = apps.into_iter().flatten().collect();
        let path = value("PATH").unwrap_or_default();
        let mut path: Vec<PathBuf> = env::split_paths(&path).collect();
        if os == Os::Mac {
            // An app that the Finder starts does not get these.
            path.extend(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]);
        }
        // What a folder that is only open has in it must not start.
        for folders in [&mut apps, &mut path] {
            folders.retain(|folder| folder.is_absolute());
        }
        Places { os, apps, path }
    }

    /// The known programs that are on this computer.
    pub fn programs(&self) -> Vec<Program> {
        let known = match self.os {
            Os::Mac => MAC,
            Os::Windows => WINDOWS,
            Os::Linux => LINUX,
        };
        let found = |known: &Known| {
            let app = first(&self.apps, known.apps);
            let command = || paths(&self.path, known.commands).find_map(behind);
            Some(Program {
                name: known.name.into(),
                path: app.or_else(command)?,
                args: known.args.iter().map(|arg| arg.to_string()).collect(),
            })
        };
        known.iter().filter_map(found).collect()
    }

    /// The program of a command that the user typed.
    pub fn command(&self, line: &str) -> Result<Program, String> {
        let mut args = check_command(line)?;
        let name = args.remove(0);
        let find = |ending: &str| {
            let file = format!("{name}{ending}");
            if Path::new(&file).components().count() > 1 {
                Some(PathBuf::from(file)).filter(|path| path.is_absolute() && starts(path))
            } else {
                first(&self.path, &[&file])
            }
        };
        // `code` alone may be a shell script there, which Windows cannot start.
        let bare = self.os == Os::Windows && !name.to_lowercase().ends_with(".exe");
        let script = || find(".cmd").or_else(|| find(".bat")).is_some();
        match find(if bare { ".exe" } else { "" }) {
            Some(path) => Ok(Program { name, path, args }),
            None if bare && script() => Err(translated(NO_SCRIPT).into()),
            None => Err(tr!("There is no program {name}", name = name)),
        }
    }
}

/// The words of a command that can compare files, or why it cannot.
pub fn check_command(line: &str) -> Result<Vec<String>, String> {
    let words = split_command(line)?;
    let program = words[0].trim_end_matches(['.', ' ']).to_lowercase();
    if program.ends_with(".cmd") || program.ends_with(".bat") {
        // Windows would read the names of the files as commands.
        return Err(translated(NO_SCRIPT).into());
    }
    Ok(words)
}

impl Program {
    /// Opens the two files, whose paths are absolute, so that none is taken for an option. The
    /// program goes on when Oryn quits.
    pub fn start(&self, left: &Path, right: &Path) -> io::Result<()> {
        let mut child = self.open(&[left, right])?;
        // Unix keeps a program that has ended until somebody waits for it.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// The same for any number of files.
    pub fn open(&self, files: &[impl AsRef<OsStr>]) -> io::Result<Child> {
        let mut command = Command::new(&self.path);
        command
            .args(&self.args)
            .args(files)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Ctrl+C in the terminal that started Oryn does not end it.
            command.process_group(0);
        }
        command.spawn()
    }
}

/// The folder of Xcode. The Command Line Tools have one too, without FileMerge in it.
fn xcode() -> Option<PathBuf> {
    let asked = Command::new("/usr/bin/xcode-select").arg("-p").output();
    let folder = String::from_utf8(asked.ok()?.stdout).ok()?;
    Some(PathBuf::from(folder.trim_end())).filter(|folder| folder.is_absolute())
}

/// The first of `names` that is a program in one of the folders.
fn first(folders: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    paths(folders, names).find(|path| starts(path))
}

fn paths<'a>(folders: &'a [PathBuf], names: &'a [&str]) -> impl Iterator<Item = PathBuf> + 'a {
    names
        .iter()
        .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
}

/// The program that a command in `PATH` starts. `code.cmd` is a script, which would read the names
/// of the files as commands. VS Code has its program beside the folder of that.
fn behind(command: PathBuf) -> Option<PathBuf> {
    if !starts(&command) {
        return None;
    }
    let program = if command.ends_with("code.cmd") {
        command.parent()?.parent()?.join("Code.exe")
    } else {
        command
    };
    starts(&program).then_some(program)
}

/// Whether the file is a program.
fn starts(path: &Path) -> bool {
    let Ok(facts) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    let runs = std::os::unix::fs::PermissionsExt::mode(&facts.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runs = true;
    facts.is_file() && runs
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn put(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn places(os: Os, room: &Path) -> Places {
        Places {
            os,
            apps: vec![room.join("apps"), room.join("more")],
            path: vec![room.join("bin"), room.join("late")],
        }
    }

    fn names(places: &Places) -> Vec<String> {
        places.programs().into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn programs_are_found_where_each_system_has_them() {
        for (os, files, right) in [
            (
                Os::Mac,
                &[
                    "more/Meld.app/Contents/MacOS/Meld",
                    "apps/kdiff3.app/Contents/MacOS/kdiff3",
                    "late/bcomp",
                    "apps/Visual Studio Code.app/Contents/Resources/app/bin/code",
                    "more/usr/bin/opendiff",
                ][..],
                &["Meld", "KDiff3", "Beyond Compare", "VS Code", "FileMerge"][..],
            ),
            (
                Os::Windows,
                &[
                    "apps/Meld/Meld.exe",
                    "apps/KDiff3/bin/kdiff3.exe",
                    "apps/Beyond Compare 4/BCompare.exe",
                    "bin/code.cmd",
                    "Code.exe",
                ],
                &["Meld", "KDiff3", "Beyond Compare", "VS Code"],
            ),
            (
                Os::Linux,
                &["bin/meld", "bin/kdiff3", "late/bcompare", "late/code"],
                &["Meld", "KDiff3", "Beyond Compare", "VS Code"],
            ),
        ] {
            let room = tempfile::tempdir().unwrap();
            let places = places(os, room.path());
            assert!(names(&places).is_empty(), "{os:?}");
            for (count, file) in files.iter().enumerate() {
                assert!(names(&places).len() <= count);
                put(&room.path().join(file));
            }
            assert_eq!(names(&places), right, "{os:?}");
            let programs = places.programs();
            let code = programs.iter().find(|p| p.name == "VS Code").unwrap();
            assert_eq!(code.args, ["--diff"]);
            assert_ne!(code.path.extension(), Some("cmd".as_ref()));
        }
    }

    #[test]
    fn a_code_exe_counts_only_beside_the_folder_of_its_command() {
        let room = tempfile::tempdir().unwrap();
        let at = |file: &str| room.path().join(file);
        let mut places = places(Os::Windows, room.path());
        places.path = vec![at("downloads/tools"), at("npm/bin"), at("vscode/bin")];
        // A folder of PATH stands in the one with the downloads.
        put(&at("downloads/tools/adb.exe"));
        put(&at("downloads/Code.exe"));
        // Another tool may have a command with this name.
        put(&at("npm/bin/code.cmd"));
        assert!(names(&places).is_empty());
        put(&at("vscode/bin/code.cmd"));
        put(&at("vscode/Code.exe"));
        assert_eq!(places.programs()[0].path, at("vscode/Code.exe"));
    }

    #[test]
    fn the_stub_of_opendiff_is_not_filemerge() {
        let room = tempfile::tempdir().unwrap();
        put(&room.path().join("bin/opendiff"));
        assert!(names(&places(Os::Mac, room.path())).is_empty());
    }

    #[test]
    fn a_folder_and_a_file_that_does_not_run_are_no_programs() {
        let room = tempfile::tempdir().unwrap();
        fs::create_dir_all(room.path().join("bin/meld")).unwrap();
        #[cfg(unix)]
        fs::write(room.path().join("bin/kdiff3"), "").unwrap();
        assert!(names(&places(Os::Linux, room.path())).is_empty());
    }

    #[test]
    fn a_command_is_split_and_found_in_the_path() {
        let room = tempfile::tempdir().unwrap();
        let places = places(Os::current(), room.path());
        let missing = places.command("mydiff").unwrap_err();
        assert_eq!(missing, "There is no program mydiff");
        let file = format!("late/mydiff{}", env::consts::EXE_SUFFIX);
        let file = room.path().join(file);
        put(&file);
        let found = places.command("mydiff -x 'a b'").unwrap();
        assert_eq!(found.path, file);
        assert_eq!(found.args, ["-x", "a b"]);
        let whole = places.command(&format!("\"{}\" -x", file.display()));
        assert_eq!(whole.unwrap().path, file);
        assert!(places.command("late/mydiff").is_err(), "where would it be?");
    }

    #[test]
    fn a_command_on_windows_may_leave_out_its_ending() {
        let room = tempfile::tempdir().unwrap();
        let places = places(Os::Windows, room.path());
        let whole = format!("'{}'", room.path().join("bin/code").display());
        // Beside each other, as VS Code has them.
        put(&room.path().join("bin/code"));
        for line in ["code", &whole] {
            let why = places.command(line).unwrap_err();
            assert!(why.starts_with("There is no program "), "{why}");
        }
        put(&room.path().join("bin/code.cmd"));
        for line in ["code --diff", &whole] {
            assert_eq!(places.command(line).unwrap_err(), NO_SCRIPT);
        }
        let program = room.path().join("late/code.exe");
        put(&program);
        for line in ["code --diff", "code.exe --diff"] {
            assert_eq!(places.command(line).unwrap().path, program);
        }
        let program = room.path().join("bin/code.exe");
        put(&program);
        assert_eq!(places.command(&whole).unwrap().path, program);
        // The case of the ending does not matter there.
        put(&room.path().join("bin/Other.EXE"));
        assert!(places.command("Other.EXE").is_ok());
    }

    #[test]
    fn a_command_that_cannot_be_is_told() {
        assert_eq!(check_command(" ").unwrap_err(), "Enter a command.");
        assert_eq!(
            check_command("\"meld").unwrap_err(),
            "Missing closing quote."
        );
        for script in ["code.cmd --diff", r#""C:\a b\x.BAT""#, "'x.bat. '"] {
            assert!(check_command(script).unwrap_err().contains(".exe"));
        }
        assert!(check_command("mycmd").is_ok());
    }

    #[test]
    fn the_places_of_this_computer_are_whole_paths() {
        let places = Places::here();
        assert!(places.apps.iter().all(|folder| folder.is_absolute()));
        assert!(places.path.iter().all(|folder| folder.is_absolute()));
        for program in places.programs() {
            assert!(starts(&program.path), "{program:?}");
        }
        if cfg!(target_os = "macos") {
            assert!(places.path.contains(&"/opt/homebrew/bin".into()));
        }
    }

    #[test]
    fn a_folder_that_is_no_whole_path_is_left_out() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            for value in ["", ".", "home"] {
                let places = Places::told(os, |_| Some(value.into()));
                for folder in places.apps.iter().chain(&places.path) {
                    assert!(folder.is_absolute(), "{os:?} {value:?} {folder:?}");
                }
            }
        }
    }

    /// A script that writes its arguments into `out`, with a line after each, and then waits until
    /// there is a file `go`, or no script.
    #[cfg(unix)]
    fn script(room: &Path, writes: &str) -> Program {
        let text = format!(
            "out=$1; go=$2; shift 2\nprintf '%s\\n--\\n' {writes} > \"$out.new\"\n\
             mv \"$out.new\" \"$out\"\nwhile [ ! -e \"$go\" ] && [ -e \"$0\" ]; do sleep 0.01; done\n"
        );
        fs::write(room.join("script"), text).unwrap();
        let args = ["script", "out", "go"].map(|name| room.join(name));
        let args = args.iter().map(|path| path.to_str().unwrap().to_string());
        Program {
            name: "script".into(),
            path: "/bin/sh".into(),
            args: args.chain(["--diff".into()]).collect(),
        }
    }

    #[cfg(unix)]
    fn wait_for<T>(mut found: impl FnMut() -> Option<T>) -> T {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if let Some(found) = found() {
                return found;
            }
            assert!(std::time::Instant::now() < end, "it does not come");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_gets_the_names_as_they_are_and_nobody_waits_for_it() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let room = tempfile::tempdir().unwrap();
        let program = script(room.path(), "\"$@\"");
        let left = room.path().join("-a \"b\" 'c' $(touch x); d\ne");
        let right = room.path().join(OsStr::from_bytes(b"\xff *.txt"));
        program.start(&left, &right).unwrap();
        // It still runs, as there is no `go`.
        let got = wait_for(|| fs::read(room.path().join("out")).ok());
        let mut wanted = b"--diff\n--\n".to_vec();
        for path in [&left, &right] {
            wanted.extend(path.as_os_str().as_bytes());
            wanted.extend(b"\n--\n");
        }
        assert_eq!(got, wanted);
        fs::write(room.path().join("go"), "").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_program_has_a_group_of_its_own_and_leaves_nothing_when_it_ends() {
        let room = tempfile::tempdir().unwrap();
        let program = script(room.path(), "$$ $(ps -o pgid= -p $$)");
        program.start("/a".as_ref(), "/b".as_ref()).unwrap();
        let got = wait_for(|| fs::read_to_string(room.path().join("out")).ok());
        let mut numbers = got.lines().filter(|line| *line != "--").map(str::trim);
        let pid = numbers.next().unwrap();
        assert_eq!(numbers.next(), Some(pid));
        fs::write(room.path().join("go"), "").unwrap();
        // `ps` shows one that nobody has waited for as well.
        wait_for(|| {
            let shown = Command::new("ps").args(["-p", pid]).output().unwrap();
            (!shown.status.success()).then_some(())
        });
    }

    #[test]
    fn a_program_that_does_not_start_says_why() {
        let room = tempfile::tempdir().unwrap();
        let gone = Program {
            name: "gone".into(),
            path: room.path().join("gone"),
            args: Vec::new(),
        };
        let started = gone.start("/a".as_ref(), "/b".as_ref());
        assert_eq!(started.unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
