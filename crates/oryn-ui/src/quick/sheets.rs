use organza::style::Display;
use organza::{AccessValue, Color, El, NodeId, Role, Slot, Ui, VirtualList, div, point, text};
use oryn_words::tr;

use super::{Act, PAD};
use crate::contents::Sheet;
use crate::kit::{Kit, SMALL, at, line, show};
use crate::message::Message;

const ROW: f32 = 25.;
const LETTER: f32 = SMALL * 0.74;
const INSIDE: f32 = 8.;
const FEWEST: usize = 5;
const MOST: usize = 42;

pub(super) struct Sheets {
    sheets: Vec<Sheet>,
    chosen: usize,
    list: VirtualList,
    widths: Vec<f32>,
    marks: f32,
    names: Vec<Slot>,
    letters: Slot,
    moved: f32,
}

impl Sheets {
    pub fn new(ui: &mut Ui, kit: &Kit, body: NodeId, top: NodeId, sheets: Vec<Sheet>) -> Sheets {
        let names: Vec<Slot> = sheets.iter().map(|_| Slot::default()).collect();
        let buttons = sheets.iter().zip(&names).enumerate();
        let buttons = buttons.map(|(index, (sheet, slot))| {
            let message = Message::Quick(Act::Sheet(index));
            kit.control(&sheet.name, message)
                .slot(slot)
                .h(28.)
                .px(10.)
                .child(line(sheet.name.as_str()).max_w(220.))
        });
        let row = div()
            .role(Role::Group)
            .access_label(tr!("Sheets"))
            .flex_row()
            .gap(4.)
            .px(PAD - INSIDE)
            .py(6.)
            .overflow_x_scroll()
            .children(buttons);
        if sheets.len() > 1 {
            ui.append(top, row);
        }
        let letters = Slot::default();
        ui.append(top, div().overflow_hidden().child(div().slot(&letters)));
        show(ui, top, Display::Block, true);
        let mut all = Sheets {
            list: VirtualList::new(ui, body, 0, ROW),
            sheets,
            chosen: 0,
            widths: Vec::new(),
            marks: 0.,
            names,
            letters,
            moved: 0.,
        };
        all.choose(ui, kit, 0);
        all
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    pub fn is_cut(&self) -> bool {
        self.sheets.get(self.chosen).is_some_and(|sheet| sheet.cut)
    }

    pub fn choose(&mut self, ui: &mut Ui, kit: &Kit, index: usize) {
        let Some(sheet) = self.sheets.get(index) else {
            return;
        };
        self.chosen = index;
        if self.sheets.len() > 1 {
            for (at_index, name) in self.names.iter().enumerate() {
                let on = at_index == index;
                ui.set_access(at(name), |a| a.value = AccessValue::Toggled(on));
                let color = if on {
                    kit.colors.accent.opacity(0.16)
                } else {
                    Color::TRANSPARENT
                };
                ui.set_paint(at(name), |p| p.bg = color);
            }
        }
        self.widths = widths(&sheet.rows);
        self.marks = (sheet.rows.len().to_string().len().max(2)) as f32 * LETTER + 2. * INSIDE;
        let body = self.list.container();
        self.list = VirtualList::new(ui, body, sheet.rows.len(), ROW).with_overscan(4. * ROW);
        ui.scroll_to(body, 0.);
        ui.scroll_to_x(body, 0.);
        let letters = at(&self.letters);
        ui.clear_children(letters);
        let heads = self.widths.iter().enumerate();
        let heads = heads.map(|(index, &width)| cell(kit, &letter(index), width).text_center());
        let heads = div()
            .flex_row()
            .w(self.width())
            .pl(PAD)
            .text_color(kit.colors.dim)
            .child(cell(kit, "", self.marks))
            .children(heads);
        ui.append(letters, heads);
    }

    fn width(&self) -> f32 {
        self.widths.iter().sum::<f32>() + self.marks + 2. * PAD
    }

    pub fn settle(&mut self, ui: &mut Ui, kit: &Kit) {
        let (rows, widths) = (&self.sheets[self.chosen].rows, &self.widths);
        let (marks, whole) = (self.marks, self.width());
        self.list.update(ui, &mut |_, index| {
            let mark = cell(kit, &(index + 1).to_string(), marks).text_right();
            let row = &rows[index];
            let cells = widths.iter().enumerate().map(|(column, &width)| {
                let words = row.get(column).map_or("", String::as_str);
                let cell = cell(kit, words, width);
                if is_number(words) {
                    cell.text_right().tabular_numbers()
                } else {
                    cell
                }
            });
            div()
                .flex_row()
                .w(whole)
                .pl(PAD)
                .child(mark.text_color(kit.colors.dim))
                .children(cells)
        });
        let moved = ui.scroll_x(self.list.container()).unwrap_or(0.);
        if moved != self.moved {
            self.moved = moved;
            ui.set_paint(at(&self.letters), |p| {
                p.transform.translate = point(-moved, 0.);
            });
        }
    }
}

fn cell(kit: &Kit, words: &str, width: f32) -> El {
    text(words)
        .whitespace_nowrap()
        .truncate()
        .overflow_hidden()
        .flex_shrink_0()
        .w(width)
        .h(ROW)
        .px(INSIDE)
        .text_size(SMALL)
        .line_height(ROW - 1.)
        .border_b(1.)
        .border_r(1.)
        .border_color(kit.colors.line)
}

fn widths(rows: &[Vec<String>]) -> Vec<f32> {
    let mut most: Vec<usize> = Vec::new();
    for row in rows {
        most.resize(most.len().max(row.len()), FEWEST);
        for (most, words) in most.iter_mut().zip(row) {
            *most = (*most).max(words.chars().take(MOST).count());
        }
    }
    let width = |letters| (letters as f32 * LETTER + 2. * INSIDE).ceil();
    most.into_iter().map(width).collect()
}

fn is_number(words: &str) -> bool {
    words.parse::<f64>().is_ok_and(f64::is_finite)
}

fn letter(mut index: usize) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(char::from(b'A' + (index % 26) as u8));
        if index < 26 {
            return letters.iter().rev().collect();
        }
        index = index / 26 - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_have_the_letters_of_a_spreadsheet() {
        let letters = [0, 25, 26, 51, 52, 701, 702].map(letter);
        assert_eq!(letters, ["A", "Z", "AA", "AZ", "BA", "ZZ", "AAA"]);
    }

    #[test]
    fn a_column_is_as_wide_as_its_longest_cell_up_to_a_limit() {
        let row = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let long = "x".repeat(500);
        let found = widths(&[row(&["a"]), row(&["a", "ten letters", &long])]);
        let width = |letters: usize| (letters as f32 * LETTER + 2. * INSIDE).ceil();
        assert_eq!(found, [width(FEWEST), width(11), width(MOST)]);
    }

    #[test]
    fn only_numbers_stand_at_the_right() {
        assert!(is_number("12") && is_number("-1.5"));
        assert!(!is_number("") && !is_number("12 kg") && !is_number("nan"));
    }
}
