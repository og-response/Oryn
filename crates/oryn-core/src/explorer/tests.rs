use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;

use super::*;

type Keys = BTreeMap<String, BTreeMap<String, Value>>;

/// Keys in memory, as Windows keeps them: a key makes those above it.
#[derive(Default)]
struct Memory(RefCell<Keys>);

impl Registry for &Memory {
    fn read(&self, key: &str, name: &str) -> io::Result<Option<Value>> {
        Ok(self.0.borrow().get(key).and_then(|k| k.get(name)).cloned())
    }

    fn write(&self, key: &str, name: &str, value: &Value) -> io::Result<()> {
        let mut keys = self.0.borrow_mut();
        for (at, _) in key.match_indices('\\') {
            keys.entry(key[..at].into()).or_default();
        }
        let values = keys.entry(key.into()).or_default();
        values.insert(name.into(), value.clone());
        Ok(())
    }

    fn delete_value(&self, key: &str, name: &str) -> io::Result<()> {
        if let Some(values) = self.0.borrow_mut().get_mut(key) {
            values.remove(name);
        }
        Ok(())
    }

    fn delete_tree(&self, key: &str) -> io::Result<()> {
        let below = format!(r"{key}\");
        let mut keys = self.0.borrow_mut();
        keys.retain(|other, _| other != key && !other.starts_with(&below));
        Ok(())
    }

    fn delete_if_empty(&self, key: &str) -> io::Result<()> {
        let below = format!(r"{key}\");
        let mut keys = self.0.borrow_mut();
        let empty = keys.get(key).is_some_and(BTreeMap::is_empty)
            && !keys.keys().any(|other| other.starts_with(&below));
        if empty {
            keys.remove(key);
        }
        Ok(())
    }
}

const PROGRAM: &str = r"C:\Apps\Oryn\Oryn.exe";

fn explorer(memory: &Memory) -> Explorer<&Memory> {
    Explorer::new(memory, PROGRAM.into(), "Open in Oryn")
}

fn text(memory: &Memory, key: &str, name: &str) -> Option<String> {
    let value = (&memory).read(key, name).expect("it reads");
    value.map(|value| value.text)
}

fn chosen(menu: bool, opens: bool) -> Chosen {
    Chosen { menu, opens }
}

/// What a user may have there already, with keys that are not of Oryn.
fn used() -> Memory {
    let memory = Memory::default();
    for (key, name, value) in [
        (r"Software\Classes\Directory\shell", "", "open"),
        (r"Software\Classes\Directory\shell\other\command", "", "x"),
        (r"Software\Classes\Drive\shell\other", "", "Other"),
    ] {
        let value = Value::plain(value);
        (&memory).write(key, name, &value).expect("it writes");
    }
    memory
}

#[test]
fn the_menu_gets_an_entry_for_folders_backgrounds_and_drives_and_loses_it_again() {
    let memory = used();
    let before = memory.0.borrow().clone();
    let explorer = explorer(&memory);
    assert_eq!(explorer.state().unwrap(), Chosen::default());
    explorer.set_menu(true).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(true, false));
    for class in ["Directory", r"Directory\Background", "Drive"] {
        let verb = format!(r"Software\Classes\{class}\shell\Oryn");
        assert_eq!(text(&memory, &verb, "").as_deref(), Some("Open in Oryn"));
        let command = format!(r"{verb}\command");
        let right = format!(r#""{PROGRAM}" "%V""#);
        assert_eq!(text(&memory, &command, ""), Some(right));
    }
    let shell = r"Software\Classes\Directory\shell";
    assert_eq!(text(&memory, shell, "").as_deref(), Some("open"));
    explorer.set_menu(false).unwrap();
    // What Oryn had to make above its own keys is gone with them.
    let mut after = memory.0.borrow().clone();
    after.retain(|key, values| !(values.is_empty() && !before.contains_key(key)));
    assert_eq!(after, before);
}

#[test]
fn folders_open_in_oryn_and_what_was_there_before_comes_back() {
    let memory = used();
    let explorer = explorer(&memory);
    let folders = r"Software\Classes\Directory\shell";
    let drives = r"Software\Classes\Drive\shell";
    explorer.set_opens(true).unwrap();
    // A second time must not take Oryn for what was there before.
    explorer.set_opens(true).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(false, true));
    assert_eq!(text(&memory, folders, "").as_deref(), Some("Oryn"));
    assert_eq!(text(&memory, drives, "").as_deref(), Some("Oryn"));
    explorer.set_opens(false).unwrap();
    assert_eq!(text(&memory, folders, "").as_deref(), Some("open"));
    assert_eq!(text(&memory, drives, ""), None);
    let verb = format!(r"{folders}\Oryn");
    assert!(!memory.0.borrow().contains_key(&verb));
    assert!(!memory.0.borrow().contains_key(NOTES));
}

#[test]
fn the_kind_of_the_value_of_before_is_kept() {
    let memory = Memory::default();
    let shell = r"Software\Classes\Drive\shell";
    let value = Value {
        text: "%x%".into(),
        expands: true,
    };
    (&memory).write(shell, "", &value).unwrap();
    let explorer = explorer(&memory);
    explorer.set_opens(true).unwrap();
    explorer.remove().unwrap();
    assert_eq!((&memory).read(shell, "").unwrap(), Some(value));
}

#[test]
fn a_default_that_another_program_took_since_stays() {
    let memory = used();
    let explorer = explorer(&memory);
    let folders = r"Software\Classes\Directory\shell";
    explorer.set_opens(true).unwrap();
    let other = Value::plain("other");
    (&memory).write(folders, "", &other).unwrap();
    assert_eq!(explorer.state().unwrap(), Chosen::default());
    // Neither the menu nor new words take it back.
    explorer.set_menu(true).unwrap();
    explorer.renew().unwrap();
    assert_eq!(text(&memory, folders, "").as_deref(), Some("other"));
    explorer.set_menu(false).unwrap();
    assert!(!memory.0.borrow().contains_key(&format!(r"{folders}\Oryn")));
    explorer.remove().unwrap();
    assert_eq!(text(&memory, folders, "").as_deref(), Some("other"));
}

#[test]
fn the_menu_and_the_default_are_taken_back_on_their_own() {
    let memory = Memory::default();
    let explorer = explorer(&memory);
    explorer.set_menu(true).unwrap();
    explorer.set_opens(true).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(true, true));
    explorer.set_menu(false).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(false, true));
    let background = r"Software\Classes\Directory\Background";
    assert!(!memory.0.borrow().contains_key(background));
    explorer.set_menu(true).unwrap();
    explorer.set_opens(false).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(true, false));
    explorer.remove().unwrap();
    let keys = memory.0.borrow();
    let left: Vec<_> = keys.values().flat_map(BTreeMap::keys).collect();
    assert!(left.is_empty(), "{keys:?}");
    assert!(!keys.contains_key(r"Software\Classes\Directory"));
    assert!(!keys.contains_key(r"Software\Classes\Drive"));
}

