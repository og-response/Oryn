//! Oryn in the Explorer of Windows: "Open in Oryn" in the menu of folders and drives, and Oryn
//! as the program that opens them. Both are chosen by the user, kept in the keys of that user
//! only, and can be taken back.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod user;
#[cfg(windows)]
pub use user::CurrentUser;

const VERB: &str = "Oryn";
/// Where Oryn notes what the user chose and what was there before.
const NOTES: &str = r"Software\Oryn\Explorer";
const MENU: &str = "Menu";
const DEFAULT: &str = "Default";

/// The kinds of places whose menu gets the entry. The background of a folder has no default.
const CLASSES: [Class; 3] = [
    Class {
        key: r"Software\Classes\Directory",
        opens: Some("BeforeFolders"),
    },
    Class {
        key: r"Software\Classes\Drive",
        opens: Some("BeforeDrives"),
    },
    Class {
        key: r"Software\Classes\Directory\Background",
        opens: None,
    },
];

struct Class {
    key: &'static str,
    /// Under which name the default of before is noted.
    opens: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub text: String,
    /// Whether variables such as `%SystemRoot%` in it are filled in.
    pub expands: bool,
}

impl Value {
    fn plain(text: impl Into<String>) -> Value {
        Value {
            text: text.into(),
            expands: false,
        }
    }
}

/// The keys of one user. The name `""` is the default value of a key.
pub trait Registry {
    fn read(&self, key: &str, name: &str) -> io::Result<Option<Value>>;

    /// Makes the key when it is not there.
    fn write(&self, key: &str, name: &str, value: &Value) -> io::Result<()>;

    fn delete_value(&self, key: &str, name: &str) -> io::Result<()>;

    /// Deletes the key with all that is in it.
    fn delete_tree(&self, key: &str) -> io::Result<()>;

    /// Deletes the key only when it has no values and no keys.
    fn delete_if_empty(&self, key: &str) -> io::Result<()>;

    /// Tells the system that what opens folders may have changed.
    fn changed(&self) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    /// "Open in Oryn" is in the menu of folders and drives.
    pub menu: bool,
    /// Oryn opens folders and drives.
    pub opens: bool,
}

/// What the program is asked to do without opening a window, as the installer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    AddMenu,
    OpenFolders,
    Remove,
}

pub const FLAG: &str = "--oryn-explorer";

