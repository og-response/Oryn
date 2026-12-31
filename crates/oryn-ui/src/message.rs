//! What the user asks for. Handlers only send messages and the window reads
//! them, so one place changes the state.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use organza::{Key, NodeId, Point, PressEvent, Ui};
use organza_files::SortKey;
use oryn_words::Language;

use crate::carry::Goal;
use crate::contents::Way;
use crate::folder::Place;
use crate::pack::{Format, Level};
use crate::quick::Act;
use crate::rename::Letters;
use crate::search::Flag;
use crate::settings::{Comparer, ToolbarPlace};
use crate::system::MAC;
use crate::utility::Press;
use crate::view::{Mode, RowHeight};
use crate::work::Choice;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Message {
    /// Go to the folder with this path.
    Visit(String),
    Back,
    Forward,
    /// Go to the folder that holds this one.
    Up,
    NewTab,
    PickTab(usize),
    CloseTab(usize),
    CloseThisTab,
    Show(Mode),
    Sort(SortKey),
    RowHeight(RowHeight),
    /// The width of a picture in the grid, in logical pixels.
    IconSize(f32),
    ToggleSidebar,
    ToggleDetails,
    /// Show the files that the system hides, or keep them out of sight.
    ShowHidden(bool),
    ToggleHidden,
    /// Add the folder to the Favourites in the sidebar, or take it away. Without
    /// one it is the selected folder, or else the open one.
    ToggleFavourite(Option<Place>),
    /// Open the menu of the favourite with this path.
    PlaceMenu {
        path: String,
        at: Point,
    },
    TogglePanes,
    /// Make the pane with this list of files active, if it is on the screen.
    Activate(NodeId),
    /// The same, and then do this in it. In a pane that is hidden by now, nothing.
    InPane(NodeId, Box<Message>),
    SwitchPane,
    ToggleTerminal,
    TerminalEnded(Option<String>),
    ToggleViewPanel,
    ClosePanel,
    OpenSettings,
    CloseSettings,
    /// Look for updates of Oryn, or stop that.
    ToggleUpdates,
    /// Compare files with this, or show the field for a command of the user.
    CompareWith(Comparer),
    OwnCommand,
    /// The command in the field changed, or is to be kept.
    TypeCommand,
    KeepCommand,
    /// Put the buttons of the toolbar there.
    /// Another language, or that of the system.
    Speak(Option<Language>),
    PlaceToolbar(ToolbarPlace),
    /// Show the shortcuts on those buttons, or no longer.
    ToggleShortcuts,
    /// Give each of two panes a path of its own, or both the one at the top.
    TogglePanePaths,
    ToggleFolderSizes,
    /// A press on a tile of the files, or beside them. When it is `held`, a
    /// release or a drag follows.
    Press {
        tile: Option<NodeId>,
        press: PressEvent,
        held: bool,
    },
    /// The button was let go where it was pressed.
    Release,
    /// The files that a press took hold of are dragged, and are here now.
    Carry(Point),
    /// They left the window, and may go on as files for other applications.
    CarryOut,
    /// Files are over this place now, or over none.
    Over(Option<Goal>),
    /// The files that a press took hold of were let go here.
    PutDown {
        goal: Goal,
        moves: bool,
    },
    /// Files from another application were let go here.
    TakeIn {
        goal: Goal,
        files: Vec<PathBuf>,
    },
    /// Move the cursor, and stretch the selection to it if `extend`.
    Step {
        step: Step,
        extend: bool,
    },
    /// Go to the selected folder, or open the selected files.
    Open,
    /// Show what is in the selected file.
    QuickView,
    CloseQuickView,
    /// Go on to the next file in Quick View, or back to the one before.
    QuickStep {
        forward: bool,
    },
    /// Show the file in Quick View this way, or no more.
    QuickWay(Way),
    QuickScroll(Reach),
    /// Open the file in Quick View.
    QuickOpen,
    Quick(Act),
    /// Compare the two selected files.
    CompareFiles,
    /// Ask for the name of a new folder, or for new names for the selected files.
    NewFolder,
    Rename,
    /// Hold the selected files for Paste, which moves them if `moves`.
    Copy {
        moves: bool,
    },
    Paste {
        moves: bool,
    },
    /// Ask for the folder to copy or move the selected files to.
    Send {
        moves: bool,
    },
    Extract,
    Compress,
    CompressAs,
    PackFormat(Format),
    PackLevel(Level),
    Trash,
    /// Show what the selected files are.
    Properties,
    /// Show the tags of the selected files in a panel at this point.
    OpenTags(Point),
    CloseTags,
    /// Give the selected files the tag with this name, or take it away.
    ToggleTag(String),
    /// Ask whether to delete the selected files for good.
    Delete,
    Undo,
    /// Undo what the row at the bottom speaks of.
    UndoThis,
    /// List what could not be done of what the row at the bottom speaks of.
    ShowTroubles,
    /// Stop what the host does.
    Stop,
    /// Go on with the update of Oryn.
    Update,
    /// What stands in a field of the dialog changed.
    Retype,
    Letters(Letters),
    Number(bool),
    /// Give the files in Properties this right, or take it away.
    Right(u32),
    /// Change what is in the folders too, or leave it.
    RightsInside,
    /// What happens to a file whose name is taken: the one that `row` shows
    /// when the message is heard, or all of them.
    Choose {
        row: Option<Rc<Cell<usize>>>,
        choice: Choice,
    },
    /// Choose the folder in the dialog of the system.
    Browse,
    /// Do what the dialog is for, or close it without.
    Confirm,
    Cancel,
    SelectAll,
    ClearSelection,
    /// Leave the search, or else clear the selection.
    Escape,
    /// The text of the search field changed.
    Filter(String),
    FocusFilter,
    /// Go on with the files, from the search.
    FocusFiles,
    /// Type a path in place of the one that is shown.
    TypePath,
    /// The path in that field changed.
    RetypePath,
    /// Open the folder with that path.
    GoToPath,
    /// Ask what to search for in the open folder and in all below it.
    OpenSearch,
    /// Turn an option of that dialog on or off.
    Flip(Flag),
    /// Stop the search whose results are shown.
    StopSearch,
    /// Go to the folder that the selected result is in.
    ShowInFolder,
    Checksums,
    FindDuplicates,
    FindEmptyFolders,
    DiskSpace,
    CountFolders,
    InUtility(Press),
}

