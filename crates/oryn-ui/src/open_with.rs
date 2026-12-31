use std::path::PathBuf;

use organza::{NodeId, Slot, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, button, field, labelled, note, title, typed};
use crate::format::items;
use crate::kit::{Kit, at};
use crate::message::Message;
use crate::system::MAC;
use crate::work::Work;

const SHOWN: usize = 4;

pub(crate) struct OpenWithDialog {
    kit: Kit,
    pub node: NodeId,
    files: Vec<PathBuf>,
    program: Slot,
    bar: Bar,
}

impl OpenWithDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        files: Vec<PathBuf>,
        recent: Vec<String>,
    ) -> OpenWithDialog {
        let (program, bar) = (Slot::default(), Bar::default());
        let what = match &files[..] {
            [file] => file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            files => items(files.len()),
        };
        let words = tr!("Open {what} with", what = what);
        let label = match MAC {
            true => tr!("Name of the app"),
            false => tr!("Program, such as gimp or a path in quotes"),
        };
        let start = recent.first().cloned().unwrap_or_default();
        let known = recent.into_iter().take(SHOWN).map(|line| {
            let name = line.clone();
            button(kit, &name, Message::TakeProgram(line))
                .h(28.)
                .min_w_0()
                .overflow_hidden()
        });
        let known: Vec<_> = known.collect();
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(labelled(kit, label, field(kit, label, &start, &program)))
            .when(!known.is_empty(), |el| {
                el.child(
                    div()
                        .flex_col()
                        .gap(6.)
                        .child(note(kit, tr!("Used before")))
                        .child(div().flex_row().flex_wrap().gap(6.).children(known)),
                )
            });
        let node = dialog::open(ui, kit, &words, (460., None), content, &bar);
        ui.focus(at(&program));
        ui.set_input_selection(at(&program), 0..start.len());
        let dialog = OpenWithDialog {
            kit: kit.clone(),
            node,
            files,
            program,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    fn line(&self, ui: &Ui) -> String {
        typed(ui, &self.program).trim().into()
    }

    pub fn take(&self, ui: &mut Ui, line: &str) {
        ui.set_input_text(at(&self.program), line);
        ui.focus(at(&self.program));
        self.show(ui);
    }

    pub fn show(&self, ui: &mut Ui) {
        let works = !self.line(ui).is_empty();
        self.bar.show(ui, &self.kit, tr!("Open"), works, "", false);
    }

    pub fn work(&self, ui: &Ui) -> Result<Work, ()> {
        let program = self.line(ui);
        if program.is_empty() {
            return Err(());
        }
        Ok(Work::OpenWith {
            files: self.files.clone(),
            program,
        })
    }
}
