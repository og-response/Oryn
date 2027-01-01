use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use organza::{Key, NodeId, Point, PressEvent, Ui};
use organza_files::SortKey;
use oryn_words::Language;

use crate::carry::Goal;
use crate::contents::Way;
use crate::folder::{Place, Travel};
use crate::group::Group;
use crate::location::Location;
use crate::measures::Fact;
use crate::pack::{Format, Level};
use crate::palette::InPalette;
use crate::path_form::PathForm;
use crate::programs::ProgramEdit;
use crate::quick::Act;
use crate::remake::Reshape;
use crate::rename::Letters;
use crate::saved::SavedAct;
use crate::search::Flag;
use crate::settings::{Comparer, Setting, Turn};
use crate::settings_panel::Section;
use crate::shortcuts::Keymap;
use crate::shortcuts_dialog::ShortcutEdit;
use crate::tab_act::TabAct;
use crate::tags_dialog::TagEdit;
use crate::utility::Press;
use crate::view::{Mode, RowHeight};
use crate::work::Choice;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Message {
    Visit(Location),
    Back,
    Forward,
    HoldStep(Option<Travel>),
    ListSteps(Travel),
    GoSteps(Travel, usize),
    Up,
    NewTab,
    PickTab(usize),
    CloseTab(usize),
    CloseThisTab,
    ReopenTab,
    OnTab(Option<usize>, TabAct),
    TabMenu {
        index: usize,
        at: Point,
    },
    Show(Mode),
    Sort(SortKey),
    RowHeight(RowHeight),
    IconSize(f32),
    ToggleSidebar,
    ToggleDetails,
    ToggleHidden,
    ToggleGroups,
    OwnView(bool),
    AskFacts(Option<Point>),
    TurnFact(Fact),
    ToggleOwnView,
    TurnGroup(Group),
    ToggleFavourite(Option<Place>),
    PlaceMenu {
        path: Location,
        at: Point,
    },
    TogglePanes,
    Activate(NodeId),
    InPane(NodeId, Box<Message>),
    OfMenu(Box<Message>),
    SwitchPane,
    SwapPanes,
    SyncPanes,
    ToggleTerminal,
    TerminalEnded(Option<String>),
    ToggleViewPanel,
    ClosePanel,
    OpenSettings,
    CloseSettings,
    Section(Section),
    Set(Setting),
    ChooseBackdrop,
    Turn(Turn),
    CompareWith(Comparer),
    TypeEditor,
    KeepEditor,
    OpenWith,
    OpenInEditor,
    TakeProgram(String),
    OwnCommand,
    TypeCommand,
    KeepCommand,
    Speak(Option<Language>),
    Press {
        tile: Option<NodeId>,
        press: PressEvent,
        held: bool,
    },
    Grab,
    Release,
    Carry(Point),
    CarryOut,
    Over(Option<Goal>),
    PutDown {
        goal: Goal,
        moves: bool,
    },
    TakeIn {
        goal: Goal,
        files: Vec<PathBuf>,
    },
    Step {
        step: Step,
        extend: bool,
    },
    Open,
    QuickView,
    CloseQuickView,
    QuickStep {
        forward: bool,
    },
    QuickWay(Way),
    QuickScroll(Reach),
    QuickOpen,
    Quick(Act),
    QuickEdit(Edit),
    CompareFiles,
    NewFolder,
    NewFile,
    CopyPath(PathForm),
    Gather,
    Duplicate,
    MakeLinks,
    AskDate,
    CopyContents,
    PasteAsFile,
    ShowTarget,
    Rename,
    Copy {
        moves: bool,
    },
    Paste {
        moves: bool,
    },
    Send {
        moves: bool,
    },
    Extract,
    Compress,
    CompressAs,
    CompressLocked,
    Encrypt,
    Decrypt,
    SplitFile,
    PartSize(u64),
    JoinFiles,
    RemakePictures,
    Reshape(Reshape),
    PackFormat(Format),
    PackLevel(Level),
    Trash,
    Properties,
    OpenTags(Point),
    CloseTags,
    ToggleTag(String),
    Delete,
    Undo,
    Redo,
    UndoThis,
    ShowTroubles,
    Stop,
    Pause(bool),
    PauseWork(u64, bool),
    StopWork(u64),
    ShowWorks,
    TryAgain,
    Update,
    Retype,
    Letters(Letters),
    Number(bool),
    Right(u32),
    RightsInside,
    Choose {
        row: Option<Rc<Cell<usize>>>,
        choice: Choice,
    },
    Browse,
    CheckCopy,
    Confirm,
    Cancel,
    SelectAll,
    ClearSelection,
    InvertSelection,
    SelectExtension,
    AskMask {
        selects: bool,
    },
    MarkFile,
    Escape,
    LeaveFilter,
    Filter(String),
    FocusFilter,
    FocusFiles,
    TypePath,
    RetypePath,
    GoToPath,
    GiveUp,
    OpenSearch,
    ListAll,
    Flip(Flag),
    StopSearch,
    ShowInFolder,
    Saved(SavedAct),
    ChooseTags,
    OpenPalette {
        folders: bool,
    },
    InPalette(InPalette),
    ForgetFolders,
    Run(String),
    StopProgram(u64),
    OpenShortcuts,
    Shortcut(ShortcutEdit),
    OpenOwnCommands,
    Program(ProgramEdit),
    EditTags(TagEdit),
    Checksums,
    FindDuplicates,
    FindEmptyFolders,
    DiskSpace,
    CompareFolders,
    ReplaceText,
    OpenGit,
    OpenTrash,
    OpenRecent,
    OpenShelf,
    PutOnShelf,
    OpenHistory,
    CountFolders,
    InUtility(Press),
}

