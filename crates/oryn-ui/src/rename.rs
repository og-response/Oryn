//! Other names for many files at once: the rule that makes them, and the dialog.

use organza::{
    Color, El, FONT_SEMIBOLD, GridCell, GridShape, NodeId, Slot, Ui, VirtualGrid, div, span, text,
};
use organza_files::Listing;
use oryn_words::{later, tr, translated};

use crate::dialog::{self, Bar, field, labelled, note, title, typed};
use crate::kind::{Kind, kind};
use crate::kit::{Kit, Segments, at, line};
use crate::message::Message;
use crate::names::{Taken, split};
use crate::symbol::{Frame, Symbol};
use crate::work::Work;

/// What happens to the letters of a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Letters {
    #[default]
    AsIs,
    Lower,
    Upper,
}

impl Letters {
    const ALL: [(&str, Letters); 3] = [
        (later!("As is"), Letters::AsIs),
        (later!("lower"), Letters::Lower),
        (later!("UPPER"), Letters::Upper),
    ];
}

/// How new names are made of old ones. The ending of a file stays.
#[derive(Default)]
struct Rule {
    find: String,
    replace: String,
    before: String,
    letters: Letters,
    number: bool,
}

/// A new name in pieces, and whether each is new in it.
type Pieces = Vec<(String, bool)>;

impl Rule {
    /// The new name of `name`, which is the one at `index` of `count`.
    fn apply(&self, name: &str, folder: bool, index: usize, count: usize) -> Pieces {
        let (stem, ending) = split(name, folder);
        let letters = |text: &str| match self.letters {
            Letters::AsIs => text.to_string(),
            Letters::Lower => text.to_lowercase(),
            Letters::Upper => text.to_uppercase(),
        };
        let mut pieces = vec![(letters(&self.before), true)];
        if self.find.is_empty() {
            pieces.push((letters(stem), false));
        } else {
            for (i, part) in stem.split(&self.find).enumerate() {
                if i > 0 {
                    pieces.push((letters(&self.replace), true));
                }
                pieces.push((letters(part), false));
            }
        }
        if self.number {
            let digits = count.to_string().len().max(2);
            pieces.push((format!("-{:0digits$}", index + 1), true));
        }
        pieces.push((ending.into(), false));
        pieces.retain(|(text, _)| !text.is_empty());
        pieces
    }
}

fn whole(pieces: &Pieces) -> String {
    pieces.iter().map(|(text, _)| text.as_str()).collect()
}

/// A file that gets another name.
struct File {
    name: String,
    folder: bool,
}

/// What the new names come to.
#[derive(Default)]
struct Plan {
    /// The files that get another name, each with it.
    names: Vec<(String, String)>,
    /// How many would get a name that they cannot have.
    bad: usize,
}

fn plan(rule: &Rule, files: &[File], taken: &Taken) -> Plan {
    let (mut plan, mut given) = (Plan::default(), Taken::default());
    for (i, file) in files.iter().enumerate() {
        let new = whole(&rule.apply(&file.name, file.folder, i, files.len()));
        if !given.take(&new) || taken.trouble(&new).is_some() {
            plan.bad += 1;
        }
        if new != file.name {
            plan.names.push((file.name.clone(), new));
        }
    }
    plan
}

/// The nodes of a row: the symbol, the name now and the name after.
#[derive(Default)]
struct Row {
    symbol: Symbol,
    now: Slot,
    after: Slot,
}

const SIDE: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 4.,
};

pub(crate) struct RenameDialog {
    kit: Kit,
    pub node: NodeId,
    folder: String,
    files: Vec<File>,
    taken: Taken,
    rule: Rule,
    plan: Plan,
    fields: [Slot; 3],
    letters: Segments,
    rows: VirtualGrid<Row>,
    bar: Bar,
}

fn rename_words(count: usize) -> String {
    tr!("Rename {count} item", "Rename {count} items", count = count)
}

