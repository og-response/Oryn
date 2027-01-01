use std::path::{Path, PathBuf};

use organza::style::Display;
use organza::{El, NodeId, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, button, field, labelled, title, typed};
use crate::kit::{Kit, SMALL, Segments, Tick, Ticked, at, show};
use crate::message::Message;
use crate::seal::{KeyKind, Seal, Secret, Unseal};
use crate::utility::{Finding, Job, Press, Seek, Then, Utility};
use crate::work::{Selected, Work};

pub(crate) const WIDTH: f32 = 520.;

pub(crate) fn send(press: Press) -> Message {
    Message::InUtility(press)
}

pub(crate) fn hint(kit: &Kit, words: &str) -> El {
    text(words).text_size(SMALL).text_color(kit.colors.muted)
}

pub(crate) fn trouble_line(kit: &Kit, slot: &Slot) -> El {
    hint(kit, "")
        .slot(slot)
        .text_color(kit.colors.danger)
        .hidden()
}

pub(crate) fn show_trouble(ui: &mut Ui, slot: &Slot, words: &str) {
    ui.set_text(at(slot), words);
    show(ui, at(slot), Display::Block, !words.is_empty());
}

fn with_choice(kit: &Kit, input: El) -> El {
    div()
        .flex_row()
        .gap(10.)
        .child(div().flex_1().min_w_0().child(input))
        .child(button(kit, tr!("Choose…"), send(Press::Browse(0))).h(32.))
}

pub(crate) fn select(ui: &mut Ui, field: &Slot) {
    let end = ui.input_text(at(field)).map_or(0, str::len);
    ui.focus(at(field));
    ui.set_input_selection(at(field), 0..end);
}

const KEYS: usize = 0;
const NEW_KEY: usize = 1;

fn choose_file(title: &str, folder: &Path) -> Then {
    let seek = Seek::File {
        title: title.into(),
        start: folder.to_string_lossy().into(),
    };
    Then::Seek(KEYS, seek)
}

fn choose_place() -> Then {
    let seek = Seek::Chosen {
        title: tr!("Where to keep the new key").into(),
        button: tr!("Choose").into(),
        start: String::new(),
    };
    Then::Seek(NEW_KEY, seek)
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into()
}

#[derive(Default)]
pub(crate) struct Reveal {
    tick: Tick,
    shown: bool,
}

impl Reveal {
    pub fn el(&self, kit: &Kit, words: &str) -> El {
        let tick = self.tick.el(kit, words, send(Press::Reveal));
        div().flex_row().child(tick)
    }

    pub fn turn(&mut self, ui: &mut Ui, kit: &Kit, fields: &[&Slot]) {
        self.shown = !self.shown;
        for field in fields {
            ui.set_password_shown(at(field), self.shown);
        }
        self.show(ui, kit);
    }