impl Message {
    /// Whether a key does this too while a path is typed. All else is for the files,
    /// so its keys do nothing in the field, and its buttons end the field first.
    pub fn works_beside_path(&self) -> bool {
        matches!(
            self,
            Message::TypePath
                | Message::RetypePath
                | Message::GoToPath
                | Message::Escape
                | Message::FocusFilter
                | Message::NewTab
                | Message::CloseThisTab
                | Message::Show(_)
                | Message::ToggleHidden
                | Message::TogglePanes
                | Message::ToggleTerminal
                | Message::OpenSettings
                | Message::OpenSearch
        )
    }

    /// Whether it changes files, or gets them ready for that. It does nothing in
    /// the results of a search, as all of it takes the files of one folder. Where
    /// files that are dragged come from and go to is not always the pane in front,
    /// so [`Message::PutDown`] and [`Message::TakeIn`] look at that themselves.
    pub fn changes_files(&self) -> bool {
        matches!(
            self,
            Message::NewFolder
                | Message::Rename
                | Message::Copy { .. }
                | Message::Paste { .. }
                | Message::Send { .. }
                | Message::Extract
                | Message::Compress
                | Message::CompressAs
                | Message::Trash
                | Message::Delete
                | Message::Properties
                | Message::Undo
                | Message::UndoThis
        )
    }

    pub fn works_in_archive(&self) -> bool {
        match self {
            Message::Copy { moves } | Message::Send { moves } => !moves,
            Message::Undo | Message::UndoThis => true,
            Message::OpenTags(_) | Message::ToggleTag(_) | Message::ToggleFavourite(None) => false,
            Message::CompareFiles | Message::OpenSearch => false,
            Message::Checksums | Message::FindDuplicates | Message::FindEmptyFolders => false,
            Message::DiskSpace | Message::CountFolders => false,
            other => !other.changes_files(),
        }
    }

    /// The message for the pane with this list of files. What speaks of a node
    /// or an index of a pane needs it, as another one may be active by then.
    pub fn in_pane(self, list: NodeId) -> Message {
        Message::InPane(list, Box::new(self))
    }

    /// Whether the user does something with it, and not only goes on with the
    /// press before or looks closer at what the row at the bottom says.
    pub fn is_new(&self) -> bool {
        !matches!(
            self,
            Message::Release
                | Message::Carry(_)
                | Message::CarryOut
                | Message::Over(_)
                | Message::ShowTroubles
                | Message::TerminalEnded(_)
        )
    }
}

/// Where a key moves the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

/// How far a key scrolls Quick View.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    PageUp,
    PageDown,
    Start,
    End,
}

/// The messages that wait for the window: until the next frame, or until a key
/// or a folder comes before it.
#[derive(Clone, Default)]
pub(crate) struct Inbox(Rc<RefCell<VecDeque<Message>>>);

impl Inbox {
    pub fn send(&self, ui: &mut Ui, message: Message) {
        self.0.borrow_mut().push_back(message);
        ui.request_frame();
    }

