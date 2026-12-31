use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::paths::clean_verbatim_path;

const NAME: &str = if cfg!(windows) { "git.exe" } else { "git" };
const BESIDE_PATH: &[&str] = if cfg!(target_os = "macos") {
    &["/opt/homebrew/bin", "/usr/local/bin"]
} else {
    &[]
};
const OF_ANOTHER: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

pub(super) fn program() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let path = env::var_os("PATH").unwrap_or_default();
            let beside = BESIDE_PATH.iter().map(PathBuf::from);
            find(env::split_paths(&path).chain(beside), works)
        })
        .as_deref()
}

fn find(folders: impl Iterator<Item = PathBuf>, works: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let files = folders
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(NAME));
    files.into_iter().find(|file| file.is_file() && works(file))
}

#[cfg(target_os = "macos")]
fn works(file: &Path) -> bool {
    if file != Path::new("/usr/bin/git") {
        return true;
    }
    let mut ask = Command::new("/usr/bin/xcode-select");
    ask.arg("-p")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    ask.status().is_ok_and(|status| status.success())
}

#[cfg(not(target_os = "macos"))]
fn works(_: &Path) -> bool {
    true
}

pub fn usual(folder: &Path) -> PathBuf {
    match folder.to_str() {
        Some(path) => clean_verbatim_path(path).into(),
        None => folder.into(),
    }
}

pub fn freed(command: &mut Command) -> &mut Command {
    for name in OF_ANOTHER {
        command.env_remove(name);
    }
    command
}

fn plain(program: &Path, folder: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(usual(folder))
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1");
    freed(&mut command);
    command
}

pub(super) fn acting(program: &Path, folder: &Path) -> Command {
    let mut command = plain(program, folder);
    command
        .env("GIT_EDITOR", ":")
        .env("SSH_ASKPASS_REQUIRE", "force");
    command
}

pub(super) fn quiet(program: &Path, folder: &Path) -> Command {
    let mut command = plain(program, folder);
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "safe.bareRepository=explicit"]);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_first_git_that_works_from_whole_paths_only() {
        let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let [first, second] = folders.each_ref().map(|folder| folder.path().to_path_buf());
        for folder in [&first, &second] {
            std::fs::write(folder.join(NAME), "").unwrap();
        }
        let all = || {
            [
                PathBuf::from("."),
                PathBuf::new(),
                first.clone(),
                second.clone(),
            ]
        };
        assert_eq!(find(all().into_iter(), |_| true), Some(first.join(NAME)));
        let works = |file: &Path| !file.starts_with(&first);
        assert_eq!(find(all().into_iter(), works), Some(second.join(NAME)));
        assert_eq!(find(all().into_iter(), |_| false), None);
    }
}
