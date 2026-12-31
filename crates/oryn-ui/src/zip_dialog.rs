use std::sync::mpsc::Sender;

use organza::{NodeId, Slot, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::kit::{Kit, at, line};
use crate::names::Taken;
use crate::pack::{Format, Packing, free_name, free_stem, name_row};
use crate::seal::{Locked, Secret};
use crate::seal_dialog::{Reveal, WIDTH, hint, select, show_trouble, trouble_line};
use crate::utility::{Finding, Job, Press, Then, Utility};
use crate::work::{Selected, Work};

fn is_empty(ui: &Ui, field: &Slot) -> bool {
    ui.input_text(at(field)).is_none_or(str::is_empty)
}

pub(crate) struct LockDialog {
    kit: Kit,
    node: NodeId,
    files: Selected,
    taken: Taken,
    name: Slot,
    password: Slot,
    again: Slot,
    reveal: Reveal,
    trouble: Slot,
    bar: Bar,
}

impl LockDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected, stem: &str, taken: Taken) -> LockDialog {
        let [name, password, again, trouble] = <[Slot; 4]>::default();
        let (reveal, bar) = (Reveal::default(), Bar::default());
        let words = tr!(
            "Compress {count} item with a password",
            "Compress {count} items with a password",
            count = files.names.len(),
        );
        let start = free_stem(stem, &taken, Format::Zip);
        let secret =
            |label: &str, slot| labelled(kit, label, field(kit, label, "", slot).password());
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(name_row(kit, &start, &name, line(Format::Zip.ending())))
            .child(secret(tr!("Password"), &password))
            .child(secret(tr!("The same password again"), &again))
            .child(reveal.el(kit, tr!("Show the password")))
            .child(hint(
                kit,
                tr!("The files are locked with AES-256. Oryn, 7-Zip and similar programs open them, but what comes with Windows and macOS may not. The names of the files can be seen without the password."),
            ))
            .child(trouble_line(kit, &trouble));
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        ui.focus(at(&password));
        let dialog = LockDialog {
            kit: kit.clone(),
            node,
            files,
            taken,
            name,
            password,
            again,
            reveal,
            trouble,
            bar,
        };
        dialog.reveal.show(ui, kit);
        dialog.fill(ui, false);
        dialog
    }

    fn whole_name(&self, ui: &Ui) -> Result<String, &'static str> {
        free_name(&typed(ui, &self.name), &self.taken, Format::Zip)
    }

    fn password(&self, ui: &Ui) -> Option<Secret> {
        let [first, again] = [&self.password, &self.again].map(|field| ui.input_text(at(field)));
        let first = first.filter(|text| !text.is_empty() && again == Some(text))?;
        Some(Secret::new(first))
    }

    fn differ(&self, ui: &Ui) -> bool {
        let [first, again] = [&self.password, &self.again].map(|field| ui.input_text(at(field)));
        !first
            .unwrap_or_default()
            .starts_with(again.unwrap_or_default())
    }

    fn fill(&self, ui: &mut Ui, whole: bool) {
        let name = self.whole_name(ui);
        let password = self.password(ui);
        let differ = self.differ(ui) || whole && password.is_none();
        let trouble = match name {
            Err(trouble) => trouble,
            Ok(_) if differ => tr!("The two are not the same."),
            Ok(_) => "",
        };
        show_trouble(ui, &self.trouble, trouble);
        let works = name.is_ok() && password.is_some();
        self.bar
            .show(ui, &self.kit, tr!("Compress"), works, "", false);
    }

    fn confirm(&self, ui: &mut Ui) -> Then {
        let Ok(name) = self.whole_name(ui) else {
            ui.focus(at(&self.name));
            return Then::Stay;
        };
        if let Some(password) = self.password(ui) {
            return Then::Close(Some(Work::Compress {
                files: self.files.clone(),
                name,
                packing: Packing::default(),
                password: Some(password),
            }));
        }
        if is_empty(ui, &self.password) {
            ui.focus(at(&self.password));
        } else {
            ui.focus(at(&self.again));
            self.fill(ui, !is_empty(ui, &self.again));
        }
        Then::Stay
    }
}

