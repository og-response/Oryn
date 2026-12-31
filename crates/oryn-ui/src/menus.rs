//! What the context menus hold.

use organza::{Menu, MenuItem, Point};
use oryn_words::tr;

use crate::folder::Place;
use crate::kit::Kit;
use crate::message::Message;
use crate::system::{MAC, trash};
use crate::view::Mode;

/// The menu of the selected files. `favourite` says of a single folder whether
/// it is one of the Favourites, and `two` whether there are two files to compare.
/// `tags` is where the panel of the tags opens, if there are any.
pub(crate) fn files(
    kit: &Kit,
    favourite: Option<bool>,
    two: bool,
    archives: bool,
    tags: Option<Point>,
) -> Menu {
    let item = |title, message| item(kit, title, message);
    let menu = Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), Message::Open))
        .item(item(tr!("Quick View"), Message::QuickView))
        .separator()
        .item(item(tr!("Copy to…"), Message::Send { moves: false }))
        .item(item(tr!("Move to…"), Message::Send { moves: true }))
        .item(item(tr!("Copy"), Message::Copy { moves: false }));
    // The Finder has none for files: there Paste says whether they move.
    let menu = if MAC {
        menu
    } else {
        menu.item(item(tr!("Cut"), Message::Copy { moves: true }))
    };
    let menu = menu.separator().item(item(tr!("Rename"), Message::Rename));
    let menu = match tags {
        Some(at) => menu.item(item(tr!("Tags…"), Message::OpenTags(at))),
        None => menu,
    };
    let menu = match favourite {
        Some(on) => menu.item(favourite_item(kit, on, None)),
        None => menu,
    };
    let menu = if two {
        menu.item(item(tr!("Compare files"), Message::CompareFiles))
    } else {
        menu
    };
    let menu = menu.item(sums_item(kit)).separator();
    let menu = if archives {
        menu.item(item(tr!("Extract here"), Message::Extract))
    } else {
        menu
    };
    menu.item(item(tr!("Compress"), Message::Compress))
        .item(item(tr!("Compress as…"), Message::CompressAs))
        .separator()
        .item(item(&tr!("Move to {trash}", trash = trash()), Message::Trash).danger())
        .item(item(tr!("Delete permanently…"), Message::Delete).danger())
        .separator()
        .item(item(tr!("Properties"), Message::Properties))
}

/// The menu of the selected results of a search. `favourite` is as in [`files`],
/// and what changes files is left out.
pub(crate) fn results(kit: &Kit, favourite: Option<bool>, single: bool) -> Menu {
    let item = |title, message| item(kit, title, message);
    let menu = Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), Message::Open))
        .item(item(tr!("Quick View"), Message::QuickView));
    let menu = match single {
        true => menu.item(item(tr!("Show in Folder"), Message::ShowInFolder)),
        false => menu,
    };
    let menu = menu.item(sums_item(kit));
    match favourite {
        Some(on) => menu.separator().item(favourite_item(kit, on, None)),
        None => menu,
    }
}

pub(crate) fn packed(kit: &Kit) -> Menu {
    let item = |title, message| item(kit, title, message);
    Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), Message::Open))
        .item(item(tr!("Quick View"), Message::QuickView))
        .separator()
        .item(item(tr!("Copy to…"), Message::Send { moves: false }))
        .item(item(tr!("Copy"), Message::Copy { moves: false }))
}

/// The menu beside the results of a search.
pub(crate) fn beside_results(kit: &Kit) -> Menu {
    shown_as(kit, Menu::new(tr!("Results")))
        .separator()
        .item(search_item(kit))
}

fn shown_as(kit: &Kit, menu: Menu) -> Menu {
    menu.item(item(kit, tr!("List"), Message::Show(Mode::List)))
        .item(item(kit, tr!("Grid"), Message::Show(Mode::Grid)))
        .item(item(kit, tr!("Columns"), Message::Show(Mode::Columns)))
        .item(item(kit, tr!("Select all"), Message::SelectAll))
}

fn search_item(kit: &Kit) -> MenuItem {
    item(
        kit,
        tr!("Search in all folders below…"),
        Message::OpenSearch,
    )
}

fn sums_item(kit: &Kit) -> MenuItem {
    item(kit, tr!("Checksums…"), Message::Checksums)
}

/// The menu of the open folder. `favourite` says whether it is one of the
/// Favourites, unless it is a list of files from many folders, and `hidden`
/// whether it shows hidden files.
pub(crate) fn folder(kit: &Kit, favourite: Option<bool>, hidden: bool, counts: bool) -> Menu {
    let item = |title, message| item(kit, title, message);
    let menu = Menu::new(tr!("Folder"));
    let menu = match favourite {
        Some(on) => menu
            .item(item(tr!("New folder"), Message::NewFolder))
            .item(item(tr!("Paste"), Message::Paste { moves: false }))
            .item(favourite_item(kit, on, None))
            .item(search_item(kit))
            .separator()
            .item(item(tr!("Find duplicates…"), Message::FindDuplicates))
            .item(item(tr!("Find empty folders…"), Message::FindEmptyFolders))
            .item(item(tr!("Disk space…"), Message::DiskSpace))
            .item(item(
                match counts {
                    true => tr!("Stop counting folder sizes"),
                    false => tr!("Count folder sizes"),
                },
                Message::CountFolders,
            ))
            .separator(),
        None => menu,
    };
    shown_as(kit, menu).separator().item(item(
        if hidden {
            tr!("Hide hidden files")
        } else {
            tr!("Show hidden files")
        },
        Message::ToggleHidden,
    ))
}

/// The menu of the favourite with this path in the sidebar.
pub(crate) fn place(kit: &Kit, path: String) -> Menu {
    Menu::new(tr!("Favourite")).item(favourite_item(kit, true, Some(Place::At(path))))
}

/// `on` says whether the folder is one of the Favourites now.
fn favourite_item(kit: &Kit, on: bool, folder: Option<Place>) -> MenuItem {
    let title = if on {
        tr!("Remove from Favourites")
    } else {
        tr!("Add to Favourites")
    };
    item(kit, title, Message::ToggleFavourite(folder))
}

fn item(kit: &Kit, title: &str, message: Message) -> MenuItem {
    let (inbox, key) = (kit.inbox.clone(), kit.keys.of(&message));
    let item = MenuItem::new(title, move |ui| inbox.send(ui, message.clone()));
    match key {
        Some(key) => item.shortcut(key),
        None => item,
    }
}

#[cfg(test)]
mod tests {
    use organza::Key;

    use super::*;

    #[test]
    fn every_item_shows_the_key_it_names() {
        let kit = Kit::for_tests();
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
        let menu = files(&kit, Some(false), true, true, tags);
        assert_eq!(keys(menu).join(" "), of_files);
        assert_eq!(
            keys(folder(&kit, Some(true), false, false)).join(" "),
            of_folder
        );
    }
}
