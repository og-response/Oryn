//! What the context menus hold.

use organza::{Key, Menu, MenuItem, Point};
use oryn_words::tr;

use crate::folder::Place;
use crate::message::{Inbox, Message};
use crate::system::{MAC, trash};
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
    let menu = Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), "enter", Message::Open))
        .item(item(tr!("Quick View"), "f3", Message::QuickView))
        .separator()
        .item(item(tr!("Copy to…"), "f5", Message::Send { moves: false }))
        .item(item(tr!("Move to…"), "f6", Message::Send { moves: true }))
        .item(item(tr!("Copy"), "cmd-c", Message::Copy { moves: false }));
    // The Finder has none for files: there Paste says whether they move.
    let menu = if MAC {
        menu
    } else {
        menu.item(item(tr!("Cut"), "cmd-x", Message::Copy { moves: true }))
    };
    let menu = menu
        .separator()
        .item(item(tr!("Rename"), "f2", Message::Rename));
    let menu = match tags {
        Some(at) => menu.item(item(tr!("Tags…"), "", Message::OpenTags(at))),
        None => menu,
    };
    let menu = match favourite {
        Some(on) => menu.item(favourite_item(inbox, on, None)),
        None => menu,
    };
    let menu = if two {
        menu.item(item(tr!("Compare files"), "", Message::CompareFiles))
    } else {
        menu
    };
    let menu = menu.item(sums_item(inbox)).separator();
    let menu = if archives {
        menu.item(item(tr!("Extract here"), "", Message::Extract))
    } else {
        menu
    };
    menu.item(item(tr!("Compress"), "", Message::Compress))
        .item(item(tr!("Compress as…"), "", Message::CompressAs))
        .separator()
        .item(
            item(
                &tr!("Move to {trash}", trash = trash()),
                "f8",
                Message::Trash,
            )
            .danger(),
        )
        .item(item(tr!("Delete permanently…"), DELETE, Message::Delete).danger())
        .separator()
        .item(item(tr!("Properties"), PROPERTIES, Message::Properties))
}

/// The menu of the selected results of a search. `favourite` is as in [`files`],
/// and what changes files is left out.
pub(crate) fn results(inbox: &Inbox, favourite: Option<bool>, single: bool) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), "enter", Message::Open))
        .item(item(tr!("Quick View"), "f3", Message::QuickView));
    let menu = match single {
        true => menu.item(item(tr!("Show in Folder"), "", Message::ShowInFolder)),
        false => menu,
    };
    let menu = menu.item(sums_item(inbox));
    match favourite {
        Some(on) => menu.separator().item(favourite_item(inbox, on, None)),
        None => menu,
    }
}

pub(crate) fn packed(inbox: &Inbox) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), "enter", Message::Open))
        .item(item(tr!("Quick View"), "f3", Message::QuickView))
        .separator()
        .item(item(tr!("Copy to…"), "f5", Message::Send { moves: false }))
        .item(item(tr!("Copy"), "cmd-c", Message::Copy { moves: false }))
}

/// The menu beside the results of a search.
pub(crate) fn beside_results(inbox: &Inbox) -> Menu {
    shown_as(inbox, Menu::new(tr!("Results")))
        .separator()
        .item(search_item(inbox))
}

fn shown_as(inbox: &Inbox, menu: Menu) -> Menu {
    menu.item(item(inbox, tr!("List"), "cmd-1", Message::Show(Mode::List)))
        .item(item(inbox, tr!("Grid"), "cmd-2", Message::Show(Mode::Grid)))
        .item(item(
            inbox,
            tr!("Columns"),
            "cmd-3",
            Message::Show(Mode::Columns),
        ))
        .item(item(inbox, tr!("Select all"), "cmd-a", Message::SelectAll))
}

fn search_item(inbox: &Inbox) -> MenuItem {
    item(
        inbox,
        tr!("Search in all folders below…"),
        "cmd-shift-f",
        Message::OpenSearch,
    )
}

fn sums_item(inbox: &Inbox) -> MenuItem {
    item(inbox, tr!("Checksums…"), "cmd-shift-k", Message::Checksums)
}

/// The menu of the open folder. `favourite` says whether it is one of the
/// Favourites, unless it is a list of files from many folders, and `hidden`
/// whether it shows hidden files.
pub(crate) fn folder(inbox: &Inbox, favourite: Option<bool>, hidden: bool, counts: bool) -> Menu {
    let item = |title, key, message| item(inbox, title, key, message);
    let menu = Menu::new(tr!("Folder"));
    let menu = match favourite {
        Some(on) => menu
            .item(item(tr!("New folder"), "f7", Message::NewFolder))
            .item(item(tr!("Paste"), "cmd-v", Message::Paste { moves: false }))
            .item(favourite_item(inbox, on, None))
            .item(search_item(inbox))
            .separator()
            .item(item(
                tr!("Find duplicates…"),
                "cmd-shift-u",
                Message::FindDuplicates,
            ))
            .item(item(
                tr!("Find empty folders…"),
                "",
                Message::FindEmptyFolders,
            ))
            .item(item(tr!("Disk space…"), "cmd-shift-s", Message::DiskSpace))
            .item(item(
                match counts {
                    true => tr!("Stop counting folder sizes"),
                    false => tr!("Count folder sizes"),
                },
                "",
                Message::CountFolders,
            ))
            .separator(),
        None => menu,
    };
    shown_as(inbox, menu).separator().item(item(
        if hidden {
            tr!("Hide hidden files")
        } else {
            tr!("Show hidden files")
        },
        HIDDEN,
        Message::ToggleHidden,
    ))
}

/// The menu of the favourite with this path in the sidebar.
pub(crate) fn place(inbox: &Inbox, path: String) -> Menu {
    Menu::new(tr!("Favourite")).item(favourite_item(inbox, true, Some(Place::At(path))))
}

/// `on` says whether the folder is one of the Favourites now.
fn favourite_item(inbox: &Inbox, on: bool, folder: Option<Place>) -> MenuItem {
    let title = if on {
        tr!("Remove from Favourites")
    } else {
        tr!("Add to Favourites")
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
            (
                "↩ F3 F5 F6 ⌘C F2 ⌘D ⇧⌘K F8 ⌥⌘⌫ ⌘I",
                "F7 ⌘V ⌘D ⇧⌘F ⇧⌘U ⇧⌘S ⌘1 ⌘2 ⌘3 ⌘A ⇧⌘.",
            )
        } else {
            (
                "Enter F3 F5 F6 Ctrl+C Ctrl+X F2 Ctrl+D Ctrl+Shift+K F8 Shift+Delete Alt+Enter",
                "F7 Ctrl+V Ctrl+D Ctrl+Shift+F Ctrl+Shift+U Ctrl+Shift+S Ctrl+1 Ctrl+2 Ctrl+3 Ctrl+A Ctrl+H",
            )
        };
        let tags = Some(Point::default());
        let menu = files(&inbox, Some(false), true, true, tags);
        assert_eq!(keys(menu).join(" "), of_files);
        assert_eq!(
            keys(folder(&inbox, Some(true), false, false)).join(" "),
            of_folder
        );
    }
}
