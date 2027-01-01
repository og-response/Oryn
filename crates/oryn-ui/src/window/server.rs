//! Folders on servers: what the window asks before one opens, and how the user
//! gives up waiting for it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use organza::{Key, Ui};
use oryn_words::tr;

use super::path::TypedPath;
use super::{ListRequest, Window};
use crate::dialog::Dialog;
use crate::folder::Place;
use crate::location::{Location, Server};
use crate::server::{Question, Reply, ServerDialog};

/// A question about a server that waits until the user can answer it.
pub(super) struct Asked {
    /// The listing that needs the answer.
    ticket: u32,
    server: Server,
    question: Question,
    /// Whether the user has said something about the server since.
    answered: bool,
}

/// How long after a letter no question opens.
const PAUSE: Duration = Duration::from_secs(1);

/// Letters that the user types in the files while a folder on a server opens. The
/// rest of them would go into the field for the password.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Typing {
    #[default]
    No,
    /// Since the last frame.
    Now,
    Until(Instant),
}

impl Window {
    /// Hears a key that nothing has used.
    pub(super) fn hear_letter(&mut self, ui: &mut Ui, key: &Key) {
        let letter = key.name.chars().count() == 1 && !key.command && !key.control;
        if letter && self.pane.tab().calls().is_some() {
            self.jobs.typing = Typing::Now;
            ui.request_frame();
        }
    }

    /// Ends the pause after a letter when it is over, in every frame.
    pub(super) fn settle_typing(&mut self, now: Instant) {
        self.jobs.typing = match self.jobs.typing {
            Typing::Now => Typing::Until(now + PAUSE),
            Typing::Until(end) if end <= now => Typing::No,
            typing => typing,
        };
    }

    /// Whether a tab still waits for the folder of a [`ListRequest`]. The host may
    /// stop when none does.
    pub fn awaits(&self, ticket: u32) -> bool {
        self.panes().any(|pane| pane.waiting(ticket).is_some())
    }

    /// Asks the user what the host has to know to list the folder of `ticket`, once
    /// its tab is in front and nothing else has the keyboard. The answer is another
    /// [`ListRequest`] with the same ticket.
    pub fn ask_about_server(&mut self, ui: &mut Ui, ticket: u32, question: Question) {
        // The user may have given up before it.
        self.hear(ui);
        self.jobs.trying.retain(|(tried, _)| *tried != ticket);
        let Some(Location::There { server, .. }) = self.wanted(ticket).cloned() else {
            return;
        };
        // It may be about what the user has just said for another folder there.
        let answered = self.tries(&server);
        self.jobs.questions.push_back(Asked {
            ticket,
            server,
            question,
            answered,
        });
        self.ask_next(ui);
    }

    fn wanted(&self, ticket: u32) -> Option<&Location> {
        self.panes().find_map(|pane| {
            let (index, _) = pane.waiting(ticket)?;
            Some(&pane.tabs[index].asked)
        })
    }

    /// Whether the host is at an answer of the user about this server.
    fn tries(&self, server: &Server) -> bool {
        let mut trying = self.jobs.trying.iter();
        trying.any(|(ticket, tried)| tried == server && self.awaits(*ticket))
    }

    /// Whether the user can answer now: the tab is in front, and what is typed at
    /// this moment is for nothing else. The field with the address of the folder
    /// itself only waits.
    fn can_ask(&self, ui: &Ui, ticket: u32) -> bool {
        let own = self.typed.as_ref().and_then(TypedPath::calls) == Some(ticket);
        self.is_in_front(ticket)
            && self.jobs.typing == Typing::No
            && ui.overlays().is_empty()
            && (own || ui.focused_input().is_none())
    }

    /// A tab that was only for an address stays when its folder does not open and no
    /// field has the address, as it says why. From then on only the user closes it.
    pub(super) fn keep_tried_tab(&mut self, ticket: u32) {
        if self.typed.is_some() && self.is_in_front(ticket) {
            return;
        }
        for pane in self.panes_mut() {
            if let Some((index, _)) = pane.waiting(ticket) {
                pane.tabs[index].tries = false;
            }
        }
    }

    fn is_in_front(&self, ticket: u32) -> bool {
        let waiting = self.pane.waiting(ticket);
        waiting.is_some_and(|(index, _)| index == self.pane.current)
    }

