use std::path::PathBuf;

use organza::{El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, at, line};
use crate::message::Message;
use crate::work::Work;

const ROWS: f32 = 330.;

/// A program that the user runs by a name, with what comes after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnCommand {
    pub name: String,
    /// The program and its arguments as the user types them.
    pub line: String,
}

/// What a command of the user works with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunAt {
    pub folder: PathBuf,
    /// The selected file that has the cursor, or else the first one.
    pub file: Option<PathBuf>,
    pub selected: Vec<PathBuf>,
    /// The folder of the other pane.
    pub other: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProgramEdit {
    New,
    Change(usize),
    Remove(usize),
}

#[derive(Default)]
struct Form {
    before: Option<String>,
    name: Slot,
    line: Slot,
    waits: bool,
}

pub(crate) struct ProgramsDialog {
    kit: Kit,
    pub node: NodeId,
    bar: Bar,
    body: Slot,
    add: Slot,
    list: Vec<OwnCommand>,
    form: Option<Form>,
}

impl ProgramsDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, list: Vec<OwnCommand>) -> ProgramsDialog {
        let (body, bar) = (Slot::default(), Bar::default());
        let head = tr!("Your own commands");
        let content = div()
            .flex_col()
            .gap(14.)
            .px(22.)
            .pt(20.)
            .pb(16.)
            .child(title(head))
            .child(
                kit.widgets
                    .scroll_area(div().slot(&body).flex_col())
                    .max_h(ROWS)
                    .min_h_0(),
            );
        let node = dialog::open(ui, kit, head, (560., None), content, &bar);
        let mut dialog = ProgramsDialog {
            kit: kit.clone(),
            node,
            bar,
            body,
            add: Slot::default(),
            list,
            form: None,
        };
        dialog.show_list(ui);
        dialog
    }

    fn show_list(&mut self, ui: &mut Ui) {
        self.form = None;
        let (kit, body) = (&self.kit, at(&self.body));
        ui.clear_children(body);
        self.add = Slot::default();
        if self.list.is_empty() {
            let words = tr!("A command starts a program with the selected files. \
                It stands among all commands, and can have a shortcut.");
            ui.append(body, text(words).pb(12.).text_color(kit.colors.muted));
        }
        for (index, command) in self.list.iter().enumerate() {
            ui.append(body, row(kit, index, command));
        }
        let add = dialog::button(kit, tr!("Add a command"), program(ProgramEdit::New));
        let add = div().flex_row().pt(8.).child(add.slot(&self.add));
        ui.append(body, add);
        self.bar.show(ui, kit, tr!("Done"), true, "", false);
        self.bar.offer_cancel(ui, false);
        ui.focus(at(&self.add));
    }

    fn show_form(&mut self, ui: &mut Ui, command: Option<&OwnCommand>) {
        let (kit, body) = (&self.kit, at(&self.body));
        let form = Form {
            before: command.map(|command| command.name.clone()),
            ..Form::default()
        };
        let start = command.cloned().unwrap_or_default();
        ui.clear_children(body);
        let words = [
            tr!("Name").to_string(),
            tr!("Program and what comes after it").to_string(),
        ];
        let hint = |key: &'static str, words: &str| {
            div()
                .flex_row()
                .gap(8.)
                .child(text(key).w(22.).flex_shrink_0().font_weight(FONT_SEMIBOLD))
                .child(text(words).flex_1().min_w_0())
        };
        let hints = div()
            .flex_col()
            .gap(3.)
            .text_size(SMALL)
            .text_color(kit.colors.muted)
            .child(hint("%f", tr!("the file with the cursor")))
            .child(hint("%s", tr!("all selected files, each on its own")))
            .child(hint("%d", tr!("the open folder")))
            .child(hint("%o", tr!("the folder in the other pane")))
            .child(
                text(tr!(
                    "Put a program or a word with spaces in quotes. No shell reads the line."
                ))
                .pt(4.),
            );
        let el = div()
            .flex_col()
            .gap(12.)
            .child(labelled(
                kit,
                &words[0],
                field(kit, &words[0], &start.name, &form.name),
            ))
            .child(labelled(
                kit,
                &words[1],
                field(kit, &words[1], &start.line, &form.line).placeholder("zip -r files.zip %s"),
            ))
            .child(hints);
        ui.append(body, el);
        ui.focus(at(&form.name));
        self.form = Some(form);
        self.bar.offer_cancel(ui, true);
        self.retype(ui);
    }

    pub fn retype(&mut self, ui: &mut Ui) {
        if let Some(form) = &mut self.form {
            form.waits = false;
            let whole = [&form.name, &form.line].map(|field| !typed(ui, field).trim().is_empty());
            let whole = whole == [true, true];
            self.bar.show(ui, &self.kit, tr!("Save"), whole, "", false);
        }
    }

    pub fn edit(&mut self, ui: &mut Ui, edit: ProgramEdit) -> Option<Work> {
        match edit {
            ProgramEdit::New => self.show_form(ui, None),
            ProgramEdit::Change(index) => {
                let command = self.list.get(index)?.clone();
                self.show_form(ui, Some(&command));
            }
            ProgramEdit::Remove(index) => {
                return Some(Work::DropCommand(self.list.get(index)?.name.clone()));
            }
        }
        None
    }

    pub fn goes_back(&mut self, ui: &mut Ui) -> bool {
        let back = self.form.is_some();
        if back {
            self.show_list(ui);
        }
        back
    }

    pub fn work(&mut self, ui: &Ui) -> Result<Option<Work>, ()> {
        let Some(form) = &mut self.form else {
            return Ok(None);
        };
        let [name, line] = [&form.name, &form.line].map(|field| typed(ui, field));
        if form.waits || name.trim().is_empty() || line.trim().is_empty() {
            return Err(());
        }
        form.waits = true;
        Ok(Some(Work::PutCommand {
            before: form.before.clone(),
            command: OwnCommand { name, line },
        }))
    }

    pub fn show(&mut self, ui: &mut Ui, list: &[OwnCommand], trouble: Option<&str>) {
        let Some(why) = trouble else {
            self.list = list.to_vec();
            if self.form.as_ref().is_none_or(|form| form.waits) {
                self.show_list(ui);
            }
            return;
        };
        let word = match &mut self.form {
            Some(form) => {
                form.waits = false;
                tr!("Save")
            }
            None => tr!("Done"),
        };
        self.bar.show(ui, &self.kit, word, true, why, true);
    }
}

fn program(edit: ProgramEdit) -> Message {
    Message::Program(edit)
}

fn row(kit: &Kit, index: usize, command: &OwnCommand) -> El {
    let (name, words) = (&command.name, &command.line);
    let change = tr!("Change {name}", name = name);
    let remove = tr!("Remove {name}", name = name);
    div()
        .role(Role::Group)
        .access_label(name)
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(6.)
        .py(7.)
        .border_b(1.)
        .border_color(kit.colors.line)
        .child(
            div()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(line(name).font_weight(FONT_SEMIBOLD))
                .child(line(words).text_size(SMALL).text_color(kit.colors.muted)),
        )
        .child(kit.icon_button(
            Glyph::Pencil,
            16.,
            &change,
            program(ProgramEdit::Change(index)),
        ))
        .child(kit.icon_button(
            Glyph::Trash,
            16.,
            &remove,
            program(ProgramEdit::Remove(index)),
        ))
}
