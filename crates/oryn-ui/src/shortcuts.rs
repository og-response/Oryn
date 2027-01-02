use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use organza::Key;
use oryn_words::tr;

use crate::commands::{COMMANDS, Command};
use crate::message::Message;
use crate::system::MAC;

pub type Shortcuts = BTreeMap<String, Vec<String>>;

const OF_COMMANDS: &str = "oryn::";
const OF_PROGRAMS: &str = "run:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Command(&'static str),
    Program(String),
}

impl Action {
    pub fn saved(&self) -> String {
        match self {
            Action::Command(id) => format!("{OF_COMMANDS}{id}"),
            Action::Program(name) => format!("{OF_PROGRAMS}{name}"),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Action::Command(id) => command(id).map_or(*id, Command::name).to_string(),
            Action::Program(name) => name.clone(),
        }
    }

    fn read(saved: &str) -> Option<Action> {
        if let Some(name) = saved.strip_prefix(OF_PROGRAMS) {
            return Some(Action::Program(name.into()));
        }
        let id = saved.strip_prefix(OF_COMMANDS)?;
        command(id).map(|command| Action::Command(command.id))
    }

    fn of(message: &Message) -> Option<Action> {
        if let Message::Run(name) = message {
            return Some(Action::Program(name.clone()));
        }
        let mut commands = COMMANDS.iter();
        let command = commands.find(|command| (command.message)() == *message)?;
        Some(Action::Command(command.id))
    }

    fn message(&self) -> Option<Message> {
        match self {
            Action::Command(id) => command(id).map(|command| (command.message)()),
            Action::Program(name) => Some(Message::Run(name.clone())),
        }
    }

    fn usual(&self) -> Vec<Key> {
        let keys = match self {
            Action::Command(id) => command(id).map_or(&[][..], |command| command.keys),
            Action::Program(_) => &[],
        };
        keys.iter().filter_map(|key| key.parse().ok()).collect()
    }
}

fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.id == id)
}

#[derive(Clone, Default)]
pub(crate) struct Keymap(Rc<RefCell<Bound>>);

struct Bound {
    saved: Shortcuts,
    keys: Vec<(Action, Vec<Key>)>,
}

impl Default for Bound {
    fn default() -> Bound {
        Bound::new(Shortcuts::new())
    }
}

impl Bound {
    fn new(saved: Shortcuts) -> Bound {
        let own = saved.iter().filter_map(|(name, keys)| {
            let keys = keys.iter().filter_map(|key| read(key, MAC));
            Some((Action::read(name)?, keys.collect()))
        });
        let mut keys: Vec<(Action, Vec<Key>)> = own.collect();
        let chosen = keys.len();
        for command in COMMANDS {
            let action = Action::Command(command.id);
            if keys[..chosen].iter().any(|(own, _)| *own == action) {
                continue;
            }
            let mut usual = action.usual();
            usual.retain(|key| owner(&keys[..chosen], key).is_none());
            keys.push((action, usual));
        }
        Bound { saved, keys }
    }
}

fn owner<'a>(keys: &'a [(Action, Vec<Key>)], key: &Key) -> Option<&'a Action> {
    let mut actions = keys.iter();
    let found = actions.find(|(_, keys)| keys.iter().any(|own| own.is_press_of(key)));
    found.map(|(action, _)| action)
}

impl Keymap {
    pub fn set(&self, saved: Shortcuts) -> bool {
        let changes = self.0.borrow().saved != saved;
        if changes {
            *self.0.borrow_mut() = Bound::new(saved);
        }
        changes
    }

    pub fn owner(&self, key: &Key) -> Option<Action> {
        let bound = self.0.borrow();
        owner(&bound.keys, key).cloned()
    }

    pub fn message(&self, key: &Key) -> Option<Message> {
        let plain = || owner(&self.0.borrow().keys, &unshifted(key)?).cloned();
        self.owner(key).or_else(plain)?.message()
    }

    pub fn keys(&self, action: &Action) -> Vec<Key> {
        let bound = self.0.borrow();
        let mut actions = bound.keys.iter();
        let found = actions.find(|(own, _)| own == action);
        found.map(|(_, keys)| keys.clone()).unwrap_or_default()
    }

    pub fn is_changed(&self, action: &Action) -> bool {
        self.0.borrow().saved.contains_key(&action.saved())
    }

    pub fn has_changes(&self) -> bool {
        !self.reset_all().is_empty()
    }

    pub fn reset(&self, action: &Action) -> Vec<ShortcutChange> {
        let mut changes = vec![(action.saved(), None)];
        for key in action.usual() {
            let owner = self.owner(&key).filter(|owner| owner != action);
            if let Some(owner) = owner {
                let mut keys = self.keys(&owner);
                keys.retain(|own| !own.is_press_of(&key));
                changes.push(change(&owner, &keys));
            }
        }
        changes
    }

    pub fn reset_all(&self) -> Vec<ShortcutChange> {
        let bound = self.0.borrow();
        let known = bound
            .saved
            .keys()
            .filter(|name| Action::read(name).is_some());
        known.map(|name| (name.clone(), None)).collect()
    }

    pub fn of(&self, message: &Message) -> Option<Key> {
        self.keys(&Action::of(message)?).into_iter().next()
    }

    pub fn label(&self, message: &Message) -> String {
        self.of(message).map_or(String::new(), |key| key.label())
    }

