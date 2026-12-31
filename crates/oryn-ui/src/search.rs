//! What a user searches for, what is found, and the dialog that asks for it.

use organza::{NodeId, Slot, Ui, div, text};
use oryn_words::{later, tr, translated};

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::folder::Crumb;
use crate::kit::{Kit, Switch, at};
use crate::message::Message;
use crate::work::Work;

/// What to search for in a folder and in those below it. The texts are as the
/// user wrote them, and one that is empty leaves its part open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub folder: String,
    pub name: String,
    /// What the text in a file holds.
    pub text: String,
    /// The size, such as ">10 MB".
    pub size: String,
    /// When it was last changed, such as "7d".
    pub modified: String,
    /// Whether "a" and "A" are two letters.
    pub case: bool,
    /// Whether the name and the text are regular expressions.
    pub regex: bool,
    /// Whether it goes into files and folders that the system hides.
    pub hidden: bool,
    /// Whether it stays in the folder and does not go into those below it.
    pub here: bool,
}

impl Search {
    fn is_empty(&self) -> bool {
        let given = [&self.name, &self.size, &self.modified];
        self.text.is_empty() && given.iter().all(|text| text.trim().is_empty())
    }

    /// The name of the tab with the results.
    pub(crate) fn label(&self) -> String {
        let given = [&self.name, &self.text, &self.size, &self.modified].into_iter();
        let given: Vec<&str> = given
            .map(|text| text.trim())
            .filter(|t| !t.is_empty())
            .collect();
        tr!("Search: {words}", words = given.join(", "))
    }
}

/// A file or a folder that a search has found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    /// The whole path of the folder that it is in.
    pub parent: String,
    pub name: String,
    /// Whether it is a folder, or a link to one.
    pub folder: bool,
    pub link: bool,
    pub hidden: bool,
    pub size: u64,
    /// The time of the last change, in seconds since 1970 in UTC.
    pub modified: i64,
}

/// How a search ended that nobody stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    /// Whether there is more than was passed on.
    pub more: bool,
    /// How many files and folders could not be read.
    pub unread: usize,
}

/// An option in the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flag {
    Below,
    Case,
    Regex,
    Hidden,
}

const FLAGS: [(&str, Flag); 4] = [
    (later!("Subfolders"), Flag::Below),
    (later!("Match case"), Flag::Case),
    (later!("Regular expressions"), Flag::Regex),
    (later!("Hidden files"), Flag::Hidden),
];
const EMPTY: &str = later!("Type a name, some text, a size or a date to search for.");

pub(crate) struct SearchDialog {
    kit: Kit,
    pub node: NodeId,
    /// The way to the folder that is searched.
    pub trail: Vec<Crumb>,
    pub search: Search,
    /// The name, the text, the size and the date.
    fields: [Slot; 4],
    flags: [Switch; 4],
    note: Slot,
    bar: Bar,
    /// The search that the host was asked for and has not begun.
    pub waits: Option<u32>,
}

impl SearchDialog {
    /// Asks what to search for in the folder at the end of `trail`. It starts as `search`.
    pub fn open(ui: &mut Ui, kit: &Kit, trail: Vec<Crumb>, search: Search) -> SearchDialog {
        let (fields, flags) = (<[Slot; 4]>::default(), <[Switch; 4]>::default());
        let (note, bar) = (Slot::default(), Bar::default());
        let words = tr!(
            "Search in {folder}",
            folder = trail.last().map_or("", |c| &c.label),
        );
        let input = |i: usize, label, initial: &str, hint| {
            let field = field(kit, label, initial, &fields[i]).placeholder(hint);
            labelled(kit, label, field).flex_1().min_w_0()
        };
        let name = input(
            0,
            tr!("Name"),
            &search.name,
            tr!("Any of these words, or *.txt"),
        );
        let inside = tr!("In text files up to 20 MB");
        let inside = input(1, tr!("Text in the file"), &search.text, inside);
        let size = input(2, tr!("Size"), &search.size, tr!(">10 MB, or 1 MB..5 MB"));
        let date = tr!("7d for a week, or >2026-11-01");
        let date = input(3, tr!("Modified"), &search.modified, date);
        let switches = FLAGS.iter().zip(&flags).map(|(&(label, flag), switch)| {
            let label = translated(label);
            div()
                .flex_row()
                .items_center()
                .gap(8.)
                .child(text(label).access_hidden().whitespace_nowrap())
                .child(switch.el(kit, label, "", Message::Flip(flag)))
        });
        let row = || div().flex_row().flex_shrink_0().gap(12.);
        let form = div()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex_col()
            .gap(10.)
            .px(22.)
            .pt(18.)
            .child(title(&words))
            .child(row().child(name).child(inside))
            .child(row().child(size).child(date))
            .child(row().justify_between().flex_wrap().children(switches));
        let content = div().flex_col().child(form).child(
            // It may need two lines.
            text("").slot(&note).flex_shrink_0().px(22.).py(10.),
        );
        let node = dialog::open(ui, kit, &words, (632., None), content, &bar);
        ui.focus(at(&fields[0]));
        let mut dialog = SearchDialog {
            kit: kit.clone(),
            node,
            trail,
            search,
            fields,
            flags,
            note,
            bar,
            waits: None,
        };
        dialog.show(ui, None);
        dialog
    }

    /// Reads the fields and shows whether they can be searched for. `trouble` is
    /// why the host cannot.
    pub fn show(&mut self, ui: &mut Ui, trouble: Option<&str>) {
        // What the host was asked for is not what stands here any more.
        self.waits = None;
        let [name, inside, size, modified] = &self.fields;
        self.search.name = typed(ui, name);
        self.search.text = typed(ui, inside);
        self.search.size = typed(ui, size);
        self.search.modified = typed(ui, modified);
        for ((_, flag), switch) in FLAGS.iter().zip(&self.flags) {
            // The search keeps the opposite of this one.
            let on = *self.search.flag(*flag) != (*flag == Flag::Below);
            switch.show(ui, &self.kit, on);
        }
        let empty = self.search.is_empty();
        let words = trouble
            .or(empty.then(|| translated(EMPTY)))
            .unwrap_or_default();
        let colors = &self.kit.colors;
        let color = match trouble {
            Some(_) => colors.danger,
            None => colors.muted,
        };
        ui.set_text(at(&self.note), words);
        ui.set_text_color(at(&self.note), color);
        self.bar.show(
            ui,
            &self.kit,
            tr!("Search", context = "button"),
            !empty,
            "",
            false,
        );
    }

    pub fn flip(&mut self, ui: &mut Ui, flag: Flag) {
        let on = self.search.flag(flag);
        *on = !*on;
        self.show(ui, None);
    }

    /// Has the host search, or says that there is nothing to search for.
    pub fn begin(&mut self, ui: &mut Ui, ticket: u32) -> Option<Work> {
        if self.search.is_empty() {
            self.show(ui, Some(EMPTY));
            return None;
        }
        self.waits = Some(ticket);
        Some(Work::Search {
            ticket,
            search: self.search.clone(),
        })
    }
}

impl Search {
    fn flag(&mut self, flag: Flag) -> &mut bool {
        match flag {
            Flag::Below => &mut self.here,
            Flag::Case => &mut self.case,
            Flag::Regex => &mut self.regex,
            Flag::Hidden => &mut self.hidden,
        }
    }
}
