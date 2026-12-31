//! What the context menus hold.

use organza::{Key, Menu, MenuItem, Point};

use crate::folder::Place;
use crate::message::{Inbox, Message};
use crate::system::{MAC, TRASH};
use crate::view::{HIDDEN, Mode};

/// The key that deletes for good, as the Finder and the Explorer have it.
const DELETE: &str = if MAC {
    "cmd-alt-backspace"
} else {
    "shift-delete"
};

/// The key for the facts about a file, as the Finder and the Explorer have it.
const PROPERTIES: &str = if MAC { "cmd-i" } else { "alt-enter" };

/// The menu of the selected files. `favourite` says of a single folder whether
/// it is one of the Favourites, and `two` whether there are two files to compare.
/// `tags` is where the panel of the tags opens, if there are any.
pub(crate) fn files(
    inbox: &Inbox,
    favourite: Option<bool>,
    two: bool,
    archives: bool,
    tags: Option<Point>,
) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new("Selected files")
        .item(item("Open", "enter", Message::Open))
        .item(item("Quick View", "f3", Message::QuickView))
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
    let menu = menu.separator().item(item("Rename", "f2", Message::Rename));
    let menu = match tags {
        Some(at) => menu.item(item("Tags…", "", Message::OpenTags(at))),
        None => menu,
    };
    let menu = match favourite {
        Some(on) => menu.item(favourite_item(inbox, on, None)),
        None => menu,
    };
    let menu = if two {
        menu.item(item("Compare files", "", Message::CompareFiles))
    } else {
        menu
    };
    let menu = menu.separator();
    let menu = if archives {
        menu.item(item("Extract here", "", Message::Extract))
    } else {
        menu
    };
    menu.item(item("Compress", "", Message::Compress))
        .item(item("Compress as…", "", Message::CompressAs))
        .separator()
        .item(item(&format!("Move to {TRASH}"), "f8", Message::Trash).danger())
        .item(item("Delete permanently…", DELETE, Message::Delete).danger())
        .separator()
        .item(item("Properties", PROPERTIES, Message::Properties))
}

/// The menu of the selected results of a search. `favourite` is as in [`files`],
/// and what changes files is left out.
pub(crate) fn results(inbox: &Inbox, favourite: Option<bool>, single: bool) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new("Selected files")
        .item(item("Open", "enter", Message::Open))
        .item(item("Quick View", "f3", Message::QuickView));
    let menu = match single {
        true => menu.item(item("Show in Folder", "", Message::ShowInFolder)),
        false => menu,
    };
    match favourite {
        Some(on) => menu.separator().item(favourite_item(inbox, on, None)),
        None => menu,
    }
}

pub(crate) fn packed(inbox: &Inbox) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    Menu::new("Selected files")
        .item(item("Open", "enter", Message::Open))
        .item(item("Quick View", "f3", Message::QuickView))
        .separator()
        .item(item("Copy to…", "f5", Message::Send { moves: false }))
        .item(item("Copy", "cmd-c", Message::Copy { moves: false }))
}

/// The menu beside the results of a search.
pub(crate) fn beside_results(inbox: &Inbox) -> Menu {
    shown_as(inbox, Menu::new("Results"))
        .separator()
        .item(search_item(inbox))
}

fn shown_as(inbox: &Inbox, menu: Menu) -> Menu {
    menu.item(item(inbox, "List", "cmd-1", Message::Show(Mode::List)))
        .item(item(inbox, "Grid", "cmd-2", Message::Show(Mode::Grid)))
        .item(item(inbox, "Select all", "cmd-a", Message::SelectAll))
}

fn search_item(inbox: &Inbox) -> MenuItem {
    item(
        inbox,
        "Search in all folders below…",
        "cmd-shift-f",
        Message::OpenSearch,
    )
}

/// The menu of the open folder. `favourite` says whether it is one of the
/// Favourites, unless it is a list of files from many folders, and `hidden`
/// whether it shows hidden files.
pub(crate) fn folder(inbox: &Inbox, favourite: Option<bool>, hidden: bool) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new("Folder");
    let menu = match favourite {
        Some(on) => menu
            .item(item("New folder", "f7", Message::NewFolder))
            .item(item("Paste", "cmd-v", Message::Paste { moves: false }))
            .item(favourite_item(inbox, on, None))
            .item(search_item(inbox))
            .separator(),
        None => menu,
    };
    shown_as(inbox, menu).separator().item(item(
        if hidden {
            "Hide hidden files"
        } else {
            "Show hidden files"
        },
        HIDDEN,
        Message::ToggleHidden,
    ))
}

/// The menu of the favourite with this path in the sidebar.
pub(crate) fn place(inbox: &Inbox, path: String) -> Menu {
    Menu::new("Favourite").item(favourite_item(inbox, true, Some(Place::At(path))))
}

/// `on` says whether the folder is one of the Favourites now.
fn favourite_item(inbox: &Inbox, on: bool, folder: Option<Place>) -> MenuItem {
    let title = if on {
        "Remove from Favourites"
    } else {
        "Add to Favourites"
    };
    // The key is for the folder that is selected or open.
    let key = if folder.is_none() { "cmd-d" } else { "" };
    item(inbox, title, key, Message::ToggleFavourite(folder))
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
            ("↩ F3 F5 F6 ⌘C F2 ⌘D F8 ⌥⌘⌫ ⌘I", "F7 ⌘V ⌘D ⇧⌘F ⌘1 ⌘2 ⌘A ⇧⌘.")
        } else {
            (
                "Enter F3 F5 F6 Ctrl+C Ctrl+X F2 Ctrl+D F8 Shift+Delete Alt+Enter",
                "F7 Ctrl+V Ctrl+D Ctrl+Shift+F Ctrl+1 Ctrl+2 Ctrl+A Ctrl+H",
            )
        };
        let tags = Some(Point::default());
        let menu = files(&inbox, Some(false), true, true, tags);
        assert_eq!(keys(menu).join(" "), of_files);
        assert_eq!(keys(folder(&inbox, Some(true), false)).join(" "), of_folder);
    }
}