    pub fn show(&self, ui: &mut Ui, kit: &Kit) {
        let ticked = if self.shown { Ticked::Yes } else { Ticked::No };
        self.tick.show(ui, kit, ticked);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Looks,
    Asks,
    Checks,
    Makes,
    Warned,
    Fits,
    Refused,
}

pub(crate) struct SealDialog {
    kit: Kit,
    node: NodeId,
    files: Selected,
    folder: PathBuf,
    kind: KeyKind,
    phase: Phase,
    kinds: Segments,
    phrase_part: Slot,
    keys_part: Slot,
    phrase: Slot,
    again: Slot,
    keys: Slot,
    made: Slot,
    reveal: Reveal,
    trouble: Slot,
    bar: Bar,
}

impl SealDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected, folder: PathBuf) -> SealDialog {
        let [phrase_part, keys_part, phrase, again, keys, made, trouble] = <[Slot; 7]>::default();
        let (kinds, reveal, bar) = (Segments::new(2), Reveal::default(), Bar::default());
        let words = tr!(
            "Encrypt {count} item",
            "Encrypt {count} items",
            count = files.names.len(),
        );
        let choices = [KeyKind::Passphrase, KeyKind::KeyFile];
        let choices = choices.map(|kind| send(Press::Lock(kind)));
        let choice = kinds.el(kit, tr!("Encrypt with"), choices);
        let secret =
            |label: &str, slot| labelled(kit, label, field(kit, label, "", slot).password());
        let phrases = div()
            .slot(&phrase_part)
            .flex_col()
            .gap(12.)
            .child(secret(tr!("Passphrase"), &phrase))
            .child(secret(tr!("The same passphrase again"), &again))
            .child(reveal.el(kit, tr!("Show the passphrase")))
            .child(hint(
                kit,
                tr!("Several words are best. Oryn does not keep the passphrase, and without it nobody can open the files."),
            ));
        let input =
            field(kit, tr!("Public keys"), "", &keys).placeholder("age1pq1…, age1…, ssh-ed25519 …");
        let public = div()
            .slot(&keys_part)
            .flex_col()
            .gap(12.)
            .hidden()
            .child(labelled(kit, tr!("Public keys"), with_choice(kit, input)))
            .child(hint(
                kit,
                tr!("Keys of age or SSH, or files with such keys, with commas between them. Only the private keys that belong to them open the files."),
            ))
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(12.)
                    .child(button(kit, tr!("New key…"), send(Press::Browse(NEW_KEY))).h(32.))
                    .child(
                        div().flex_1().min_w_0().child(hint(
                            kit,
                            tr!("Makes an age key that is also safe from quantum computers."),
                        )),
                    ),
            )
            .child(hint(kit, "").slot(&made).hidden());
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(hint(
                kit,
                tr!("Encrypted copies are put beside the files, which stay as they are."),
            ))
            .child(div().flex_row().child(choice))
            .child(phrases)
            .child(public)
            .child(trouble_line(kit, &trouble));
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        ui.focus(at(&phrase));
        let dialog = SealDialog {
            kit: kit.clone(),
            node,
            files,
            folder,
            kind: KeyKind::Passphrase,
            phase: Phase::Asks,
            kinds,
            phrase_part,
            keys_part,
            phrase,
            again,
            keys,
            made,
            reveal,
            trouble,
            bar,
        };
        dialog.reveal.show(ui, kit);
        dialog.fill(ui, "");
        dialog
    }

    fn with(&self, ui: &Ui) -> Option<Seal> {
        if self.kind == KeyKind::KeyFile {
            let text = typed(ui, &self.keys);
            let folder = self.folder.clone();
            return (!text.trim().is_empty()).then_some(Seal::Keys { text, folder });
        }
        let [phrase, again] = [&self.phrase, &self.again].map(|field| ui.input_text(at(field)));
        let phrase = phrase.filter(|text| !text.is_empty() && again == Some(text))?;
        Some(Seal::Passphrase(Secret::new(phrase)))
    }

    fn is_empty(&self, ui: &Ui, field: &Slot) -> bool {
        ui.input_text(at(field)).is_none_or(str::is_empty)
    }

    fn differ(&self, ui: &Ui) -> bool {
        let [phrase, again] = [&self.phrase, &self.again].map(|field| ui.input_text(at(field)));
        !phrase
            .unwrap_or_default()
            .starts_with(again.unwrap_or_default())
    }

    fn fill(&self, ui: &mut Ui, trouble: &str) {
        let by_keys = self.kind == KeyKind::KeyFile;
        let kinds = [(tr!("Passphrase"), !by_keys), (tr!("Public keys"), by_keys)];
        let kinds = kinds.map(|(words, on)| (words.to_string(), on));
        self.kinds.show(ui, &self.kit, kinds);
        show(ui, at(&self.phrase_part), Display::Flex, !by_keys);
        show(ui, at(&self.keys_part), Display::Flex, by_keys);
        let with = self.with(ui);
        let busy = self.is_busy();
        let differ = !by_keys && self.differ(ui);
        let words = match trouble {
            "" if differ => tr!("The two are not the same."),
            "" if self.phase == Phase::Warned => tr!(
                "A key here is of an older sort, which a quantum computer may break one day. Whoever keeps a copy of the file until then could open it. Keys that start with age1pq are safe from that."
            ),
            words => words,
        };
        show_trouble(ui, &self.trouble, words);
        let note = match self.phase {
            Phase::Checks => tr!("Checking"),
            _ => "",
        };
        let works = with.is_some() && !busy;
        let go = match self.phase {
            Phase::Warned => tr!("Encrypt anyway"),
            _ => tr!("Encrypt"),
        };
        self.bar.show(ui, &self.kit, go, works, note, false);
    }

    fn is_busy(&self) -> bool {
        matches!(self.phase, Phase::Checks | Phase::Makes)
    }

    fn add_keys(&mut self, ui: &mut Ui, file: &Path) {
        let before = typed(ui, &self.keys);
        let before = before.trim().trim_end_matches(',');
        let file = file.to_string_lossy();
        let text = match before {
            "" => file.into(),
            before => format!("{before}, {file}"),
        };
        ui.set_input_text(at(&self.keys), &text);
        self.phase = Phase::Asks;
        self.fill(ui, "");
        ui.focus(at(&self.keys));
    }

    fn tell_made(&self, ui: &mut Ui, private: &Path, public: &Path) {
        let words = tr!(
            "The private key is in {private}. Keep it safe and have a copy of it: without it nobody can open the files. Give others only {public}.",
            private = private.display(),
            public = name(public),
        );
        show_trouble(ui, &self.made, &words);
    }

    fn confirm(&mut self, ui: &mut Ui) -> Then {
        if self.is_busy() {
            return Then::Stay;
        }
        match self.with(ui) {
            Some(with) if self.phase == Phase::Warned => self.go(with),
            Some(with @ Seal::Keys { .. }) => {
                self.phase = Phase::Checks;
                self.fill(ui, "");
                Then::Run(Job::CheckKeys(with))
            }
            Some(with) => self.go(with),
            None => {
                if self.kind == KeyKind::Passphrase && !self.is_empty(ui, &self.phrase) {
                    ui.focus(at(&self.again));
                    if !self.is_empty(ui, &self.again) {
                        self.fill(ui, tr!("The two are not the same."));
                    }
                }
                Then::Stay
            }
        }
    }

    fn go(&self, with: Seal) -> Then {
        let files = self.files.clone();
        Then::Close(Some(Work::Encrypt { files, with }))
    }
}