    pub fn next(&self) -> Option<Message> {
        self.0.borrow_mut().pop_front()
    }

    /// A click handler that sends `message`.
    pub fn sends(&self, message: Message) -> impl FnMut(&mut Ui, NodeId) + 'static {
        let inbox = self.clone();
        move |ui, _| inbox.send(ui, message.clone())
    }
}

/// The message of a key that nothing with the focus used.
pub(crate) fn for_key(key: &Key) -> Option<Message> {
    // macOS gives a letter in upper case while Shift is held.
    let key = &Key {
        name: key.name.to_lowercase(),
        ..key.clone()
    };
    if is_control(key) && key.name == "`" {
        return Some(Message::ToggleTerminal);
    }
    let own = if MAC {
        on_the_mac(key)
    } else {
        off_the_mac(key)
    };
    own.or_else(|| on_every_system(key))
}

fn is_control(key: &Key) -> bool {
    let (control, other) = if MAC {
        (key.control, key.command)
    } else {
        (key.command, key.control)
    };
    control && !other && !key.shift && !key.option
}

/// What people press on macOS only.
fn on_the_mac(key: &Key) -> Option<Message> {
    if !key.command || key.control {
        return None;
    }
    match (key.option, key.shift, key.name.as_str()) {
        (true, false, "backspace") => Some(Message::Delete),
        // The character comes with its Shift: ">" on an American keyboard, ":" on a German one.
        (false, true, "." | ">" | ":") => Some(Message::ToggleHidden),
        _ => None,
    }
}

/// What people press on Windows and Linux, and on macOS for nothing or for something else.
fn off_the_mac(key: &Key) -> Option<Message> {
    let name = key.name.as_str();
    if key.shift || key.control {
        let delete = name == "delete" && !key.control && !key.command && !key.option;
        return delete.then_some(Message::Delete);
    }
    match (key.command, key.option, name) {
        (false, false, "delete") => Some(Message::Trash),
        (false, false, "backspace") | (false, true, "up") => Some(Message::Up),
        (false, true, "left") => Some(Message::Back),
        (false, true, "right") => Some(Message::Forward),
        (false, true, "enter") => Some(Message::Properties),
        (true, false, "x") => Some(Message::Copy { moves: true }),
        (true, false, "h") => Some(Message::ToggleHidden),
        _ => None,
    }
}