impl RenameDialog {
    /// Asks for other names for `chosen`, entries of the folder at `folder`.
    /// The names of its other files are `taken`.
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        folder: &str,
        entries: &Listing,
        chosen: &[u32],
        taken: Taken,
    ) -> RenameDialog {
        let files: Vec<File> = chosen
            .iter()
            .map(|&i| entries.get(i as usize))
            .map(|entry| File {
                name: entry.name.into(),
                folder: entry.folder,
            })
            .collect();
        let (fields, letters, bar) = (<[Slot; 3]>::default(), Segments::new(3), Bar::default());
        let body = Slot::default();
        let words = rename_words(files.len());
        let labels = [tr!("Find"), tr!("Replace with"), tr!("Add before the name")];
        let inputs = labels
            .iter()
            .zip(&fields)
            .map(|(label, slot)| labelled(kit, label, field(kit, label, "", slot)));
        let messages = Letters::ALL.map(|(_, letters)| Message::Letters(letters));
        let inbox = kit.inbox.clone();
        // The surface of the widgets is the knob of a switch, here on a fill.
        let widgets = organza_widgets::Theme {
            accent: kit.colors.fill,
            surface: Color::WHITE,
            ..kit.widgets.clone()
        };
        let number = widgets
            .switch(false, move |ui, on| inbox.send(ui, Message::Number(on)))
            .access_label(tr!("Number the files"));
        let form = div()
            .w(304.)
            .flex_shrink_0()
            .flex_col()
            .gap(14.)
            .p(22.)
            .border_r(1.)
            .border_color(kit.colors.line)
            .child(title(&words))
            .children(inputs)
            .child(labelled(
                kit,
                tr!("Letters"),
                letters.el(kit, tr!("Letters"), messages),
            ))
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(text(tr!("Number the files")).access_hidden())
                    .child(number),
            );
        let head = |words| div().flex_1().min_w_0().child(note(kit, words));
        let table = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .pt(14.)
            .child(
                div()
                    .h(30.)
                    .flex_shrink_0()
                    .flex_row()
                    .items_center()
                    .gap(28.)
                    .pl(22.)
                    // The rows end before the scroll bar, which is 8 wide.
                    .pr(30.)
                    .child(head(tr!("Now")))
                    .child(head(tr!("After"))),
            )
            .child(
                kit.widgets
                    .scroll_area(div().slot(&body).relative())
                    .flex_1()
                    .min_h_0(),
            );
        let content = div().flex_row().child(form).child(table);
        let node = dialog::open(ui, kit, tr!("Rename"), (900., Some(520.)), content, &bar);
        ui.focus(at(&fields[0]));
        let rows = VirtualGrid::new(at(&body), GridShape::rows(40.).padding(22., 0., 12.));
        let mut dialog = RenameDialog {
            kit: kit.clone(),
            node,
            folder: folder.into(),
            files,
            taken,
            rule: Rule::default(),
            plan: Plan::default(),
            fields,
            letters,
            rows,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    /// Reads the fields and shows what they come to.
    pub fn show(&mut self, ui: &mut Ui) {
        let [find, replace, before] = &self.fields;
        self.rule.find = typed(ui, find);
        self.rule.replace = typed(ui, replace);
        self.rule.before = typed(ui, before);
        self.plan = plan(&self.rule, &self.files, &self.taken);
        let on = self.rule.letters;
        let words = Letters::ALL.map(|(label, letters)| (translated(label).into(), letters == on));
        self.letters.show(ui, &self.kit, words);
        self.rows.set_count(self.files.len());
        let (bad, count) = (self.plan.bad, self.plan.names.len());
        let note = match (bad, count) {
            (0, 0) => tr!("Nothing changes yet.").into(),
            (0, _) => tr!("Undo brings the old names back.").into(),
            _ => tr!(
                "{count} item would get a name that is taken or not allowed.",
                "{count} items would get a name that is taken or not allowed.",
                count = bad,
            ),
        };
        let go = rename_words(count);
        let works = bad == 0 && count > 0;
        self.bar.show(ui, &self.kit, &go, works, &note, bad > 0);
    }

    pub fn set_letters(&mut self, ui: &mut Ui, letters: Letters) {
        self.rule.letters = letters;
        self.show(ui);
    }

    pub fn set_number(&mut self, ui: &mut Ui, on: bool) {
        self.rule.number = on;
        self.show(ui);
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        let (kit, rule, files) = (&self.kit, &self.rule, &self.files);
        self.rows.update(ui, &mut |_| row(kit), &mut |ui, cell| {
            fill(ui, cell, kit, rule, files);
        });
    }

    /// The new names, or an error when they cannot all be given.
    pub fn work(&self) -> Result<Option<Work>, ()> {
        if self.plan.bad > 0 || self.plan.names.is_empty() {
            return Err(());
        }
        Ok(Some(Work::Rename {
            folder: self.folder.clone(),
            names: self.plan.names.clone(),
        }))
    }
}

