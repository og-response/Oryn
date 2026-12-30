//! What the context menus hold.

use organza::{Key, Menu, MenuItem};

use crate::message::{Inbox, Message};
use crate::system::{MAC, TRASH};
use crate::view::{HIDDEN, Mode};

/// The menu of the selected files.
pub(crate) fn files(inbox: &Inbox) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new("Selected files")
        .item(item("Open", "enter", Message::Open))
        .separator()
        .item(item("Copy to…", "f5", Message::Send { moves: false }))
        .item(item("Move to…", "f6", Message::Send { moves: true }))
        .item(item("Copy", "cmd-c", Message::Copy { moves: false }));
    // The Finder has none for files: there Paste says whether they move.
    let menu = if MAC {
        menu
    } else {
        menu.item(item("Cut", "cmd-x", Message::Copy { moves: true }))
    };
    menu.separator()
        .item(item("Rename", "f2", Message::Rename))
        .separator()
        .item(item(&format!("Move to {TRASH}"), "f8", Message::Trash).danger())
}

/// The menu of the open folder. `hidden` says whether it shows hidden files.
pub(crate) fn folder(inbox: &Inbox, hidden: bool) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    Menu::new("Folder")
        .item(item("New folder", "f7", Message::NewFolder))
        .item(item("Paste", "cmd-v", Message::Paste { moves: false }))
        .separator()
        .item(item("List", "cmd-1", Message::Show(Mode::List)))
        .item(item("Grid", "cmd-2", Message::Show(Mode::Grid)))
        .item(item("Select all", "cmd-a", Message::SelectAll))
        .separator()
        .item(item(
            if hidden {
                "Hide hidden files"
            } else {
                "Show hidden files"
            },
            HIDDEN,
            Message::ToggleHidden,
        ))
}

fn item(inbox: &Inbox, title: &str, key: &str, message: Message) -> MenuItem {
    let inbox = inbox.clone();
    let item = MenuItem::new(title, move |ui| inbox.send(ui, message.clone()));
    match key.parse::<Key>() {
        Ok(key) => item.shortcut(key),
        Err(_) => item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_shows_the_key_it_names() {
        let inbox = Inbox::default();
        let keys = |menu: Menu| -> Vec<String> {
            let keys = menu.items.iter().filter_map(MenuItem::key);
            keys.map(Key::label).collect()
        };
        let (of_files, of_folder) = if MAC {
            ("↩ F5 F6 ⌘C F2 F8", "F7 ⌘V ⌘1 ⌘2 ⌘A ⇧⌘.")
        } else {
            (
                "Enter F5 F6 Ctrl+C Ctrl+X F2 F8",
                "F7 Ctrl+V Ctrl+1 Ctrl+2 Ctrl+A Ctrl+H",
            )
        };
        assert_eq!(keys(files(&inbox)).join(" "), of_files);
        assert_eq!(keys(folder(&inbox, false)).join(" "), of_folder);
    }
}