impl Message {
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
                | Message::ReopenTab
                | Message::Show(_)
                | Message::ToggleHidden
                | Message::ToggleGroups
                | Message::ToggleOwnView
                | Message::AskFacts(_)
                | Message::TogglePanes
                | Message::ToggleTerminal
                | Message::OpenSettings
                | Message::OpenPalette { .. }
                | Message::OpenSearch
                | Message::ListAll
        )
    }

    fn changes_files(&self) -> bool {
        matches!(
            self,
            Message::NewFolder
                | Message::NewFile
                | Message::Gather
                | Message::Duplicate
                | Message::MakeLinks
                | Message::AskDate
                | Message::CopyContents
                | Message::PasteAsFile
                | Message::Rename
                | Message::Copy { .. }
                | Message::Paste { .. }
                | Message::Send { .. }
                | Message::Extract
                | Message::Compress
                | Message::CompressAs
                | Message::CompressLocked
                | Message::Encrypt
                | Message::Decrypt
                | Message::SplitFile
                | Message::JoinFiles
                | Message::RemakePictures
                | Message::Trash
                | Message::Delete
                | Message::Properties
                | Message::Undo
                | Message::Redo
                | Message::UndoThis
                | Message::TryAgain
                | Message::ChooseTags
                | Message::Run(_)
        )
    }

    pub fn works_in_archive(&self) -> bool {
        match self {
            Message::Copy { moves } | Message::Send { moves } => !moves,
            Message::Undo | Message::Redo | Message::UndoThis | Message::TryAgain => true,
            Message::OpenTags(_) | Message::ToggleTag(_) | Message::ToggleFavourite(None) => false,
            Message::CompareFiles | Message::OpenSearch | Message::CopyPath(_) => false,
            Message::ListAll | Message::PutOnShelf => false,
            Message::Checksums | Message::FindDuplicates | Message::FindEmptyFolders => false,
            Message::DiskSpace | Message::CountFolders | Message::CompareFolders => false,
            Message::ShowTarget | Message::OpenWith | Message::OpenInEditor => false,
            Message::ReplaceText | Message::OpenGit | Message::OpenHistory => false,
            other => !other.changes_files(),
        }
    }

    /// Whether it needs files on this computer, so that it does nothing in a folder
    /// on a server so far. [`Message::Open`] opens folders there, so it looks itself.
    pub fn needs_files_here(&self) -> bool {
        let undo = matches!(
            self,
            Message::Undo | Message::Redo | Message::UndoThis | Message::TryAgain
        );
        let more = matches!(
            self,
            Message::QuickView
                | Message::CompareFiles
                | Message::OpenSearch
                | Message::Checksums
                | Message::FindDuplicates
                | Message::FindEmptyFolders
                | Message::DiskSpace
                | Message::CountFolders
                | Message::CompareFolders
                | Message::ReplaceText
                | Message::OpenGit
                | Message::OpenHistory
                | Message::OpenTags(_)
                | Message::ToggleTag(_)
                | Message::ToggleFavourite(None)
                | Message::ListAll
                | Message::OpenWith
                | Message::OpenInEditor
                | Message::ShowTarget
                | Message::PutOnShelf
                | Message::SyncPanes
                | Message::OwnView(_)
                | Message::ToggleOwnView
        );
        more || (self.changes_files() && !undo)
    }

    /// Whether it acts on the selected files or on the open folder.
    pub fn takes_files(&self) -> bool {
        !self.works_in_archive()
            || matches!(
                self,
                Message::Open
                    | Message::QuickView
                    | Message::ShowInFolder
                    | Message::Copy { .. }
                    | Message::Send { .. }
            )
    }

    pub fn in_pane(self, list: NodeId) -> Message {
        Message::InPane(list, Box::new(self))
    }

    pub fn is_new(&self) -> bool {
        !matches!(
            self,
            Message::Grab
                | Message::Release
                | Message::Carry(_)
                | Message::CarryOut
                | Message::Over(_)
                | Message::ShowTroubles
                | Message::Pause(_)
                | Message::PauseWork(..)
                | Message::StopWork(_)
                | Message::ShowWorks
                | Message::TerminalEnded(_)
        )
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Begin,
    Typed,
    Save,
    Stop,
    Discard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    PageUp,
    PageDown,
    Start,
    End,
}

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

    pub fn sends(&self, message: Message) -> impl FnMut(&mut Ui, NodeId) + 'static {
        let inbox = self.clone();
        move |ui, _| inbox.send(ui, message.clone())
    }
}

