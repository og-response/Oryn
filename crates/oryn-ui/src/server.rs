//! What the window and its host tell each other about a server, and the dialogs
//! that ask the user before a connection goes on.

use std::path::PathBuf;

use organza::{El, NodeId, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, note, title, typed};
use crate::kit::{Kit, at};
use crate::location::{Protocol, Server};
use crate::seal::Secret;

/// A folder on a server to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub server: Server,
    /// Empty for the folder that the user starts in.
    pub path: String,
    /// What the user said to the last [`Question`] about the server.
    pub reply: Option<Reply>,
}

/// What is in a folder on a server.
pub struct FarFolder {
    pub path: String,
    pub files: Vec<FarFile>,
    /// How many files are there besides, with names that nothing can be done with.
    pub left_out: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FarFile {
    pub name: String,
    /// Whether it is a folder, or a link to one.
    pub folder: bool,
    pub link: bool,
    pub size: u64,
    /// The time of the last change, in seconds since 1970 in UTC, or 0 if the server
    /// does not say.
    pub modified: i64,
}

/// Why a folder on a server is not here yet.
#[derive(Debug, PartialEq, Eq)]
pub enum Hurdle {
    Ask(Question),
    /// It cannot be read, for this reason.
    Failed(String),
}

/// What only the user can say about a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    /// Nobody has trusted this key yet. The answer is [`Reply::Trust`].
    NewKey { kind: String, fingerprint: String },
    /// The key is not the known one, or must not be used any more. These words say
    /// so, and there is no answer to it.
    BadKey(String),
    /// `wrong` says that the server did not take the last one.
    Password { wrong: bool },
    /// The passphrase of a key file, with an answer without one to do without the key.
    Passphrase { key: PathBuf, wrong: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The key with this fingerprint is the right one.
    Trust(String),
    Password(Secret),
    Passphrase {
        key: PathBuf,
        passphrase: Option<Secret>,
    },
}

pub(crate) struct ServerDialog {
    pub node: NodeId,
    /// The listing that waits for the answer.
    pub ticket: u32,
    kit: Kit,
    question: Question,
    plain: bool,
    field: Slot,
    bar: Bar,
}

impl ServerDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        ticket: u32,
        server: &Server,
        question: Question,
    ) -> ServerDialog {
        let (slot, bar) = (Slot::default(), Bar::default());
        let words = |words: &str| text(words).text_color(kit.colors.muted);
        let secret = |label| {
            let field = field(kit, label, "", &slot).password();
            labelled(kit, label, field)
        };
        let fact = |label: &str, fact: &str| {
            let said = format!("{label}: {fact}");
            labelled(kit, label, text(fact).access_label(&said))
        };
        // Everybody between here and the server can read it.
        let plain = server.protocol == Protocol::Ftp;
        let (head, parts): (_, Vec<El>) = match &question {
            Question::NewKey { kind, fingerprint } => (
                tr!("Trust this server?").to_string(),
                vec![
                    words(tr!(
                        "Oryn does not know its key yet. Compare it with the one that you got \
                         from whoever runs the server. If they differ, someone may stand between \
                         you and the server."
                    )),
                    fact(tr!("Server"), &server.to_string()),
                    fact(tr!("Kind of key"), kind),
                    fact(tr!("Fingerprint"), fingerprint),
                ],
            ),
            Question::BadKey(why) => (
                tr!("The key of the server is wrong").to_string(),
                vec![
                    fact(tr!("Server"), &server.to_string()),
                    text(why),
                    words(tr!("Oryn did not log in and sent no password.")),
                ],
            ),
            Question::Password { .. } => {
                let mut parts = vec![
                    fact(tr!("Server"), &server.to_string()),
                    secret(tr!("Password")),
                ];
                if plain {
                    parts.push(
                        text(tr!(
                            "The password is not encrypted. Others in the network can read it, \
                             and all files too. An address with sftp:// or ftps:// is safe, if \
                             the server has one."
                        ))
                        .text_color(kit.colors.danger),
                    );
                }
                parts.push(note(kit, tr!("Oryn forgets it when it quits.")));
                (
                    tr!("Password for {user}", user = server.shown_user()),
                    parts,
                )
            }
            Question::Passphrase { key, .. } => (
                tr!("Passphrase for your key").to_string(),
                vec![
                    fact(tr!("Server"), &server.to_string()),
                    fact(tr!("Key"), &key.to_string_lossy()),
                    secret(tr!("Passphrase")),
                    note(kit, tr!("Oryn forgets it when it quits.")),
                ],
            ),
        };
        let content = div()
            .flex_col()
            .gap(12.)
            .p(22.)
            .child(title(&head))
            .children(parts);
        let wrong = match &question {
            Question::Password { wrong: true } => tr!("Wrong password"),
            Question::Passphrase { wrong: true, .. } => tr!("Wrong passphrase"),
            _ => "",
        };
        let label = match wrong {
            "" => format!("{head} {server}"),
            wrong => format!("{wrong}. {head} {server}"),
        };
        let node = dialog::open(ui, kit, &label, (500., None), content, &bar);
        let dialog = ServerDialog {
            node,
            ticket,
            kit: kit.clone(),
            question,
            plain,
            field: slot,
            bar,
        };
        dialog.show(ui, wrong);
        match &dialog.question {
            Question::NewKey { .. } => dialog.bar.focus_cancel(ui),
            Question::BadKey(_) => {
                dialog.bar.offer_cancel(ui, false);
                dialog.bar.focus(ui);
            }
            _ => ui.focus(at(&dialog.field)),
        }
        dialog
    }

    /// Shows what the button does with what is typed now.
    pub fn show(&self, ui: &mut Ui, wrong: &str) {
        let empty = self.is_empty(ui);
        let (go, works) = match &self.question {
            Question::NewKey { .. } => (tr!("Connect"), true),
            Question::BadKey(_) => (tr!("Close"), true),
            Question::Password { .. } if self.plain => (tr!("Send unencrypted"), !empty),
            Question::Password { .. } => (tr!("Log in"), !empty),
            Question::Passphrase { .. } if empty => (tr!("Go on without it"), true),
            Question::Passphrase { .. } => (tr!("Open the key"), true),
        };
        self.bar
            .show(ui, &self.kit, go, works, wrong, !wrong.is_empty());
    }

    fn is_empty(&self, ui: &Ui) -> bool {
        let field = self.field.get();
        field.is_none_or(|field| ui.input_text(field).unwrap_or_default().is_empty())
    }

    /// What the user says, unless something is missing.
    pub fn reply(&self, ui: &Ui) -> Option<Reply> {
        let secret = || (!self.is_empty(ui)).then(|| Secret::new(&typed(ui, &self.field)));
        match &self.question {
            Question::NewKey { fingerprint, .. } => Some(Reply::Trust(fingerprint.clone())),
            Question::BadKey(_) => None,
            Question::Password { .. } => secret().map(Reply::Password),
            Question::Passphrase { key, .. } => Some(Reply::Passphrase {
                key: key.clone(),
                passphrase: secret(),
            }),
        }
    }

    /// Whether it only says something.
    pub fn is_warning(&self) -> bool {
        matches!(self.question, Question::BadKey(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_never_printed() {
        let reply = Reply::Password(Secret::new("hunter2"));
        assert!(!format!("{reply:?}").contains("hunter2"));
    }
}