#[test]
fn another_copy_of_the_program_counts_as_not_chosen_and_takes_over_when_asked() {
    let memory = used();
    explorer(&memory).set_opens(true).unwrap();
    let portable = Explorer::new(&memory, r"D:\Oryn.exe".into(), "Open in Oryn");
    assert_eq!(portable.state().unwrap(), Chosen::default());
    portable.renew().unwrap();
    assert_eq!(explorer(&memory).state().unwrap(), chosen(false, true));
    portable.set_opens(true).unwrap();
    assert_eq!(portable.state().unwrap(), chosen(false, true));
    portable.remove().unwrap();
    let folders = r"Software\Classes\Directory\shell";
    assert_eq!(text(&memory, folders, "").as_deref(), Some("open"));
}

#[test]
fn a_copy_that_is_removed_leaves_what_another_copy_has() {
    let memory = used();
    // A program that is on the disk stands for the other copy.
    let there = std::env::current_exe().unwrap();
    let other = Explorer::new(&memory, there, "Open in Oryn");
    other.set_menu(true).unwrap();
    other.set_opens(true).unwrap();
    let before = memory.0.borrow().clone();
    explorer(&memory).remove().unwrap();
    assert_eq!(*memory.0.borrow(), before);
    other.remove().unwrap();
    assert_eq!(other.state().unwrap(), Chosen::default());
    let folders = r"Software\Classes\Directory\shell";
    assert_eq!(text(&memory, folders, "").as_deref(), Some("open"));
}

