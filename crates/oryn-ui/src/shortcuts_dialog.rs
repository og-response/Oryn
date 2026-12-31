use std::cell::Cell;
use std::rc::Rc;

use organza::style::Display;
use organza::{El, Key, NodeId, Role, Slot, Ui, div};
use oryn_words::tr;

use crate::commands::COMMANDS;
use crate::dialog::{self, Bar, field, title, typed};
use crate::icons::Glyph;
use crate::kit::{Kit, announce, announcer, at, line, show};
use crate::message::Message;
use crate::programs::OwnCommand;
use crate::shortcuts::{Action, ShortcutChange, change, refusal};

const ROW: f32 = 40.;
const ROWS: f32 = 10. * ROW;
const KEY: f32 = 210.;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShortcutEdit {
    Listen(usize),
    Press(Key),
    Remove(usize),
    Reset(usize),
    ResetAll,
}

struct Row {
    action: Action,
    name: String,
    english: &'static str,
    root: Slot,
    key: Slot,
    words: Slot,
    remove: Slot,
    reset: Slot,
}

enum State {
    Rests,
    Listens(usize),
    Taken { row: usize, key: Key },
}

pub(crate) struct ShortcutsDialog {
    kit: Kit,
    pub node: NodeId,
    bar: Bar,
    field: Slot,
    all: Slot,
    said: Slot,
    listens: Rc<Cell<bool>>,
    rows: Vec<Row>,
    state: State,
}

impl ShortcutsDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, programs: &[OwnCommand]) -> ShortcutsDialog {
        let [input, all, said] = <[Slot; 3]>::default();
        let (bar, listens) = (Bar::default(), Rc::new(Cell::new(false)));
        let row = |action, name: &str, english| Row {
            action,
            name: name.into(),
            english,
            root: Slot::default(),
            key: Slot::default(),
            words: Slot::default(),
            remove: Slot::default(),
            reset: Slot::default(),
        };
        let commands = COMMANDS.iter().map(|command| {
            row(
                Action::Command(command.id),
                command.name(),
                command.english(),
            )
        });
        let own = programs
            .iter()
            .map(|own| row(Action::Program(own.name.clone()), &own.name, ""));
        let rows: Vec<Row> = commands.chain(own).collect();
        let els = rows.iter().enumerate();
        let els: Vec<El> = els.map(|(at, row)| row.el(kit, at, &listens)).collect();
        let head = tr!("Keyboard shortcuts");
        let search = tr!("Search for a command");
        let content = div()
            .flex_col()
            .gap(12.)
            .px(22.)
            .pt(20.)
            .pb(12.)
            .child(
                div()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .child(title(head))
                    .child(
                        kit.text_button(tr!("Reset all"), "", edit(ShortcutEdit::ResetAll))
                            .slot(&all)
                            .text_color(kit.colors.accent),
                    ),
            )
            .child(field(kit, search, "", &input).placeholder(search))
            .child(
                kit.widgets
                    .scroll_area(div().flex_col().children(els))
                    .max_h(ROWS)
                    .min_h_0(),
            )
            .child(announcer(&said));
        let node = dialog::open(ui, kit, head, (640., None), content, &bar);
        ui.focus(at(&input));
        let mut dialog = ShortcutsDialog {
            kit: kit.clone(),
            node,
            bar,
            field: input,
            all,
            said,
            listens,
            rows,
            state: State::Rests,
        };
        dialog.show(ui, None);
        dialog
    }

    pub fn show(&mut self, ui: &mut Ui, trouble: Option<&str>) {
        self.state = State::Rests;
        self.listens.set(false);
        for index in 0..self.rows.len() {
            self.show_row(ui, index);
        }
        let changed = self.kit.keys.has_changes();
        show(ui, at(&self.all), Display::Flex, changed);
        self.note(ui, trouble.unwrap_or_default(), true);
        if ui.focused().is_none() {
            ui.focus(at(&self.field));
        }
    }

    fn note(&self, ui: &mut Ui, words: &str, bad: bool) {
        self.bar.show(ui, &self.kit, tr!("Done"), true, words, bad);
        self.bar.offer_cancel(ui, false);
        if !words.is_empty() {
            announce(ui, &self.said, words);
        }
    }

    fn show_row(&self, ui: &mut Ui, index: usize) {
        let row = &self.rows[index];
        let keys = self.kit.keys.keys(&row.action);
        let listens = matches!(self.state, State::Listens(at) if at == index);
        let labels: Vec<String> = keys.iter().map(Key::label).collect();
        let words = match listens {
            true => tr!("Press the keys").to_string(),
            false if labels.is_empty() => tr!("None").into(),
            false => labels.join("   "),
        };
        let colors = &self.kit.colors;
        let color = match (listens, labels.is_empty()) {
            (true, _) => colors.accent,
            (false, true) => colors.dim,
            (false, false) => colors.text,
        };
        ui.set_text(at(&row.words), &words);
        ui.set_text_color(at(&row.words), color);
        let label = tr!(
            "Shortcut of {name}: {key}",
            name = row.name,
            key = match listens {
                true => words,
                false if labels.is_empty() => words,
                false => labels.join(", "),
            }
        );
        ui.set_access(at(&row.key), |a| a.label = Some(label));
        let changed = self.kit.keys.is_changed(&row.action);
        let focused = ui.focused().is_some();
        show(ui, at(&row.remove), Display::Flex, !keys.is_empty());
        show(ui, at(&row.reset), Display::Flex, changed);
        if focused && ui.focused().is_none() {
            ui.focus(at(&row.key));
        }
    }

    pub fn filter(&self, ui: &mut Ui) {
        let query = typed(ui, &self.field).to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        for row in &self.rows {
            let keys = self.kit.keys.keys(&row.action);
            let keys = keys.iter().map(Key::label).collect::<Vec<_>>().join(" ");
            let text = format!("{} {} {keys}", row.name, row.english).to_lowercase();
            let fits = words.iter().all(|word| text.contains(word));
            show(ui, at(&row.root), Display::Flex, fits);
        }
    }

    pub fn edit(&mut self, ui: &mut Ui, edit: ShortcutEdit) -> Vec<ShortcutChange> {
        let keys = self.kit.keys.clone();
        match (edit, &self.state) {
            (ShortcutEdit::Listen(index), _) => {
                self.show(ui, None);
                self.state = State::Listens(index);
                self.listens.set(true);
                self.show_row(ui, index);
                ui.focus(at(&self.rows[index].key));
                let words = tr!("Press the new keys, or Escape to leave them as they are");
                self.note(ui, words, false);
            }
            (ShortcutEdit::Press(key), &State::Listens(row)) => {
                let action = self.rows[row].action.clone();
                if let Some(why) = refusal(&key) {
                    self.note(ui, why, true);
                    return Vec::new();
                }
                let owner = keys.owner(&key).filter(|owner| *owner != action);
                let Some(owner) = owner else {
                    return keys.give(&action, &key);
                };
                let words = tr!(
                    "{key} is taken by “{name}”",
                    key = key.label(),
                    name = self.name_of(&owner)
                );
                self.state = State::Taken { row, key };
                self.listens.set(false);
                self.show_row(ui, row);
                self.bar
                    .show(ui, &self.kit, tr!("Replace"), true, &words, true);
                self.bar.offer_cancel(ui, true);
                self.bar.focus(ui);
                announce(ui, &self.said, &words);
            }
            (ShortcutEdit::Press(_), _) => {}
            (ShortcutEdit::Remove(index), _) => {
                return vec![change(&self.rows[index].action, &[])];
            }
            (ShortcutEdit::Reset(index), _) => return keys.reset(&self.rows[index].action),
            (ShortcutEdit::ResetAll, _) => return keys.reset_all(),
        }
        Vec::new()
    }

    fn name_of(&self, action: &Action) -> String {
        let row = self.rows.iter().find(|row| row.action == *action);
        row.map(|row| row.name.clone())
            .unwrap_or_else(|| action.name())
    }

    pub fn goes_back(&mut self, ui: &mut Ui) -> bool {
        let row = match self.state {
            State::Rests => return false,
            State::Listens(row) | State::Taken { row, .. } => row,
        };
        self.show(ui, None);
        ui.focus(at(&self.rows[row].key));
        true
    }

    pub fn take(&mut self, ui: &mut Ui) -> Option<Vec<ShortcutChange>> {
        let State::Taken { row, key } = &self.state else {
            return None;
        };
        let row = &self.rows[*row];
        let changes = self.kit.keys.give(&row.action, key);
        ui.focus(at(&row.key));
        Some(changes)
    }
}