impl Utility for SealDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        if !self.is_busy() {
            return;
        }
        match finding {
            Finding::Done { .. } => self.phase = Phase::Fits,
            Finding::OlderKeys => {
                self.phase = Phase::Warned;
                self.fill(ui, "");
            }
            Finding::Key { private, public } => {
                self.add_keys(ui, &public);
                self.tell_made(ui, &private, &public);
            }
            Finding::Refused(why) | Finding::Failed(why) => {
                self.phase = Phase::Asks;
                self.fill(ui, &why);
                ui.focus(at(&self.keys));
            }
            _ => {}
        }
    }

    fn next(&mut self, ui: &mut Ui) -> Then {
        match self.with(ui).filter(|_| self.phase == Phase::Fits) {
            Some(with) => self.go(with),
            None => Then::Stay,
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        if self.phase == Phase::Makes {
            return Then::Stay;
        }
        match press {
            Press::Confirm => return self.confirm(ui),
            Press::Browse(NEW_KEY) => return choose_place(),
            Press::Browse(_) => return choose_file(tr!("A file with public keys"), &self.folder),
            Press::Reveal => {
                let fields = [&self.phrase, &self.again];
                self.reveal.turn(ui, &self.kit, &fields);
                return Then::Stay;
            }
            Press::Lock(kind) => {
                self.kind = kind;
                self.phase = Phase::Asks;
                self.fill(ui, "");
                ui.focus(at(match kind {
                    KeyKind::Passphrase => &self.phrase,
                    KeyKind::KeyFile => &self.keys,
                }));
            }
            Press::Retype => {
                self.phase = Phase::Asks;
                self.fill(ui, "");
            }
            _ => return Then::Stay,
        }
        Then::Halt
    }

    fn found(&mut self, ui: &mut Ui, field: usize, found: Result<PathBuf, String>) -> Then {
        let Ok(path) = found else {
            return Then::Stay;
        };
        if field == NEW_KEY {
            self.phase = Phase::Makes;
            self.fill(ui, "");
            return Then::Run(Job::MakeKey(path));
        }
        self.add_keys(ui, &path);
        Then::Halt
    }

    fn settle(&mut self, _: &mut Ui) {}
}

pub(crate) struct UnsealDialog {
    kit: Kit,
    node: NodeId,
    files: Selected,
    folder: PathBuf,
    kind: KeyKind,
    phase: Phase,
    phrase_part: Slot,
    file_part: Slot,
    phrase: Slot,
    file: Slot,
    reveal: Reveal,
    trouble: Slot,
    bar: Bar,
}