    /// Opens the next question about a server that can be asked now. The others wait.
    /// One that the user has answered for another folder goes back to the host first,
    /// as that may be all that it needs.
    pub(super) fn ask_next_about_server(&mut self, ui: &mut Ui) {
        if self.jobs.questions.is_empty() {
            return;
        }
        let mut questions = std::mem::take(&mut self.jobs.questions);
        questions.retain(|asked| self.awaits(asked.ticket));
        let can_ask = |asked: &Asked| !asked.answered && self.can_ask(ui, asked.ticket);
        let next = questions.iter().position(can_ask);
        let next = next.and_then(|next| questions.remove(next));
        if next.is_none() {
            let (again, rest) = questions
                .into_iter()
                .partition(|asked| asked.answered && !self.tries(&asked.server));
            questions = rest;
            let again: VecDeque<Asked> = again;
            for asked in again {
                self.list_there(asked.ticket, None);
            }
        }
        self.jobs.questions = questions;
        if let Typing::Until(end) = self.jobs.typing
            && !self.jobs.questions.is_empty()
        {
            // One frame, to ask then.
            ui.wake_at(end);
        }
        if let Some(asked) = next {
            self.open_question(ui, asked);
        }
        self.show_status(ui);
    }

    fn open_question(&mut self, ui: &mut Ui, asked: Asked) {
        let Asked {
            ticket,
            server,
            question,
            ..
        } = asked;
        if matches!(question, Question::BadKey(_)) {
            let why = tr!("The folder did not open, as the key of the server is wrong");
            // The warning says why, so a tab that was only for the address may still go.
            self.hear(ui);
            self.take_listing(ui, ticket, Err(why.into()));
        }
        let dialog = ServerDialog::open(ui, &self.parts.kit, ticket, &server, question);
        self.jobs.dialog = Some(Dialog::Server(dialog));
    }

    /// What the row at the bottom says of a question that waits, and whether it is
    /// one of the tab in front. Of a pane that is hidden it says nothing, as nobody
    /// can go there. The question stays until the pane is back.
    pub(super) fn asks(&self) -> Option<(String, bool)> {
        let shown = |ticket| {
            let mut panes = self.panes().filter(|pane| pane.shown);
            panes.any(|pane| pane.waiting(ticket).is_some())
        };
        let asked = || {
            let questions = self.jobs.questions.iter();
            questions.filter(|asked| !asked.answered && shown(asked.ticket))
        };
        let front = asked().find(|asked| self.is_in_front(asked.ticket));
        let asked = front.or(asked().next())?;
        let server = &asked.server;
        let warns = matches!(asked.question, Question::BadKey(_));
        let here = self.pane.waiting(asked.ticket).is_some();
        let words = match (warns, front.is_some(), here) {
            (true, true, _) => tr!(
                "Oryn warns you of {server} once you are done here",
                server = server
            ),
            (true, _, true) => tr!("Oryn warns you of {server} in another tab", server = server),
            (true, ..) => tr!(
                "Oryn warns you of {server} in the other pane",
                server = server
            ),
            (_, true, _) => tr!(
                "{server} asks something once you are done here",
                server = server
            ),
            (_, _, true) => tr!("{server} asks something in another tab", server = server),
            _ => tr!("{server} asks something in the other pane", server = server),
        };
        Some((words, front.is_some()))
    }

    /// Has the host go on with what the user said.
    pub(super) fn reply(&mut self, ticket: u32, reply: Reply) {
        let Some(Location::There { server, .. }) = self.wanted(ticket).cloned() else {
            return;
        };
        for asked in &mut self.jobs.questions {
            asked.answered |= asked.server == server;
        }
        self.jobs.trying.push((ticket, server));
        self.list_there(ticket, Some(reply));
    }

    fn list_there(&mut self, ticket: u32, reply: Option<Reply>) {
        if let Some(location) = self.wanted(ticket).cloned() {
            self.lists.waiting.push_back(ListRequest {
                ticket,
                place: Place::At(location),
                again: false,
                beside: false,
                reply,
            });
        }
    }

    /// Waits no more for the folder of `ticket`, whatever the server does.
    pub(super) fn give_up(&mut self, ui: &mut Ui, ticket: u32) {
        for pane in self.panes_mut() {
            if let Some((index, _)) = pane.waiting(ticket) {
                pane.tabs[index].give_up();
            }
        }
        self.lists.waiting.retain(|list| list.ticket != ticket);
        self.list_again();
        self.list_again_beside();
        self.stop_calling(ui, ticket);
        self.show_status(ui);
        // The field may have gone before, by Cancel or a click.
        self.close_tried_tab(ui);
    }
}
