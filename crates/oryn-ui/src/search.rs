use std::path::Path;

use organza::{NodeId, Slot, Ui, div, text};
use oryn_words::{later, tr, translated};

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::folder::Crumb;
use crate::kit::{Kit, Switch, at};
use crate::message::Message;
use crate::saved::SavedAct;
use crate::work::Work;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub folder: String,
    pub name: String,
    pub text: String,
    pub size: String,
    pub modified: String,
    pub case: bool,
    pub regex: bool,
    pub hidden: bool,
    pub here: bool,
    pub all: bool,
}

impl Search {
    fn is_empty(&self) -> bool {
        let given = [&self.name, &self.size, &self.modified];
        self.text.is_empty() && given.iter().all(|text| text.trim().is_empty())
    }

    pub fn all_in(folder: String, hidden: bool) -> Search {
        Search {
            folder,
            hidden,
            all: true,
            ..Search::default()
        }
    }

    pub(crate) fn label(&self) -> String {
        if self.all {
            let name = Path::new(&self.folder).file_name();
            let name = name.map_or(self.folder.as_str().into(), |name| name.to_string_lossy());
            return tr!("All files in {folder}", folder = name);
        }
        tr!("Search: {words}", words = self.words())
    }

    pub(crate) fn words(&self) -> String {
        let given = [&self.name, &self.text, &self.size, &self.modified].into_iter();
        let given: Vec<&str> = given
            .map(|text| text.trim())
            .filter(|t| !t.is_empty())
            .collect();
        given.join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    pub parent: String,
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub hidden: bool,
    pub size: u64,
    pub modified: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    pub more: bool,
    pub unread: usize,
    pub gone: bool,
}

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
    pub trail: Vec<Crumb>,
    pub search: Search,
    pub edits: Option<String>,
    pub saves: bool,
    fields: [Slot; 4],
    flags: [Switch; 4],
    note: Slot,
    bar: Bar,
    pub waits: Option<u32>,
}

impl SearchDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        trail: Vec<Crumb>,
        search: Search,
        edits: Option<String>,
    ) -> SearchDialog {
        let (fields, flags) = (<[Slot; 4]>::default(), <[Switch; 4]>::default());
        let (note, bar) = (
            Slot::default(),
            Bar::with(
                match edits {
                    Some(_) => tr!("Save"),
                    None => tr!("Save…"),
                },
                Message::Saved(SavedAct::Save),
            ),
        );
        let folder = trail.last().map_or("", |c| &c.label);
        let words = match &edits {
            Some(name) => tr!("“{name}” in {folder}", name = name, folder = folder),
            None => tr!("Search in {folder}", folder = folder),
        };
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
        let content = div()
            .flex_col()
            .child(form)
            .child(text("").slot(&note).flex_shrink_0().px(22.).py(10.));
        let node = dialog::open(ui, kit, &words, (632., None), content, &bar);
        ui.focus(at(&fields[0]));
        let mut dialog = SearchDialog {
            kit: kit.clone(),
            node,
            trail,
            search,
            edits,
            saves: false,
            fields,
            flags,
            note,
            bar,
            waits: None,
        };
        dialog.show(ui, None);
        dialog
    }

    pub fn show(&mut self, ui: &mut Ui, trouble: Option<&str>) {
        self.waits = None;
        self.saves = false;
        let [name, inside, size, modified] = &self.fields;
        self.search.name = typed(ui, name);
        self.search.text = typed(ui, inside);
        self.search.size = typed(ui, size);
        self.search.modified = typed(ui, modified);
        for ((_, flag), switch) in FLAGS.iter().zip(&self.flags) {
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

    pub fn is_ready(&mut self, ui: &mut Ui) -> bool {
        let ready = !self.search.is_empty();
        if !ready {
            self.show(ui, Some(translated(EMPTY)));
        }
        ready
    }

    pub fn begin(&mut self, ui: &mut Ui, ticket: u32) -> Option<Work> {
        if !self.is_ready(ui) {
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