fn row(kit: &Kit) -> (El, Row) {
    let row = Row::default();
    let half = || div().flex_1().min_w_0().flex_row().items_center().gap(10.);
    let el = div()
        .flex_row()
        .items_center()
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(
            half()
                .child(row.symbol.el(kit, SIDE))
                .child(line("").slot(&row.now).text_color(kit.colors.muted)),
        )
        .child(
            text("→")
                .access_hidden()
                .w(28.)
                .flex_shrink_0()
                .text_center()
                .text_color(kit.colors.dim),
        )
        .child(half().child(line("").slot(&row.after)));
    (el, row)
}

fn fill(ui: &mut Ui, cell: &GridCell<Row>, kit: &Kit, rule: &Rule, files: &[File]) {
    let Some(file) = files.get(cell.index) else {
        return;
    };
    let kind: Kind = kind(&file.name, file.folder);
    cell.state.symbol.show(ui, &kind, None);
    ui.set_text(at(&cell.state.now), &file.name);
    let pieces = rule.apply(&file.name, file.folder, cell.index, files.len());
    let spans = pieces.iter().map(|(text, new)| {
        let piece = span(text.as_str());
        if *new {
            piece
                .text_color(kit.colors.accent)
                .font_weight(FONT_SEMIBOLD)
        } else {
            piece
        }
    });
    ui.set_rich_text(at(&cell.state.after), spans);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn renamed(rule: &Rule, names: &[&str]) -> (Vec<String>, usize) {
        let files: Vec<File> = names
            .iter()
            .map(|name| File {
                name: name.trim_end_matches('/').into(),
                folder: name.ends_with('/'),
            })
            .collect();
        let new = files.iter().enumerate();
        let new = new.map(|(i, f)| whole(&rule.apply(&f.name, f.folder, i, files.len())));
        let mut taken = Taken::default();
        taken.take("Taken.png");
        (new.collect(), plan(rule, &files, &taken).bad)
    }

    #[test]
    fn a_rule_changes_the_name_and_leaves_the_ending() {
        let rule = Rule {
            find: "Frame".into(),
            replace: "Cover".into(),
            before: "My ".into(),
            number: true,
            ..Rule::default()
        };
        let (new, bad) = renamed(&rule, &["Frame 1 Frame.png", "png.png", "v1.2/"]);
        assert_eq!(
            new,
            ["My Cover 1 Cover-01.png", "My png-02.png", "My v1.2-03"]
        );
        assert_eq!(bad, 0);
        let upper = Rule {
            letters: Letters::Upper,
            ..Rule::default()
        };
        assert_eq!(renamed(&upper, &["Ёлка.txt"]).0, ["ЁЛКА.txt"]);
    }

    #[test]
    fn names_that_meet_are_told_and_a_swap_of_names_is_not() {
        let rule = |find: &str, replace: &str| Rule {
            find: find.into(),
            replace: replace.into(),
            ..Rule::default()
        };
        assert_eq!(renamed(&rule("1", ""), &["a1.png", "a.png"]).1, 1);
        assert_eq!(renamed(&rule("a1", "Taken"), &["a1.png"]).1, 1);
        // On Linux it is another name.
        let same = usize::from(!cfg!(target_os = "linux"));
        assert_eq!(renamed(&rule("a1", "taken"), &["a1.png"]).1, same);
        assert_eq!(renamed(&rule("a1", ""), &["a1.png", "b.png"]).1, 1);
        assert_eq!(renamed(&rule("a", "a/b"), &["a.png"]).1, 1);
        // `2` goes to `22` and `22` to `2222`: none is in the way of another.
        assert_eq!(renamed(&rule("2", "22"), &["2.png", "22.png"]).1, 0);
    }
}