impl Utility for LockDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, _: &mut Ui, _: Finding) {}

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Confirm => return self.confirm(ui),
            Press::Reveal => {
                let fields = [&self.password, &self.again];
                self.reveal.turn(ui, &self.kit, &fields);
            }
            Press::Retype => self.fill(ui, false),
            _ => {}
        }
        Then::Stay
    }

    fn settle(&mut self, _: &mut Ui) {}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Asks,
    Checks,
    Fits,
}

pub(crate) struct UnlockDialog {
    kit: Kit,
    node: NodeId,
    locked: Locked,
    solved: Sender<Secret>,
    tried: Option<Secret>,
    phase: Phase,
    password: Slot,
    reveal: Reveal,
    trouble: Slot,
    bar: Bar,
}

impl UnlockDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, locked: Locked, solved: Sender<Secret>) -> UnlockDialog {
        let [password, trouble] = <[Slot; 2]>::default();
        let (reveal, bar) = (Reveal::default(), Bar::default());
        let name = locked.archive.file_name().unwrap_or_default();
        let name = name.to_string_lossy();
        let asked = match &locked.entry {
            None => tr!("{file} is locked with a password.", file = name),
            Some(entry) => tr!(
                "{file} in {archive} is locked with another password.",
                file = entry,
                archive = name,
            ),
        };
        let words = tr!("Enter the password");
        let input = field(kit, tr!("Password"), "", &password).password();
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(words))
            .child(hint(kit, &asked))
            .child(labelled(kit, tr!("Password"), input))
            .child(reveal.el(kit, tr!("Show the password")))
            .child(hint(
                kit,
                tr!("Oryn keeps the password in memory only while the archive is open."),
            ))
            .child(trouble_line(kit, &trouble));
        let node = dialog::open(ui, kit, words, (WIDTH, None), content, &bar);
        ui.focus(at(&password));
        let dialog = UnlockDialog {
            kit: kit.clone(),
            node,
            locked,
            solved,
            tried: None,
            phase: Phase::Asks,
            password,
            reveal,
            trouble,
            bar,
        };
        dialog.reveal.show(ui, kit);
        dialog.fill(ui, "");
        dialog
    }

    fn fill(&self, ui: &mut Ui, trouble: &str) {
        show_trouble(ui, &self.trouble, trouble);
        let checks = self.phase != Phase::Asks;
        let note = if checks { tr!("Checking") } else { "" };
        let works = !checks && !is_empty(ui, &self.password);
        self.bar
            .show(ui, &self.kit, tr!("Unlock"), works, note, false);
    }
}

impl Utility for UnlockDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match (self.phase, finding) {
            (Phase::Checks, Finding::Done { .. }) => {
                self.phase = Phase::Fits;
                let password = self.tried.take();
                password.map(|password| self.solved.send(password));
            }
            (Phase::Checks, Finding::Refused(why) | Finding::Failed(why)) => {
                self.phase = Phase::Asks;
                self.fill(ui, &why);
                select(ui, &self.password);
            }
            _ => {}
        }
    }

    fn next(&mut self, _: &mut Ui) -> Then {
        match self.phase {
            Phase::Fits => Then::Close(None),
            _ => Then::Stay,
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Confirm if self.phase == Phase::Asks && !is_empty(ui, &self.password) => {
                let password = Secret::new(ui.input_text(at(&self.password)).unwrap_or_default());
                self.tried = Some(password.clone());
                self.phase = Phase::Checks;
                self.fill(ui, "");
                let locked = self.locked.clone();
                return Then::Run(Job::Unlock { locked, password });
            }
            Press::Reveal => self.reveal.turn(ui, &self.kit, &[&self.password]),
            Press::Retype => {
                let checked = std::mem::replace(&mut self.phase, Phase::Asks);
                self.fill(ui, "");
                if checked == Phase::Checks {
                    return Then::Halt;
                }
            }
            _ => {}
        }
        Then::Stay
    }

    fn settle(&mut self, _: &mut Ui) {}
}