#[test]
fn new_words_replace_those_of_the_menu() {
    let memory = Memory::default();
    explorer(&memory).renew().unwrap();
    assert!(memory.0.borrow().is_empty(), "nothing was chosen");
    explorer(&memory).set_menu(true).unwrap();
    let other = Explorer::new(&memory, PROGRAM.into(), "Открыть в Oryn");
    other.renew().unwrap();
    let verb = r"Software\Classes\Drive\shell\Oryn";
    assert_eq!(text(&memory, verb, "").as_deref(), Some("Открыть в Oryn"));
}

#[test]
fn what_the_installer_asks_for_is_done() {
    let memory = Memory::default();
    let explorer = explorer(&memory);
    explorer.apply(Request::AddMenu).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(true, false));
    explorer.apply(Request::OpenFolders).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(true, true));
    explorer.apply(Request::Remove).unwrap();
    assert_eq!(explorer.state().unwrap(), Chosen::default());
}

#[test]
fn the_arguments_of_a_request_are_read() {
    let of = |args: &[&str]| Request::of(args.iter().map(OsString::from));
    assert_eq!(of(&[]), None);
    assert_eq!(of(&[r"C:\"]), None);
    assert_eq!(of(&[FLAG, "menu"]), Some(Some(Request::AddMenu)));
    assert_eq!(
        of(&[FLAG, "open-folders"]),
        Some(Some(Request::OpenFolders))
    );
    assert_eq!(of(&[FLAG, "remove"]), Some(Some(Request::Remove)));
    assert_eq!(of(&[FLAG, "all"]), Some(None));
    assert_eq!(of(&[FLAG]), Some(None));
}

#[test]
fn the_root_of_a_drive_loses_its_quote() {
    let folder = |text: &str| folder_argument(text.into());
    assert_eq!(folder(r"C:\Users"), PathBuf::from(r"C:\Users"));
    let quoted = if cfg!(windows) { r"D:\" } else { "D:\"" };
    assert_eq!(folder("D:\""), PathBuf::from(quoted));
}

/// The real registry, but only below a key that the test makes and deletes.
#[cfg(windows)]
#[test]
fn windows_keeps_and_gives_back_the_keys_under_a_key_of_the_test() {
    let root = format!(r"Software\OrynTest-{}", std::process::id());
    let registry = CurrentUser::below(&root);
    struct Gone(String);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = CurrentUser::below("").delete_tree(&self.0);
        }
    }
    let _gone = Gone(root.clone());

    let shell = r"Software\Classes\Directory\shell";
    let before = Value {
        text: "%before%".into(),
        expands: true,
    };
    registry.write(shell, "", &before).unwrap();
    let explorer = Explorer::new(CurrentUser::below(&root), PROGRAM.into(), "Открыть в Oryn");
    explorer.set_menu(true).unwrap();
    explorer.set_opens(true).unwrap();
    assert_eq!(explorer.state().unwrap(), chosen(true, true));
    let verb = r"Software\Classes\Directory\shell\Oryn";
    let words = registry.read(verb, "").unwrap().unwrap();
    assert_eq!(words.text, "Открыть в Oryn");
    explorer.remove().unwrap();
    assert_eq!(explorer.state().unwrap(), Chosen::default());
    assert_eq!(registry.read(shell, "").unwrap(), Some(before));
    assert_eq!(registry.read(verb, "").unwrap(), None);
    registry.delete_value(shell, "").unwrap();
    registry.delete_if_empty(shell).unwrap();
    assert_eq!(registry.read(shell, "").unwrap(), None);
}