    pub fn give(&self, action: &Action, key: &Key) -> Vec<ShortcutChange> {
        let mut changes = Vec::new();
        if let Some(before) = self.owner(key).filter(|owner| owner != action) {
            let mut keys = self.keys(&before);
            keys.retain(|own| !own.is_press_of(key));
            changes.push(change(&before, &keys));
        }
        changes.push(change(action, std::slice::from_ref(key)));
        changes
    }
}

pub type ShortcutChange = (String, Option<Vec<String>>);

pub(crate) fn change(action: &Action, keys: &[Key]) -> ShortcutChange {
    let same = keys == action.usual();
    let keys = keys.iter().map(|key| write(key, MAC)).collect();
    (action.saved(), (!same).then_some(keys))
}

pub(crate) fn refusal(key: &Key) -> Option<&'static str> {
    let held = key.command || key.option || key.control;
    let plain = key.name.chars().count() == 1 || matches!(&key.name[..], "space" | "tab" | "enter");
    let moves = matches!(
        &key.name[..],
        "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
    );
    let quits = key.name == "q" && key.command && !key.shift && !key.option && !key.control;
    match (held, plain, moves) {
        _ if quits => Some(tr!("This key quits Oryn")),
        _ if write(key, MAC).parse::<Key>().is_err() => Some(tr!("Oryn cannot use this key")),
        (false, true, _) if MAC => Some(tr!("Hold Command, Option or Control with it")),
        (false, true, _) => Some(tr!("Hold Ctrl or Alt with it")),
        (false, _, true) => Some(tr!("This key moves the cursor")),
        _ => None,
    }
}

fn unshifted(key: &Key) -> Option<Key> {
    let dot = MAC && key.command && key.shift && matches!(&key.name[..], ">" | ":");
    dot.then(|| Key {
        name: ".".into(),
        ..key.clone()
    })
}

fn read(saved: &str, mac: bool) -> Option<Key> {
    let mut key: Key = saved.parse().ok()?;
    if !mac {
        if key.command {
            return None;
        }
        key.command = std::mem::take(&mut key.control);
    }
    Some(key)
}

fn write(key: &Key, mac: bool) -> String {
    let (control, command) = match mac {
        true => (key.control, key.command),
        false => (key.control || key.command, false),
    };
    let mut saved = String::new();
    for (held, name) in [
        (control, "ctrl-"),
        (key.option, "alt-"),
        (command, "cmd-"),
        (key.shift, "shift-"),
    ] {
        if held {
            saved += name;
        }
    }
    saved + &key.name.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Mode;

    fn key(name: &str) -> Key {
        name.parse().expect("a key")
    }

    fn keymap(saved: &[(&str, &[&str])]) -> Keymap {
        let keys = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect();
        let saved = saved
            .iter()
            .map(|(name, own)| (name.to_string(), keys(own)));
        let keymap = Keymap::default();
        assert!(keymap.set(saved.collect()));
        keymap
    }

    #[test]
    fn keys_are_saved_as_the_old_window_did_on_each_system() {
        for (saved, name, mac) in [
            ("ctrl-alt-shift-n", "cmd-alt-shift-n", false),
            ("ctrl--", "cmd--", false),
            ("f12", "f12", false),
            ("ctrl-alt-cmd-shift-n", "ctrl-alt-cmd-shift-n", true),
            ("cmd-pagedown", "cmd-pagedown", true),
        ] {
            assert_eq!(read(saved, mac), Some(key(name)));
            assert_eq!(write(&key(name), mac), saved);
        }
        assert_eq!(read("cmd-x", false), None, "the Windows key");
        assert_eq!(read("ctrl-k ctrl-s", false), None);
        assert_eq!(read("printscreen", true), None);
    }

    #[test]
    fn a_saved_key_takes_the_place_of_the_usual_ones() {
        let keys = keymap(&[
            ("oryn::RenameItem", &["f12"]),
            ("oryn::NewTab", &[]),
            ("oryn::OfAnotherVersion", &["f3"]),
            ("run:Zip", &["f7", "no key"]),
        ]);
        assert_eq!(keys.message(&key("f12")), Some(Message::Rename));
        assert_eq!(keys.message(&key("f2")), None);
        assert_eq!(keys.message(&key("cmd-t")), None);
        assert_eq!(keys.label(&Message::NewTab), "");
        assert_eq!(keys.message(&key("f3")), Some(Message::QuickView));
        assert_eq!(keys.message(&key("f7")), Some(Message::Run("Zip".into())));
        assert_eq!(keys.label(&Message::Run("Zip".into())), "F7");
        let folder = keys.keys(&Action::Command("NewFolder"));
        assert_eq!(folder, [key("cmd-shift-n")], "F7 is taken");
        assert_eq!(keys.message(&key("cmd-1")), Some(Message::Show(Mode::List)));
    }

    #[test]
    fn a_key_that_is_given_away_leaves_the_other_command_its_other_keys() {
        let keys = keymap(&[("oryn::RenameItem", &["f12"])]);
        let rename = Action::Command("RenameItem");
        assert!(keys.is_changed(&rename) && keys.has_changes());
        assert_eq!(
            keys.give(&rename, &key("f3")),
            [
                change(&Action::Command("QuickLook"), &[key("cmd-y")]),
                ("oryn::RenameItem".into(), Some(vec!["f3".into()])),
            ]
        );
        let usual = [("oryn::RenameItem".into(), None)];
        assert_eq!(keys.give(&rename, &key("f2")), usual, "as at first");
        assert!(!keys.set(keys.0.borrow().saved.clone()), "nothing is new");
    }
}
