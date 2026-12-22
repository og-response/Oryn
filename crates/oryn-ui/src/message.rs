//! What the user asks for. Handlers only send messages and the window reads
//! them, so one place changes the state.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use organza::{Key, NodeId, PressEvent, Ui};
use organza_files::SortKey;

use crate::view::{Mode, RowHeight};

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
    ToggleViewPanel,
    ClosePanel,
    /// A press on a tile of the file area, or beside them.
    Press(Option<NodeId>, PressEvent),
    /// Move the cursor, and stretch the selection to it if `extend`.
    Step {
        step: Step,
        extend: bool,
    },
    /// Open the selected folder.
    Open,
    SelectAll,
    ClearSelection,
    /// Leave the search, or else clear the selection.
    Escape,
    /// The text of the search field changed.
    Filter(String),
    FocusFilter,
    /// Go on with the files, from the search.
    FocusFiles,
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
    let step = |step| {
        Some(Message::Step {
            step,
            extend: key.shift,
        })
    };
    let name = key.name.as_str();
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
            _ => None,
        },
        (true, false) if !key.shift => match name {
            "[" | "left" => Some(Message::Back),
            "]" | "right" => Some(Message::Forward),
            "up" => Some(Message::Up),
            "down" | "o" => Some(Message::Open),
            "a" => Some(Message::SelectAll),
            "f" => Some(Message::FocusFilter),
            "t" => Some(Message::NewTab),
            "w" => Some(Message::CloseThisTab),
            "1" => Some(Message::Show(Mode::List)),
            "2" => Some(Message::Show(Mode::Grid)),
            _ => None,
        },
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
        assert_eq!(message("cmd-shift-a"), None);
        assert_eq!(message("ctrl-down"), None);
        assert_eq!(message("alt-enter"), None);
    }
}
