use organza::{
    Color, El, FONT_SEMIBOLD, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text,
};
use organza_markdown::MarkdownStyle;
use oryn_words::tr;

use crate::git::{DiffKind, DiffLine, GitDiff};
use crate::kit::{Kit, SMALL, at, line};

const LINE: f32 = 20.;

struct LineCells {
    old: Slot,
    new: Slot,
    text: Slot,
}

#[derive(Default)]
pub(crate) struct DiffParts {
    title: Slot,
    about: Slot,
    body: Slot,
}

pub(crate) struct DiffPage {
    kit: Kit,
    parts: DiffParts,
    lines: Vec<DiffLine>,
    rows: VirtualGrid<LineCells>,
}

pub(crate) fn band(kit: &Kit) -> El {
    div()
        .h(34.)
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(8.)
        .px(12.)
        .border_b(1.)
        .border_color(kit.colors.line)
}

impl DiffParts {
    pub fn el(&self, kit: &Kit) -> El {
        let about = line("").slot(&self.about).flex_1();
        let body = kit.widgets.scroll_area(div().slot(&self.body).relative());
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_col()
            .child(
                band(kit)
                    .child(line("").slot(&self.title).font_weight(FONT_SEMIBOLD))
                    .child(about.text_size(SMALL).text_color(kit.colors.muted)),
            )
            .child(body.flex_1().min_h_0())
    }

    pub fn page(self, kit: &Kit) -> DiffPage {
        let shape = GridShape::rows(LINE).padding(6., 0., 6.);
        DiffPage {
            kit: kit.clone(),
            rows: VirtualGrid::new(at(&self.body), shape),
            parts: self,
            lines: Vec::new(),
        }
    }
}

impl DiffPage {
    pub fn call(&self, ui: &mut Ui, title: &str) {
        ui.set_text(at(&self.parts.title), title);
    }

    pub fn clear(&mut self, ui: &mut Ui) {
        self.set(ui, Vec::new(), "");
    }

    pub fn show(&mut self, ui: &mut Ui, diff: GitDiff) {
        let about = match () {
            _ if diff.binary => tr!("This file is no text").into(),
            _ if diff.lines.is_empty() => tr!("There is nothing to show").into(),
            _ if diff.more => tr!("Only the start is shown").into(),
            _ => {
                let count = |kind| diff.lines.iter().filter(|line| line.kind == kind).count();
                let (new, old) = (count(DiffKind::Added), count(DiffKind::Removed));
                format!("+{new} −{old}")
            }
        };
        self.set(ui, diff.lines, &about);
    }

    pub fn say(&mut self, ui: &mut Ui, words: &str) {
        let lines = words.lines().map(|text| DiffLine {
            kind: DiffKind::Same,
            old: None,
            new: None,
            text: text.into(),
        });
        self.set(ui, lines.collect(), "");
    }

    fn set(&mut self, ui: &mut Ui, lines: Vec<DiffLine>, about: &str) {
        ui.set_text(at(&self.parts.about), about);
        if self.lines == lines {
            return;
        }
        self.lines = lines;
        self.rows.set_count(self.lines.len());
        self.rows.scroll_to(ui, 0.);
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        let (kit, lines) = (&self.kit, &self.lines);
        self.rows
            .update(ui, &mut |_| line_cells(kit), &mut |ui, cell| {
                if let Some(line) = lines.get(cell.index) {
                    cell.state.show(ui, kit, cell.node, line);
                }
            });
    }
}

impl LineCells {
    fn show(&self, ui: &mut Ui, kit: &Kit, node: NodeId, line: &DiffLine) {
        let number = |number: Option<usize>| number.map_or(String::new(), |n| n.to_string());
        ui.set_text(at(&self.old), &number(line.old));
        ui.set_text(at(&self.new), &number(line.new));
        ui.set_text(at(&self.text), &shown(&line.text));
        let (text, bg) = match line.kind {
            DiffKind::Part => (kit.colors.dim, kit.colors.segment),
            DiffKind::Same => (kit.colors.text, Color::TRANSPARENT),
            DiffKind::Added => (kit.colors.text, kit.colors.good.opacity(0.14)),
            DiffKind::Removed => (kit.colors.text, kit.colors.danger.opacity(0.14)),
        };
        ui.set_text_color(at(&self.text), text);
        ui.set_bg(node, bg);
        let says = match line.kind {
            DiffKind::Added => tr!("Added: {line}", line = line.text),
            DiffKind::Removed => tr!("Removed: {line}", line = line.text),
            _ => line.text.clone(),
        };
        ui.set_access(node, |a| a.label = Some(says));
    }
}

pub(crate) fn shown(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\t' => shown.push_str("\u{a0}\u{a0}\u{a0}\u{a0}"),
            ' ' => shown.push('\u{a0}'),
            letter if letter.is_control() => shown.push('\u{fffd}'),
            letter => shown.push(letter),
        }
    }
    shown
}

fn line_cells(kit: &Kit) -> (El, LineCells) {
    let cells = LineCells {
        old: Slot::default(),
        new: Slot::default(),
        text: Slot::default(),
    };
    let number = |slot: &Slot| {
        text("")
            .slot(slot)
            .w(44.)
            .flex_shrink_0()
            .whitespace_nowrap()
            .text_right()
            .text_color(kit.colors.dim)
            .access_hidden()
    };
    let el = div()
        .role(Role::ListItem)
        .flex_row()
        .items_center()
        .gap(6.)
        .pr(12.)
        .font_family(&MarkdownStyle::new(&kit.widgets).mono)
        .text_size(SMALL)
        .child(number(&cells.old))
        .child(number(&cells.new))
        .child(line("").slot(&cells.text).flex_1().pl(8.).access_hidden());
    (el, cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_its_room_and_shows_no_control_characters() {
        assert_eq!(
            shown("\ta \u{1b}"),
            "\u{a0}\u{a0}\u{a0}\u{a0}a\u{a0}\u{fffd}"
        );
    }
}