impl Request {
    /// The request in the arguments after the name of the program. `Some(None)` is one that
    /// is not known.
    pub fn of(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<Option<Request>> {
        let mut args = args.into_iter();
        if args.next()? != FLAG {
            return None;
        }
        Some(args.next().and_then(|what| match what.to_str()? {
            "menu" => Some(Request::AddMenu),
            "open-folders" => Some(Request::OpenFolders),
            "remove" => Some(Request::Remove),
            _ => None,
        }))
    }
}

/// The folder that was given to the program. Windows reads the quote of `"D:\"` as part of
/// the path, so a quote at the end, which no path can have, stands for the backslash.
pub fn folder_argument(argument: std::ffi::OsString) -> PathBuf {
    let cut = argument.to_str().and_then(|text| text.strip_suffix('"'));
    match cut {
        Some(cut) if cfg!(windows) => PathBuf::from(format!(r"{cut}\")),
        _ => PathBuf::from(argument),
    }
}

pub struct Explorer<R> {
    registry: R,
    program: PathBuf,
    label: String,
}

impl<R: Registry> Explorer<R> {
    /// `program` is what gets the folder, and `label` the words in the menu.
    pub fn new(registry: R, program: PathBuf, label: impl Into<String>) -> Explorer<R> {
        Explorer {
            registry,
            program,
            label: label.into(),
        }
    }

    /// What is in place for this copy of the program. What another copy has put there, or
    /// what another program has taken over, counts as not chosen.
    pub fn state(&self) -> io::Result<Chosen> {
        let noted = self.noted()?;
        let command = self.command()?;
        let mut menu = noted.menu;
        let mut opens = noted.opens;
        for class in &CLASSES {
            let kept = self.registry.read(&command_key(class), "")?;
            let ours = kept.is_some_and(|kept| kept.text == command);
            menu &= ours;
            if class.opens.is_some() {
                opens &= ours && self.is_default(class)?;
            }
        }
        Ok(Chosen { menu, opens })
    }

    /// Leaves what opens folders as it is.
    pub fn set_menu(&self, on: bool) -> io::Result<()> {
        self.put(on, None)
    }

    pub fn set_opens(&self, on: bool) -> io::Result<()> {
        self.put(self.noted()?.menu, Some(on))
    }

    /// Takes back all that was chosen. What another copy of the program has put there stays,
    /// as long as that copy is still on the disk.
    pub fn remove(&self) -> io::Result<()> {
        if self.another_copy_has_it()? {
            return Ok(());
        }
        self.put(false, Some(false))
    }

    fn another_copy_has_it(&self) -> io::Result<bool> {
        let ours = self.command()?.to_lowercase();
        for class in &CLASSES {
            let Some(kept) = self.registry.read(&command_key(class), "")? else {
                continue;
            };
            let other = kept.text.to_lowercase() != ours;
            if other && program_of(&kept.text).is_some_and(Path::is_file) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Writes the words of the menu and the place of the program again, when there is
    /// something of it.
    pub fn renew(&self) -> io::Result<()> {
        if self.state()? == Chosen::default() {
            return Ok(());
        }
        self.put(self.noted()?.menu, None)
    }

    pub fn apply(&self, request: Request) -> io::Result<()> {
        match request {
            Request::AddMenu => self.set_menu(true),
            Request::OpenFolders => self.set_opens(true),
            Request::Remove => self.remove(),
        }
    }

    fn noted(&self) -> io::Result<Chosen> {
        let on = |name| -> io::Result<bool> { Ok(self.registry.read(NOTES, name)?.is_some()) };
        Ok(Chosen {
            menu: on(MENU)?,
            opens: on(DEFAULT)?,
        })
    }

    fn command(&self) -> io::Result<String> {
        let program = quoted(&self.program)?;
        Ok(format!(r#"{program} "%V""#))
    }

    /// `opens` is None when the choice of what opens folders is not to be touched, so that
    /// a program that has taken it over keeps it.
    fn put(&self, menu: bool, opens: Option<bool>) -> io::Result<()> {
        let command = self.command()?;
        let program = quoted(&self.program)?;
        let noted = self.noted()?;
        // The note comes first, so that what is half done can still be taken back.
        self.note(MENU, menu || noted.menu)?;
        self.note(DEFAULT, opens == Some(true) || noted.opens)?;
        for class in &CLASSES {
            let opened = match opens {
                _ if class.opens.is_none() => false,
                Some(on) => on,
                None => noted.opens && self.is_default(class)?,
            };
            let needed = menu || opened;
            if needed {
                let verb = verb_key(class);
                self.registry
                    .write(&verb, "", &Value::plain(&*self.label))?;
                let icon = Value::plain(format!("{program},0"));
                self.registry.write(&verb, "Icon", &icon)?;
                // Else the program would run inside the folder, which then could not be
                // deleted, nor its disk ejected.
                let empty = Value::plain("");
                self.registry.write(&verb, "NoWorkingDirectory", &empty)?;
                let value = Value::plain(&*command);
                self.registry.write(&command_key(class), "", &value)?;
            }
            match (class.opens, opens) {
                (Some(before), Some(true)) => self.take_over(class, before)?,
                (Some(before), Some(false)) => self.give_back(class, before)?,
                _ => {}
            }
            if !needed {
                self.registry.delete_tree(&verb_key(class))?;
                self.registry.delete_if_empty(&shell_key(class))?;
                self.registry.delete_if_empty(class.key)?;
            }
        }
        // The background of a folder is inside the key of folders.
        self.registry.delete_if_empty(CLASSES[0].key)?;
        self.note(MENU, menu)?;
        self.note(DEFAULT, opens.unwrap_or(noted.opens))?;
        self.registry.delete_if_empty(NOTES)?;
        self.registry.changed();
        Ok(())
    }

    fn is_default(&self, class: &Class) -> io::Result<bool> {
        let now = self.registry.read(&shell_key(class), "")?;
        Ok(now.as_ref().is_some_and(is_verb))
    }

    fn note(&self, name: &str, on: bool) -> io::Result<()> {
        match on {
            true => self.registry.write(NOTES, name, &Value::plain("1")),
            false => self.registry.delete_value(NOTES, name),
        }
    }

    fn take_over(&self, class: &Class, before: &str) -> io::Result<()> {
        let shell = shell_key(class);
        // Read once, so that what is noted is what was looked at.
        match self.registry.read(&shell, "")? {
            Some(value) if is_verb(&value) => return Ok(()),
            Some(value) => self.registry.write(NOTES, before, &value)?,
            None => self.registry.delete_value(NOTES, before)?,
        }
        self.registry.write(&shell, "", &Value::plain(VERB))
    }

    /// A default that somebody else has chosen since stays.
    fn give_back(&self, class: &Class, before: &str) -> io::Result<()> {
        let shell = shell_key(class);
        if self
            .registry
            .read(&shell, "")?
            .as_ref()
            .is_some_and(is_verb)
        {
            match self.registry.read(NOTES, before)? {
                Some(value) => self.registry.write(&shell, "", &value)?,
                None => self.registry.delete_value(&shell, "")?,
            }
        }
        self.registry.delete_value(NOTES, before)
    }
}

fn is_verb(value: &Value) -> bool {
    value.text.eq_ignore_ascii_case(VERB)
}

/// The program that a command of Oryn starts, which is the part in the first quotes.
fn program_of(command: &str) -> Option<&Path> {
    let (program, _) = command.strip_prefix('"')?.split_once('"')?;
    Some(Path::new(program))
}

fn quoted(program: &Path) -> io::Result<String> {
    let text = program.to_str().filter(|text| !text.contains('"'));
    let text = text.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidFilename))?;
    Ok(format!(r#""{text}""#))
}

fn shell_key(class: &Class) -> String {
    format!(r"{}\shell", class.key)
}

fn verb_key(class: &Class) -> String {
    format!(r"{}\{VERB}", shell_key(class))
}

fn command_key(class: &Class) -> String {
    format!(r"{}\command", verb_key(class))
}

#[cfg(test)]
mod tests;