pub(crate) fn for_key(keys: &Keymap, key: &Key) -> Option<Message> {
    of_the_cursor(key).or_else(|| keys.message(key))
}

fn of_the_cursor(key: &Key) -> Option<Message> {
    if key.command || key.option || key.control {
        return None;
    }
    let step = match key.name.as_str() {
        "escape" => return Some(Message::Escape),
        "left" => Step::Left,
        "right" => Step::Right,
        "up" => Step::Up,
        "down" => Step::Down,
        "pageup" => Step::PageUp,
        "pagedown" => Step::PageDown,
        "home" => Step::First,
        "end" => Step::Last,
        _ => return None,
    };
    Some(Message::Step {
        step,
        extend: key.shift,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::MAC;

    fn message(key: &str) -> Option<Message> {
        for_key(&Keymap::default(), &key.parse().expect("a key"))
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
        assert_eq!(message("cmd-shift-d"), Some(Message::CompareFolders));
        assert_eq!(message("cmd-shift-g"), Some(Message::OpenGit));
        assert_eq!(message("cmd-shift-l"), Some(Message::OpenHistory));
        assert_eq!(message("cmd-shift-h"), Some(Message::ReplaceText));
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
            assert_eq!(for_key(&Keymap::default(), &key), Some(right));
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
            let shifted = match key {
                "delete" if !MAC => Some(Message::Delete),
                "cmd-h" => Some(Message::ReplaceText),
                _ => None,
            };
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
