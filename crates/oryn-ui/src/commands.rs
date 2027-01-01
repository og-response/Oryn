use organza_files::SortKey;
use oryn_words::{later, translated};

use crate::folder::Travel;
use crate::icons::Glyph;
use crate::message::Message;
use crate::path_form::PathForm;
use crate::saved::SavedAct;
use crate::system::{MAC, WINDOWS};
use crate::tab_act::TabAct;
use crate::tags_dialog::TagEdit;
use crate::view::Mode;

pub(crate) struct Command {
    pub id: &'static str,
    name: &'static str,
    pub glyph: Glyph,
    pub keys: &'static [&'static str],
    pub message: fn() -> Message,
}

impl Command {
    pub fn name(&self) -> &'static str {
        translated(self.name)
    }

    pub fn english(&self) -> &'static str {
        self.name
    }
}

const fn command(
    id: &'static str,
    name: &'static str,
    glyph: Glyph,
    keys: &'static [&'static str],
    message: fn() -> Message,
) -> Command {
    Command {
        id,
        name,
        glyph,
        keys,
        message,
    }
}

const fn by_system<T: Copy>(mac: T, other: T) -> T {
    if MAC { mac } else { other }
}

pub(crate) const COMMANDS: &[Command] = &[
    command(
        "OpenEntry",
        later!("Open"),
        Glyph::Open,
        &["enter", "cmd-down", "cmd-o"],
        || Message::Open,
    ),
    command(
        "QuickLook",
        later!("Quick View"),
        Glyph::Eye,
        &["f3", "cmd-y"],
        || Message::QuickView,
    ),
    command("OpenWith", later!("Open with…"), Glyph::Run, &[], || {
        Message::OpenWith
    }),
    command(
        "OpenInEditor",
        later!("Open in the text editor"),
        Glyph::Pencil,
        &["f4"],
        || Message::OpenInEditor,
    ),
    command(
        "ShowInFolder",
        later!("Show in Folder"),
        Glyph::Folder,
        &[],
        || Message::ShowInFolder,
    ),
    command("CopyItems", later!("Copy"), Glyph::Copy, &["cmd-c"], || {
        Message::Copy { moves: false }
    }),
    command(
        "CutItems",
        later!("Cut"),
        Glyph::Cut,
        by_system(&[], &["cmd-x"]),
        || Message::Copy { moves: true },
    ),
    command(
        "PasteItems",
        later!("Paste"),
        Glyph::Paste,
        &["cmd-v"],
        || Message::Paste { moves: false },
    ),
    command(
        "PasteAsFile",
        later!("Paste as a file"),
        Glyph::Paste,
        &[],
        || Message::PasteAsFile,
    ),
    command(
        "CopyContents",
        later!("Copy the contents of the files"),
        Glyph::Copy,
        &[],
        || Message::CopyContents,
    ),
    command(
        "MoveItemsHere",
        later!("Move here what was copied"),
        Glyph::Paste,
        &["cmd-alt-v"],
        || Message::Paste { moves: true },
    ),
    command(
        "CopyToOther",
        later!("Copy to…"),
        Glyph::Copy,
        &["f5"],
        || Message::Send { moves: false },
    ),
    command(
        "MoveToOther",
        later!("Move to…"),
        Glyph::Forward,
        &["f6"],
        || Message::Send { moves: true },
    ),
    command(
        "RenameItem",
        later!("Rename"),
        Glyph::Pencil,
        &["f2"],
        || Message::Rename,
    ),
    command(
        "NewFolder",
        later!("New folder"),
        Glyph::Plus,
        &["f7", "cmd-shift-n"],
        || Message::NewFolder,
    ),
    command(
        "NewFile",
        later!("New file"),
        Glyph::Documents,
        &["shift-f7"],
        || Message::NewFile,
    ),
    command(
        "GroupItems",
        later!("New folder with the selection"),
        Glyph::Folder,
        &[],
        || Message::Gather,
    ),
    command(
        "DuplicateItems",
        later!("Duplicate"),
        Glyph::Copy,
        &["shift-f5"],
        || Message::Duplicate,
    ),
    command(
        "CopyPath",
        later!("Copy the path"),
        Glyph::Copy,
        by_system(&["cmd-alt-c"], &["cmd-shift-c"]),
        || Message::CopyPath(PathForm::Whole),
    ),
    command(
        "CopyName",
        later!("Copy the name"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::Name),
    ),
    command(
        "CopyStem",
        later!("Copy the name without its ending"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::Stem),
    ),
    command(
        "CopyFolderPath",
        later!("Copy the path of the folder it is in"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::Folder),
    ),
    command(
        "CopyQuotedPath",
        later!("Copy the path in quotes"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::Quoted),
    ),
    command(
        "CopyFileUrl",
        later!("Copy the path as a file URL"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::Url),
    ),
    command(
        "CopySlashPath",
        later!("Copy the path with forward slashes"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::Slashes),
    ),
    command(
        "CopyRelativePath",
        later!("Copy the path from the folder of the other pane"),
        Glyph::Copy,
        &[],
        || Message::CopyPath(PathForm::FromOther),
    ),
    command(
        "MakeLink",
        later!("Make a link"),
        Glyph::Forward,
        &[],
        || Message::MakeLinks,
    ),
    command(
        "SetDate",
        later!("Change the date…"),
        Glyph::Pencil,
        &[],
        || Message::AskDate,
    ),
    command(
        "ShowLinkTarget",
        later!("Show what the link leads to"),
        Glyph::Forward,
        &[],
        || Message::ShowTarget,
    ),
    command(
        "DeleteItems",
        if WINDOWS {
            later!("Move to Recycle Bin")
        } else {
            later!("Move to Trash")
        },
        Glyph::Trash,
        by_system(&["f8", "cmd-backspace"], &["f8", "delete", "cmd-backspace"]),
        || Message::Trash,
    ),
    command(
        "DeletePermanently",
        later!("Delete permanently…"),
        Glyph::Close,
        by_system(
            &["cmd-alt-backspace", "shift-f8"],
            &["shift-delete", "shift-f8"],
        ),
        || Message::Delete,
    ),
    command(
        "ExtractHere",
        later!("Extract here"),
        Glyph::Archive,
        &[],
        || Message::Extract,
    ),
    command(
        "CompressZip",
        later!("Compress"),
        Glyph::Archive,
        &[],
        || Message::Compress,
    ),
    command(
        "CompressAs",
        later!("Compress as…"),
        Glyph::Archive,
        &[],
        || Message::CompressAs,
    ),
    command(
        "CompressWithPassword",
        later!("Compress with password…"),
        Glyph::Lock,
        &[],
        || Message::CompressLocked,
    ),
    command(
        "EncryptFiles",
        later!("Encrypt…"),
        Glyph::Lock,
        &[],
        || Message::Encrypt,
    ),
    command(
        "DecryptFiles",
        later!("Decrypt…"),
        Glyph::Lock,
        &[],
        || Message::Decrypt,
    ),
    command(
        "SplitFile",
        later!("Split into parts…"),
        Glyph::Copy,
        &[],
        || Message::SplitFile,
    ),
    command(
        "JoinFiles",
        later!("Join the parts"),
        Glyph::Copy,
        &[],
        || Message::JoinFiles,
    ),
    command(
        "ResizePictures",
        later!("Resize and convert pictures…"),
        Glyph::Pictures,
        &[],
        || Message::RemakePictures,
    ),
    command(
        "CompareFiles",
        later!("Compare files"),
        Glyph::Panes,
        &[],
        || Message::CompareFiles,
    ),
    command(
        "ShowChecksums",
        later!("Checksums…"),
        Glyph::Check,
        &["cmd-shift-k"],
        || Message::Checksums,
    ),
    command("ShowTags", later!("Tags…"), Glyph::Tag, &[], || {
        Message::ChooseTags
    }),
    command(
        "ShowProperties",
        later!("Properties"),
        Glyph::Info,
        by_system(&["cmd-i"], &["alt-enter", "cmd-i"]),
        || Message::Properties,
    ),
    command("Undo", later!("Undo"), Glyph::Undo, &["cmd-z"], || {
        Message::Undo
    }),
    command(
        "Redo",
        later!("Redo"),
        Glyph::Redo,
        &["cmd-shift-z"],
        || Message::Redo,
    ),
    command(
        "MarkAll",
        later!("Select all"),
        Glyph::Check,
        &["cmd-a"],
        || Message::SelectAll,
    ),
    command(
        "ClearSelection",
        later!("Select nothing"),
        Glyph::Dash,
        &[],
        || Message::ClearSelection,
    ),
    command(
        "ToggleMark",
        later!("Mark the file and go to the next"),
        Glyph::Check,
        &["space", "shift-space"],
        || Message::MarkFile,
    ),
    command(
        "SelectByMask",
        later!("Select by a pattern…"),
        Glyph::Check,
        by_system(&["cmd-alt-s"], &["alt-s"]),
        || Message::AskMask { selects: true },
    ),
    command(
        "DeselectByMask",
        later!("Deselect by a pattern…"),
        Glyph::Dash,
        by_system(&["cmd-alt-shift-s"], &["alt-d"]),
        || Message::AskMask { selects: false },
    ),
    command(
        "SelectByExtension",
        later!("Select all with the same extension"),
        Glyph::Check,
        by_system(&["cmd-alt-e"], &["alt-e"]),
        || Message::SelectExtension,
    ),
    command(
        "InvertSelection",
        later!("Invert the selection"),
        Glyph::Check,
        by_system(&["cmd-alt-i"], &["alt-i"]),
        || Message::InvertSelection,
    ),
    command(
        "GoBack",
        later!("Back"),
        Glyph::Back,
        by_system(&["cmd-[", "cmd-left"], &["alt-left", "cmd-[", "cmd-left"]),
        || Message::Back,
    ),
    command(
        "GoForward",
        later!("Forward"),
        Glyph::Forward,
        by_system(
            &["cmd-]", "cmd-right"],
            &["alt-right", "cmd-]", "cmd-right"],
        ),
        || Message::Forward,
    ),
    command(
        "GoBackTo",
        later!("Go back to…"),
        Glyph::Back,
        &[],
        || Message::ListSteps(Travel::Back),
    ),
    command(
        "GoForwardTo",
        later!("Go forward to…"),
        Glyph::Forward,
        &[],
        || Message::ListSteps(Travel::Forward),
    ),
    command(
        "GoParent",
        later!("Parent folder"),
        Glyph::Folder,
        by_system(&["cmd-up"], &["backspace", "alt-up", "cmd-up"]),
        || Message::Up,
    ),
    command(
        "GoToPath",
        later!("Go to a path…"),
        Glyph::Folder,
        &["cmd-l"],
        || Message::TypePath,
    ),
    command(
        "JumpToFolder",
        later!("Go to a folder that you use often"),
        Glyph::Folder,
        &["cmd-j"],
        || Message::OpenPalette { folders: true },
    ),
    command(
        "FocusSearch",
        later!("Search in this folder"),
        Glyph::Search,
        &["cmd-f"],
        || Message::FocusFilter,
    ),
    command(
        "ShowSearch",
        later!("Search in all folders below…"),
        Glyph::Search,
        &["cmd-shift-f"],
        || Message::OpenSearch,
    ),
    command(
        "ListAllFiles",
        later!("Show the files of all folders below"),
        Glyph::Layers,
        &[],
        || Message::ListAll,
    ),
    command(
        "SaveSearch",
        later!("Save the search…"),
        Glyph::Star,
        &[],
        || Message::Saved(SavedAct::Save),
    ),
    command(
        "StopSearch",
        later!("Stop the search"),
        Glyph::Stop,
        &[],
        || Message::StopSearch,
    ),
    command(
        "ShowDuplicates",
        later!("Find duplicates…"),
        Glyph::Copy,
        &["cmd-shift-u"],
        || Message::FindDuplicates,
    ),
    command(
        "ShowEmptyFolders",
        later!("Find empty folders…"),
        Glyph::Folder,
        &[],
        || Message::FindEmptyFolders,
    ),
    command(
        "ShowDiskSpace",
        later!("Disk space…"),
        Glyph::Disk,
        &["cmd-shift-s"],
        || Message::DiskSpace,
    ),
    command(
        "ShowCompare",
        later!("Compare folders…"),
        Glyph::Panes,
        &["cmd-shift-d"],
        || Message::CompareFolders,
    ),
    command(
        "ShowFileHistory",
        later!("History of the file…"),
        Glyph::Branch,
        &["cmd-shift-l"],
        || Message::OpenHistory,
    ),
    command(
        "ShowGit",
        later!("Git…"),
        Glyph::Branch,
        &["cmd-shift-g"],
        || Message::OpenGit,
    ),
    command(
        "ShowTrash",
        if WINDOWS {
            later!("Show the Recycle Bin")
        } else {
            later!("Show the Trash")
        },
        Glyph::Trash,
        &[],
        || Message::OpenTrash,
    ),
    command(
        "ShowRecent",
        later!("Show recent files and folders"),
        Glyph::Clock,
        &[],
        || Message::OpenRecent,
    ),
    command(
        "ShowShelf",
        later!("Show the shelf"),
        Glyph::Shelf,
        &["cmd-shift-e"],
        || Message::OpenShelf,
    ),
    command(
        "AddToShelf",
        later!("Add to the shelf"),
        Glyph::Shelf,
        &[],
        || Message::PutOnShelf,
    ),
    command(
        "ShowReplace",
        later!("Replace text…"),
        Glyph::Pencil,
        &["cmd-shift-h"],
        || Message::ReplaceText,
    ),
    command(
        "CalculateFolderSizes",
        later!("Count folder sizes, or stop"),
        Glyph::Sort,
        &[],
        || Message::CountFolders,
    ),
    command(
        "ViewList",
        later!("Show as a list"),
        Glyph::List,
        &["cmd-1"],
        || Message::Show(Mode::List),
    ),
    command(
        "ViewGrid",
        later!("Show as a grid"),
        Glyph::Grid,
        &["cmd-2"],
        || Message::Show(Mode::Grid),
    ),
    command(
        "ViewColumns",
        later!("Show as columns"),
        Glyph::Columns,
        &["cmd-3"],
        || Message::Show(Mode::Columns),
    ),
    command(
        "SortByName",
        later!("Sort by name"),
        Glyph::Sort,
        &[],
        || Message::Sort(SortKey::Name),
    ),
    command(
        "SortByDate",
        later!("Sort by date"),
        Glyph::Sort,
        &[],
        || Message::Sort(SortKey::Modified),
    ),
    command(
        "SortBySize",
        later!("Sort by size"),
        Glyph::Sort,
        &[],
        || Message::Sort(SortKey::Size),
    ),
    command(
        "ToggleHidden",
        later!("Show or hide hidden files"),
        Glyph::Eye,
        by_system(&["cmd-shift-."], &["cmd-h"]),
        || Message::ToggleHidden,
    ),
    command(
        "ToggleGroups",
        later!("Show or hide the buttons for types"),
        Glyph::Eye,
        &[],
        || Message::ToggleGroups,
    ),
    command(
        "ToggleOwnView",
        later!("Keep a view for this folder, or go back to that of all folders"),
        Glyph::Grid,
        &[],
        || Message::ToggleOwnView,
    ),
    command(
        "ChooseColumns",
        later!("Choose the columns of the list"),
        Glyph::List,
        &[],
        || Message::AskFacts(None),
    ),
    command("NewTab", later!("New tab"), Glyph::Plus, &["cmd-t"], || {
        Message::NewTab
    }),
    command(
        "CloseTab",
        later!("Close this tab"),
        Glyph::Close,
        &["cmd-w"],
        || Message::CloseThisTab,
    ),
    command(
        "ReopenTab",
        later!("Reopen closed tab"),
        Glyph::Undo,
        &["cmd-shift-t"],
        || Message::ReopenTab,
    ),
    command("PinTab", later!("Pin this tab"), Glyph::Pin, &[], || {
        Message::OnTab(None, TabAct::Pin)
    }),
    command(
        "UnpinTab",
        later!("Unpin this tab"),
        Glyph::Pin,
        &[],
        || Message::OnTab(None, TabAct::Unpin),
    ),
    command(
        "BackToPinnedFolder",
        later!("Back to the pinned folder"),
        Glyph::Folder,
        &[],
        || Message::OnTab(None, TabAct::GoHome),
    ),
    command(
        "CloseOtherTabs",
        later!("Close the other tabs"),
        Glyph::Close,
        &[],
        || Message::OnTab(None, TabAct::CloseOthers),
    ),
    command(
        "CloseTabsRight",
        later!("Close the tabs to the right"),
        Glyph::Close,
        &[],
        || Message::OnTab(None, TabAct::CloseRight),
    ),
    command(
        "TogglePanes",
        later!("Two panes or one"),
        Glyph::Panes,
        &["cmd-\\"],
        || Message::TogglePanes,
    ),
    command(
        "SwitchPane",
        later!("Go to the other pane"),
        Glyph::Panes,
        &[],
        || Message::SwitchPane,
    ),
    command(
        "SwapPanes",
        later!("Swap the two panes"),
        Glyph::Panes,
        &["cmd-u"],
        || Message::SwapPanes,
    ),
    command(
        "SyncPanes",
        later!("Browse both panes together or apart"),
        Glyph::Link,
        &[],
        || Message::SyncPanes,
    ),
    command(
        "ToggleTerminal",
        later!("Open or close the terminal"),
        Glyph::Terminal,
        by_system(&["ctrl-`", "f9"], &["cmd-`", "f9"]),
        || Message::ToggleTerminal,
    ),
    command(
        "ToggleSidebar",
        later!("Show or hide the sidebar"),
        Glyph::Sidebar,
        &["cmd-b"],
        || Message::ToggleSidebar,
    ),
    command(
        "TogglePreviewPanel",
        later!("Show or hide the details"),
        Glyph::Details,
        &[],
        || Message::ToggleDetails,
    ),
    command(
        "AddFavorite",
        later!("Add to Favourites, or remove"),
        Glyph::Star,
        &["cmd-d"],
        || Message::ToggleFavourite(None),
    ),
    command(
        "OpenSettings",
        later!("Settings"),
        Glyph::Settings,
        &["cmd-,"],
        || Message::OpenSettings,
    ),
    command(
        "OpenShortcuts",
        later!("Keyboard shortcuts"),
        Glyph::Keyboard,
        &[],
        || Message::OpenShortcuts,
    ),
    command(
        "OpenOwnCommands",
        later!("Your own commands"),
        Glyph::Run,
        &[],
        || Message::OpenOwnCommands,
    ),
    command("EditTags", later!("Edit tags…"), Glyph::Tag, &[], || {
        Message::EditTags(TagEdit::List)
    }),
    command(
        "ClearFolderHistory",
        later!("Forget the folders that you use often"),
        Glyph::Close,
        &[],
        || Message::ForgetFolders,
    ),
    command(
        "OpenPalette",
        later!("All commands"),
        Glyph::Command,
        &["cmd-p", "cmd-shift-p"],
        || Message::OpenPalette { folders: false },
    ),
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use organza::Key;

    use super::*;

    #[test]
    fn every_command_has_a_name_an_id_and_keys_of_its_own() {
        let (mut ids, mut names, mut keys) = (HashSet::new(), HashSet::new(), HashSet::new());
        for command in COMMANDS {
            assert!(ids.insert(command.id), "{}", command.id);
            assert!(names.insert(command.english()), "{}", command.english());
            for key in command.keys {
                let read = key.parse::<Key>().map(|key| key.to_string());
                let read = read.expect("a key");
                assert!(keys.insert(read), "{key} of {}", command.id);
            }
        }
    }

    /// A new command goes here, or into `Message::takes_files`.
    #[test]
    fn every_command_takes_files_or_is_known_not_to() {
        let others = [
            "Undo",
            "Redo",
            "MarkAll",
            "ClearSelection",
            "ToggleMark",
            "SelectByMask",
            "DeselectByMask",
            "SelectByExtension",
            "InvertSelection",
            "GoBack",
            "GoForward",
            "GoBackTo",
            "GoForwardTo",
            "GoParent",
            "GoToPath",
            "JumpToFolder",
            "FocusSearch",
            "SaveSearch",
            "StopSearch",
            "ShowTrash",
            "ShowRecent",
            "ShowShelf",
            "ViewList",
            "ViewGrid",
            "ViewColumns",
            "SortByName",
            "SortByDate",
            "SortBySize",
            "ToggleHidden",
            "ToggleGroups",
            "ToggleOwnView",
            "ChooseColumns",
            "NewTab",
            "CloseTab",
            "ReopenTab",
            "PinTab",
            "UnpinTab",
            "BackToPinnedFolder",
            "CloseOtherTabs",
            "CloseTabsRight",
            "TogglePanes",
            "SwitchPane",
            "SwapPanes",
            "SyncPanes",
            "ToggleTerminal",
            "ToggleSidebar",
            "TogglePreviewPanel",
            "OpenSettings",
            "OpenShortcuts",
            "OpenOwnCommands",
            "EditTags",
            "ClearFolderHistory",
            "OpenPalette",
        ];
        let others: HashSet<_> = others.into_iter().collect();
        let mut known = HashSet::new();
        for command in COMMANDS {
            let takes = (command.message)().takes_files();
            assert!(takes != others.contains(command.id), "{}", command.id);
            known.insert(command.id);
        }
        assert!(others.is_subset(&known));
        assert!(Message::Run("a program".into()).takes_files());
    }
}