impl UnsealDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected, folder: PathBuf) -> (UnsealDialog, Job) {
        let [phrase_part, file_part, phrase, file, trouble] = <[Slot; 5]>::default();
        let (reveal, bar) = (Reveal::default(), Bar::default());
        let words = tr!(
            "Decrypt {count} file",
            "Decrypt {count} files",
            count = files.names.len(),
        );
        let input = field(kit, tr!("Passphrase"), "", &phrase).password();
        let phrases = div()
            .slot(&phrase_part)
            .flex_col()
            .gap(12.)
            .child(labelled(kit, tr!("Passphrase"), input))
            .child(reveal.el(kit, tr!("Show the passphrase")));
        let input = field(kit, tr!("Private key"), "", &file).placeholder("~/.ssh/id_ed25519");
        let private = div()
            .slot(&file_part)
            .flex_col()
            .gap(12.)
            .hidden()
            .child(labelled(kit, tr!("Private key"), with_choice(kit, input)))
            .child(hint(
                kit,
                tr!("These files are encrypted for a key. Choose the file with the private key of age or SSH."),
            ));
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(hint(
                kit,
                tr!(
                    "The decrypted files are put beside the encrypted ones, which stay as they are."
                ),
            ))
            .child(phrases)
            .child(private)
            .child(trouble_line(kit, &trouble));
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        ui.focus(at(&phrase));
        let first = files
            .paths()
            .and_then(|paths| paths.into_iter().next())
            .unwrap_or_default();
        let dialog = UnsealDialog {
            kit: kit.clone(),
            node,
            files,
            folder,
            kind: KeyKind::Passphrase,
            phase: Phase::Looks,
            phrase_part,
            file_part,
            phrase,
            file,
            reveal,
            trouble,
            bar,
        };
        dialog.reveal.show(ui, kit);
        dialog.fill(ui, "");
        (dialog, Job::AskKey(first))
    }

    fn field(&self) -> &Slot {
        match self.kind {
            KeyKind::Passphrase => &self.phrase,
            KeyKind::KeyFile => &self.file,
        }
    }

    fn with(&self, ui: &Ui) -> Option<Unseal> {
        let text = ui.input_text(at(self.field()))?;
        match self.kind {
            _ if text.is_empty() => None,
            KeyKind::Passphrase => Some(Unseal::Passphrase(Secret::new(text))),
            KeyKind::KeyFile => Some(Unseal::KeyFile {
                path: text.into(),
                folder: self.folder.clone(),
            }),
        }
    }

    fn fill(&self, ui: &mut Ui, trouble: &str) {
        let by_file = self.kind == KeyKind::KeyFile;
        show(ui, at(&self.phrase_part), Display::Flex, !by_file);
        show(ui, at(&self.file_part), Display::Flex, by_file);
        let checks = self.phase == Phase::Checks;
        show_trouble(ui, &self.trouble, trouble);
        let note = if checks { tr!("Checking") } else { "" };
        let works = self.phase == Phase::Asks && self.with(ui).is_some();
        self.bar
            .show(ui, &self.kit, tr!("Decrypt"), works, note, false);
    }
}

impl Utility for UnsealDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match (self.phase, finding) {
            (Phase::Looks, Finding::Asks(kind)) => {
                self.kind = kind;
                self.phase = Phase::Asks;
                self.fill(ui, "");
                ui.focus(at(self.field()));
            }
            (Phase::Looks, Finding::Failed(why)) => {
                self.phase = Phase::Refused;
                self.fill(ui, &why);
            }
            (Phase::Checks, Finding::Done { .. }) => self.phase = Phase::Fits,
            (Phase::Checks, Finding::Refused(why) | Finding::Failed(why)) => {
                self.phase = Phase::Asks;
                self.fill(ui, &why);
                select(ui, self.field());
            }
            _ => {}
        }
    }

    fn next(&mut self, ui: &mut Ui) -> Then {
        let files = self.files.clone();
        match self.with(ui).filter(|_| self.phase == Phase::Fits) {
            Some(with) => Then::Close(Some(Work::Decrypt { files, with })),
            None => Then::Stay,
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Confirm if self.phase == Phase::Asks => {
                let Some(with) = self.with(ui) else {
                    return Then::Stay;
                };
                self.phase = Phase::Checks;
                self.fill(ui, "");
                let Some(file) = self
                    .files
                    .paths()
                    .and_then(|paths| paths.into_iter().next())
                else {
                    return Then::Stay;
                };
                Then::Run(Job::TryKey { file, with })
            }
            Press::Browse(_) => choose_file(tr!("A file with a private key"), &self.folder),
            Press::Reveal => {
                self.reveal.turn(ui, &self.kit, &[&self.phrase]);
                Then::Stay
            }
            Press::Retype if self.phase == Phase::Checks => {
                self.phase = Phase::Asks;
                self.fill(ui, "");
                Then::Halt
            }
            Press::Retype if self.phase == Phase::Asks => {
                self.fill(ui, "");
                Then::Stay
            }
            _ => Then::Stay,
        }
    }

    fn found(&mut self, ui: &mut Ui, _: usize, found: Result<PathBuf, String>) -> Then {
        let Ok(path) = found else {
            return Then::Stay;
        };
        ui.set_input_text(at(&self.file), &path.to_string_lossy());
        self.phase = Phase::Asks;
        self.fill(ui, "");
        ui.focus(at(&self.file));
        Then::Halt
    }

    fn settle(&mut self, _: &mut Ui) {}
}