fn on_every_system(key: &Key) -> Option<Message> {
    let step = |step| {
        Some(Message::Step {
            step,
            extend: key.shift,
        })
    };
    let name = key.name.as_str();
    let moves = key.option;
    match (key.command, key.option || key.control) {
        (false, false) => match name {
            "left" => step(Step::Left),
            "right" => step(Step::Right),
            "up" => step(Step::Up),
            "down" => step(Step::Down),
            "pageup" => step(Step::PageUp),
            "pagedown" => step(Step::PageDown),
            "home" => step(Step::First),
            "end" => step(Step::Last),
            "enter" => Some(Message::Open),
            "escape" => Some(Message::Escape),
            "f2" => Some(Message::Rename),
            "f3" if !key.shift => Some(Message::QuickView),
            "f5" => Some(Message::Send { moves: false }),
            "f6" => Some(Message::Send { moves: true }),
            "f7" => Some(Message::NewFolder),
            "f8" if key.shift => Some(Message::Delete),
            "f8" => Some(Message::Trash),
            "f9" if !key.shift => Some(Message::ToggleTerminal),
            _ => None,
        },
        (true, false) if !key.shift => match name {
            "[" | "left" => Some(Message::Back),
            "]" | "right" => Some(Message::Forward),
            "up" => Some(Message::Up),
            "down" | "o" => Some(Message::Open),
            "a" => Some(Message::SelectAll),
            "f" => Some(Message::FocusFilter),
            "l" => Some(Message::TypePath),
            "t" => Some(Message::NewTab),
            "w" => Some(Message::CloseThisTab),
            "1" => Some(Message::Show(Mode::List)),
            "2" => Some(Message::Show(Mode::Grid)),
            "3" => Some(Message::Show(Mode::Columns)),
            "\\" => Some(Message::TogglePanes),
            "," => Some(Message::OpenSettings),
            "c" => Some(Message::Copy { moves: false }),
            "d" => Some(Message::ToggleFavourite(None)),
            "i" => Some(Message::Properties),
            "v" => Some(Message::Paste { moves }),
            "y" => Some(Message::QuickView),
            "z" => Some(Message::Undo),
            "backspace" => Some(Message::Trash),
            _ => None,
        },
        (true, false) if name == "n" => Some(Message::NewFolder),
        (true, false) if name == "f" => Some(Message::OpenSearch),
        (true, false) if name == "k" => Some(Message::Checksums),
        (true, false) if name == "u" => Some(Message::FindDuplicates),
        (true, false) if name == "s" => Some(Message::DiskSpace),
        // Where the Finder has it: the files that were copied move here.
        (true, true) if name == "v" && !key.control && !key.shift => Some(Message::Paste { moves }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(key: &str) -> Option<Message> {
        for_key(&key.parse().expect("a key"))
    }

    #[test]
    fn keys_give_their_messages_and_other_modifiers_give_none() {
        assert_eq!(
            message("down"),
            Some(Message::Step {
                step: Step::Down,
                extend: false
            })
        );
        assert_eq!(
            message("shift-home"),
            Some(Message::Step {
                step: Step::First,
                extend: true
            })
        );
        assert_eq!(message("cmd-up"), Some(Message::Up));
        assert_eq!(message("cmd-1"), Some(Message::Show(Mode::List)));
        assert_eq!(message("cmd-3"), Some(Message::Show(Mode::Columns)));
        assert_eq!(message("cmd-d"), Some(Message::ToggleFavourite(None)));
        assert_eq!(message("cmd-\\"), Some(Message::TogglePanes));
        assert_eq!(message("cmd-,"), Some(Message::OpenSettings));
        assert_eq!(message("cmd-l"), Some(Message::TypePath));
        for key in ["f3", "cmd-y"] {
            assert_eq!(message(key), Some(Message::QuickView));
            assert_eq!(message(&format!("shift-{key}")), None);
        }
        assert_eq!(message("cmd-shift-a"), None);
        assert_eq!(message("cmd-shift-n"), Some(Message::NewFolder));
        assert_eq!(message("cmd-f"), Some(Message::FocusFilter));
        assert_eq!(message("cmd-shift-f"), Some(Message::OpenSearch));
        assert_eq!(message("cmd-shift-k"), Some(Message::Checksums));
        assert_eq!(message("cmd-shift-u"), Some(Message::FindDuplicates));
        assert_eq!(message("cmd-shift-s"), Some(Message::DiskSpace));
        assert_eq!(message("cmd-alt-shift-f"), None);
        for (key, moves) in [("cmd-v", false), ("cmd-alt-v", true)] {
            assert_eq!(message(key), Some(Message::Paste { moves }));
        }
        assert_eq!(message("cmd-ctrl-v"), None);
        assert_eq!(message("cmd-shift-backspace"), None);
        assert_eq!(message("ctrl-down"), None);
        assert_eq!(message("cmd-i"), Some(Message::Properties));
    }

    #[test]
    fn control_opens_the_terminal_on_every_system() {
        let (own, other) = if MAC {
            ("ctrl", "cmd")
        } else {
            ("cmd", "ctrl")
        };
        assert_eq!(message(&format!("{own}-`")), Some(Message::ToggleTerminal));
        assert_eq!(message("f9"), Some(Message::ToggleTerminal));
        for key in [&format!("{other}-`"), "cmd-ctrl-`", "`", "shift-f9"] {
            assert_eq!(message(key), None, "{key}");
        }
    }

    #[test]
    fn a_letter_may_come_in_upper_case_with_shift() {
        for (name, right) in [("N", Message::NewFolder), ("F", Message::OpenSearch)] {
            let mut key: Key = "cmd-shift-n".parse().expect("a key");
            key.name = name.into();
            assert_eq!(for_key(&key), Some(right));
        }
    }

    #[test]
    fn windows_and_linux_have_keys_of_their_own() {
        for (key, right) in [
            ("delete", Message::Trash),
            ("backspace", Message::Up),
            ("alt-up", Message::Up),
            ("alt-left", Message::Back),
            ("alt-right", Message::Forward),
            ("cmd-x", Message::Copy { moves: true }),
            ("cmd-h", Message::ToggleHidden),
            ("alt-enter", Message::Properties),
        ] {
            assert_eq!(message(key), (!MAC).then_some(right), "{key}");
            let shifted = (key == "delete" && !MAC).then_some(Message::Delete);
            assert_eq!(message(&format!("shift-{key}")), shifted);
        }
    }

    #[test]
    fn files_are_deleted_for_good_only_with_another_key_held() {
        assert_eq!(message("f8"), Some(Message::Trash));
        assert_eq!(message("shift-f8"), Some(Message::Delete));
        assert_eq!(message("cmd-backspace"), Some(Message::Trash));
        let on_the_mac = MAC.then_some(Message::Delete);
        assert_eq!(message("cmd-alt-backspace"), on_the_mac);
        for key in ["cmd-shift-delete", "alt-shift-delete", "ctrl-shift-delete"] {
            assert_eq!(message(key), None, "{key}");
        }
    }
}