fn edit(edit: ShortcutEdit) -> Message {
    Message::Shortcut(edit)
}

impl Row {
    fn el(&self, kit: &Kit, index: usize, listens: &Rc<Cell<bool>>) -> El {
        let (inbox, listens) = (kit.inbox.clone(), listens.clone());
        let key = kit
            .control("", edit(ShortcutEdit::Listen(index)))
            .slot(&self.key)
            .w(KEY)
            .h(28.)
            .px(10.)
            .bg(kit.colors.field)
            .border(1.)
            .border_color(kit.colors.line)
            .on_key(move |ui, _, key| {
                let takes = listens.get() && key.name != "escape";
                if takes {
                    inbox.send(ui, edit(ShortcutEdit::Press(key.clone())));
                }
                takes
            })
            .child(line("").slot(&self.words).flex_1());
        let remove = tr!("Remove the shortcut of {name}", name = self.name);
        let reset = tr!("Reset the shortcut of {name}", name = self.name);
        let button = |glyph, label: &str, message, slot: &Slot| {
            let button = kit.icon_button(glyph, 14., label, edit(message));
            div().w(32.).flex_shrink_0().child(button.slot(slot))
        };
        div()
            .slot(&self.root)
            .role(Role::Group)
            .access_label(&self.name[..])
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(4.)
            .h(ROW)
            .border_b(1.)
            .border_color(kit.colors.line)
            .child(line(&self.name[..]).flex_1())
            .child(button(
                Glyph::Undo,
                &reset,
                ShortcutEdit::Reset(index),
                &self.reset,
            ))
            .child(key)
            .child(button(
                Glyph::Close,
                &remove,
                ShortcutEdit::Remove(index),
                &self.remove,
            ))
    }
}
