use organza::{Menu, MenuItem, Point};
use oryn_words::tr;

use crate::folder::{Place, Travel};
use crate::kit::Kit;
use crate::location::Location;
use crate::measures::{Fact, FactSet};
use crate::message::Message;
use crate::path_form::PathForm;
use crate::saved::SavedAct;
use crate::system::{MAC, trash};
use crate::tab_act::TabAct;
use crate::tags_dialog::TagEdit;
use crate::view::Mode;

#[derive(Default)]
pub(crate) struct FilesState {
    pub favourite: Option<bool>,
    pub two: bool,
    pub several: bool,
    pub leads: bool,
    pub archives: bool,
    pub sealed: bool,
    pub history: bool,
    pub single: bool,
    pub parts: bool,
    pub pictures: bool,
    pub tags: Option<Point>,
    pub trashes: bool,
    pub found: bool,
    pub files: bool,
}

pub(crate) fn files(kit: &Kit, state: FilesState) -> Menu {
    let item = |title, message| item(kit, title, message);
    let menu = Menu::new(tr!("Selected files"))
        .item(item(tr!("Open"), Message::Open))
        .item(item(tr!("Quick View"), Message::QuickView));
    let menu = match state.files {
        true => menu
            .item(item(tr!("Open with…"), Message::OpenWith))
            .item(item(tr!("Open in the text editor"), Message::OpenInEditor)),
        false => menu,
    };
    let menu = match state.found {
        true => menu.item(item(tr!("Show in Folder"), Message::ShowInFolder)),
        false => menu,
    };
    let menu = menu
        .separator()
        .item(item(tr!("Copy to…"), Message::Send { moves: false }))
        .item(item(tr!("Move to…"), Message::Send { moves: true }))
        .item(item(tr!("Copy"), Message::Copy { moves: false }));
    let menu = if MAC {
        menu
    } else {
        menu.item(item(tr!("Cut"), Message::Copy { moves: true }))
    };
    let menu = menu
        .item(copy_path_item(kit))
        .item(item(tr!("Duplicate"), Message::Duplicate))
        .separator()
        .item(item(tr!("Rename"), Message::Rename));
    let menu = match state.several {
        true => menu.item(item(tr!("New folder with the selection"), Message::Gather)),
        false => menu,
    };
    let menu = match state.tags {
        Some(at) => menu.item(item(tr!("Tags…"), Message::OpenTags(at))),
        None => menu,
    };
    let menu = match state.leads {
        true => menu.item(item(
            tr!("Show what the link leads to"),
            Message::ShowTarget,
        )),
        false => menu,
    };
    let menu = match state.favourite {
        Some(on) => menu.item(favourite_item(kit, on, None)),
        None => menu,
    };
    let menu = if state.two {
        menu.item(item(tr!("Compare files"), Message::CompareFiles))
    } else {
        menu
    };
    let menu = menu
        .item(item(tr!("Add to the shelf"), Message::PutOnShelf))
        .item(sums_item(kit));
    let menu = match state.history {
        true => menu.item(item(tr!("History of the file…"), Message::OpenHistory)),
        false => menu,
    };
    let menu = menu.separator();
    let menu = if state.archives {
        menu.item(item(tr!("Extract here"), Message::Extract))
    } else {
        menu
    };
    let seal = match state.sealed {
        true => item(tr!("Decrypt…"), Message::Decrypt),
        false => item(tr!("Encrypt…"), Message::Encrypt),
    };
    let menu = menu
        .item(item(tr!("Compress"), Message::Compress))
        .item(item(tr!("Compress as…"), Message::CompressAs))
        .item(item(
            tr!("Compress with password…"),
            Message::CompressLocked,
        ))
        .item(seal);
    let menu = match state.single {
        true => menu.item(item(tr!("Split into parts…"), Message::SplitFile)),
        false => menu,
    };
    let menu = match state.parts {
        true => menu.item(item(tr!("Join the parts"), Message::JoinFiles)),
        false => menu,
    };
    let menu = match state.pictures {
        true => menu.item(item(tr!("Resize and convert…"), Message::RemakePictures)),
        false => menu,
    };
    let menu = menu.separator();
    let trashing = tr!("Move to {trash}", trash = trash());
    let menu = match state.trashes {
        true => menu.item(item(&trashing, Message::Trash).danger()),
        false => menu,
    };
    menu.item(item(tr!("Delete permanently…"), Message::Delete).danger())
        .separator()
        .item(item(tr!("Properties"), Message::Properties))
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

pub(crate) fn beside_results(kit: &Kit, saves: bool) -> Menu {
    let menu = shown_as(kit, Menu::new(tr!("Results")))
        .separator()
        .item(search_item(kit));
    match saves {
        true => menu.item(item(
            kit,
            tr!("Save the search…"),
            Message::Saved(SavedAct::Save),
        )),
        false => menu,
    }
}

fn shown_as(kit: &Kit, menu: Menu) -> Menu {
    menu.item(item(kit, tr!("List"), Message::Show(Mode::List)))
        .item(item(kit, tr!("Grid"), Message::Show(Mode::Grid)))
        .item(item(kit, tr!("Columns"), Message::Show(Mode::Columns)))
        .item(item(kit, tr!("Select all"), Message::SelectAll))
        .item(item(
            kit,
            tr!("Select by a pattern…"),
            Message::AskMask { selects: true },
        ))
}

fn search_item(kit: &Kit) -> MenuItem {
    item(
        kit,
        tr!("Search in all folders below…"),
        Message::OpenSearch,
    )
}

fn copy_path_item(kit: &Kit) -> MenuItem {
    item(
        kit,
        tr!("Copy the path"),
        Message::CopyPath(PathForm::Whole),
    )
}

fn sums_item(kit: &Kit) -> MenuItem {
    item(kit, tr!("Checksums…"), Message::Checksums)
}

pub(crate) struct FolderState {
    pub favourite: Option<bool>,
    pub hidden: bool,
    pub counts: bool,
    pub git: bool,
}

pub(crate) fn folder(kit: &Kit, state: FolderState) -> Menu {
    let item = |title, message| item(kit, title, message);
    let menu = Menu::new(tr!("Folder"));
    let menu = match state.favourite {
        Some(on) => tools(
            kit,
            menu.item(item(tr!("New folder"), Message::NewFolder))
                .item(item(tr!("New file"), Message::NewFile))
                .item(item(tr!("Paste"), Message::Paste { moves: false }))
                .item(copy_path_item(kit))
                .item(favourite_item(kit, on, None))
                .item(search_item(kit))
                .item(item(
                    tr!("Show the files of all folders below"),
                    Message::ListAll,
                ))
                .separator(),
            &state,
        )
        .separator(),
        None => menu,
    };
    shown_as(kit, menu)
        .separator()
        .item(hidden_item(kit, state.hidden))
}

/// The menu of a folder on a server, which is at `location`, and of what is selected
/// there, which `opens` if it is one folder. `hidden` is as in [`folder`].
pub(crate) fn on_server(kit: &Kit, location: Location, opens: bool, hidden: bool) -> Menu {
    let menu = Menu::new(tr!("Folder on a server"));
    let menu = match opens {
        true => menu.item(item(kit, tr!("Open"), Message::Open)).separator(),
        false => menu,
    };
    let menu = menu
        .item(item(kit, tr!("Read again"), Message::Visit(location)))
        .item(copy_path_item(kit))
        .separator();
    shown_as(kit, menu)
        .separator()
        .item(hidden_item(kit, hidden))
}

/// `shown` says whether hidden files are on the screen now.
fn hidden_item(kit: &Kit, shown: bool) -> MenuItem {
    let title = if shown {
        tr!("Hide hidden files")
    } else {
        tr!("Show hidden files")
    };
    item(kit, title, Message::ToggleHidden)
}

fn tools(kit: &Kit, menu: Menu, state: &FolderState) -> Menu {
    let item = |title, message| item(kit, title, message);
    let menu = match state.git {
        true => menu.item(item(tr!("Git…"), Message::OpenGit)),
        false => menu,
    };
    menu.item(item(tr!("Find duplicates…"), Message::FindDuplicates))
        .item(item(tr!("Find empty folders…"), Message::FindEmptyFolders))
        .item(item(tr!("Replace text…"), Message::ReplaceText))
        .item(item(tr!("Disk space…"), Message::DiskSpace))
        .item(item(
            match state.counts {
                true => tr!("Stop counting folder sizes"),
                false => tr!("Count folder sizes"),
            },
            Message::CountFolders,
        ))
        .item(item(tr!("Compare folders…"), Message::CompareFolders))
}

pub(crate) fn facts(kit: &Kit, shown: FactSet) -> Menu {
    let turn = |fact: Fact| {
        let item = item(kit, fact.label(), Message::TurnFact(fact));
        item.checked_when(move |_| shown.has(fact))
    };
    let menu = Menu::new(tr!("Columns of the list"));
    Fact::ALL.into_iter().map(turn).fold(menu, Menu::item)
}

pub(crate) fn place(kit: &Kit, path: Location) -> Menu {
    if let Some(tag) = path.tag() {
        let edit = |title, edit| item(kit, title, Message::EditTags(edit));
        return Menu::new(tr!("Tag"))
            .item(edit(tr!("Change…"), TagEdit::Change(tag.into())))
            .item(edit(tr!("Delete…"), TagEdit::Remove(tag.into())));
    }
    Menu::new(tr!("Favourite")).item(favourite_item(kit, true, Some(Place::At(path))))
}

pub(crate) fn tab(
    kit: &Kit,
    index: Option<usize>,
    acts: &[(TabAct, bool)],
    closes: bool,
    reopens: bool,
) -> Menu {
    let act = |title, act| {
        let can = acts.contains(&(act, true));
        can.then(|| item(kit, title, Message::OnTab(index, act)))
    };
    let add = |menu: Menu, items: Vec<Option<MenuItem>>| {
        items.into_iter().flatten().fold(menu, Menu::item)
    };
    let close = index.map_or(Message::CloseThisTab, Message::CloseTab);
    let menu = add(
        Menu::new(tr!("Tab")),
        vec![
            act(tr!("Pin the tab"), TabAct::Pin),
            act(tr!("Unpin the tab"), TabAct::Unpin),
            act(tr!("Back to the pinned folder"), TabAct::GoHome),
        ],
    );
    let ends = vec![
        closes.then(|| item(kit, tr!("Close the tab"), close)),
        act(tr!("Close the other tabs"), TabAct::CloseOthers),
        act(tr!("Close the tabs to the right"), TabAct::CloseRight),
        reopens.then(|| item(kit, tr!("Reopen closed tab"), Message::ReopenTab)),
    ];
    match ends.iter().any(Option::is_some) {
        true => add(menu.separator(), ends),
        false => menu,
    }
}

pub(crate) fn steps(kit: &Kit, travel: Travel, names: &[String]) -> Menu {
    let title = match travel {
        Travel::Forward => tr!("Folders after this one"),
        _ => tr!("Folders before this one"),
    };
    let steps = names.iter().enumerate();
    let steps = steps.map(|(count, name)| item(kit, name, Message::GoSteps(travel, count)));
    steps.fold(Menu::new(title), Menu::item)
}

pub(crate) fn saved_search(kit: &Kit, name: &str) -> Menu {
    let item =
        |title, act: fn(String) -> SavedAct| item(kit, title, Message::Saved(act(name.into())));
    Menu::new(tr!("Saved search"))
        .item(item(tr!("Search", context = "button"), SavedAct::Run))
        .item(item(tr!("Edit…"), SavedAct::Edit))
        .item(item(tr!("Rename…"), SavedAct::Rename))
        .separator()
        .item(item(tr!("Remove"), SavedAct::Remove).danger())
}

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
    let message = Message::OfMenu(Box::new(message));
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
                "↩ F3 F4 F5 F6 ⌘C ⌥⌘C ⇧F5 F2 ⌘D ⇧⌘K ⇧⌘L F8 ⌥⌘⌫ ⌘I",
                "F7 ⇧F7 ⌘V ⌥⌘C ⌘D ⇧⌘F ⇧⌘U ⇧⌘H ⇧⌘S ⇧⌘D ⌘1 ⌘2 ⌘3 ⌘A ⌥⌘S ⇧⌘.",
            )
        } else {
            (
                "Enter F3 F4 F5 F6 Ctrl+C Ctrl+X Ctrl+Shift+C Shift+F5 F2 Ctrl+D Ctrl+Shift+K Ctrl+Shift+L F8 Shift+Delete Alt+Enter",
                "F7 Shift+F7 Ctrl+V Ctrl+Shift+C Ctrl+D Ctrl+Shift+F Ctrl+Shift+U Ctrl+Shift+H Ctrl+Shift+S Ctrl+Shift+D Ctrl+1 Ctrl+2 Ctrl+3 Ctrl+A Alt+S Ctrl+H",
            )
        };
        let state = FilesState {
            favourite: Some(false),
            two: true,
            several: true,
            leads: true,
            archives: true,
            sealed: false,
            history: true,
            single: true,
            parts: true,
            pictures: true,
            tags: Some(Point::default()),
            trashes: true,
            found: false,
            files: true,
        };
        let menu = files(&kit, state);
        assert_eq!(keys(menu).join(" "), of_files);
        let state = FolderState {
            favourite: Some(true),
            hidden: false,
            counts: false,
            git: false,
        };
        assert_eq!(keys(folder(&kit, state)).join(" "), of_folder);
    }
}
