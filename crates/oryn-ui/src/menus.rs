//! What the context menus hold. What has no function yet is there and off.

use organza::{Key, Menu, MenuItem};

use crate::message::{Inbox, Message};
use crate::system::{MAC, TRASH};
use crate::view::Mode;

/// The menu of the selected files.
pub(crate) fn files(inbox: &Inbox) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new("Selected files")
        .item(item("Open", "enter", Some(Message::Open)))
        .item(item("Quick View", "f3", None))
        .separator()
        .item(item("Copy to…", "f5", Some(Message::Send { moves: false })))
        .item(item("Move to…", "f6", Some(Message::Send { moves: true })))
        .item(item("Copy", "cmd-c", Some(Message::Copy { moves: false })));
    // The Finder has none for files: there Paste says whether they move.
    let menu = if MAC {
        menu
    } else {
        menu.item(item("Cut", "cmd-x", Some(Message::Copy { moves: true })))
    };
    menu.item(item("Add to Shelf", "", None))
        .separator()
        .item(item("Rename", "f2", Some(Message::Rename)))
        .item(item("Compress", "", None))
        .separator()
        .item(item(&format!("Move to {TRASH}"), "f8", Some(Message::Trash)).danger())
        .separator()
        .item(item("All commands", "cmd-p", None))
}

/// The menu of the open folder.
pub(crate) fn folder(inbox: &Inbox) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    Menu::new("Folder")
        .item(item("New folder", "f7", Some(Message::NewFolder)))
        .item(item(
            "Paste",
            "cmd-v",
            Some(Message::Paste { moves: false }),
        ))
        .item(item("Open in Terminal", "f9", None))
        .separator()
        .item(item("List", "cmd-1", Some(Message::Show(Mode::List))))
        .item(item("Grid", "cmd-2", Some(Message::Show(Mode::Grid))))
        .item(item("Select all", "cmd-a", Some(Message::SelectAll)))
        .separator()
        .item(item("Search everywhere", "cmd-shift-f", None))
        .item(item("All commands", "cmd-p", None))
}

fn item(inbox: &Inbox, title: &str, key: &str, message: Option<Message>) -> MenuItem {
    let (inbox, works) = (inbox.clone(), message.is_some());
    let item = MenuItem::new(title, move |ui| {
        if let Some(message) = message.clone() {
            inbox.send(ui, message);
        }
    })
    .enabled_when(move |_| works);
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
            ("↩ F3 F5 F6 ⌘C F2 F8 ⌘P", "F7 ⌘V F9 ⌘1 ⌘2 ⌘A ⇧⌘F ⌘P")
        } else {
            (
                "Enter F3 F5 F6 Ctrl+C Ctrl+X F2 F8 Ctrl+P",
                "F7 Ctrl+V F9 Ctrl+1 Ctrl+2 Ctrl+A Ctrl+Shift+F Ctrl+P",
            )
        };
        assert_eq!(keys(files(&inbox)).join(" "), of_files);
        assert_eq!(keys(folder(&inbox)).join(" "), of_folder);
    }
}
