use organza::{NodeId, Point, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, title, typed};
use crate::folder::Crumb;
use crate::kit::{Kit, at};
use crate::search::Search;
use crate::work::Work;

const SEARCH: &str = "search:";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedSearch {
    pub name: String,
    pub search: Search,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownSearch {
    pub saved: SavedSearch,
    pub trail: Vec<Crumb>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SavedAct {
    Run(String),
    Menu { name: String, at: Point },
    Save,
    Edit(String),
    Rename(String),
    Remove(String),
}

pub(crate) fn search_path(name: &str) -> String {
    format!("{SEARCH}{name}")
}

pub(crate) enum Naming {
    New { from: Option<Vec<Crumb>> },
    Again { before: String },
}

pub(crate) struct SaveDialog {
    kit: Kit,
    pub node: NodeId,
    pub naming: Naming,
    pub search: Search,
    pub waits: bool,
    name: Slot,
    note: Slot,
    bar: Bar,
}

impl SaveDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, search: Search, naming: Naming) -> SaveDialog {
        let (name, note, bar) = (Slot::default(), Slot::default(), Bar::default());
        let (words, start) = match &naming {
            Naming::New { .. } => (tr!("Save the search"), search.words()),
            Naming::Again { before } => (tr!("Rename the search"), before.clone()),
        };
        let content = div()
            .flex_col()
            .gap(12.)
            .px(22.)
            .pt(20.)
            .pb(14.)
            .child(title(words))
            .child(field(kit, tr!("Name"), &start, &name))
            .child(text("").slot(&note));
        let node = dialog::open(ui, kit, words, (440., None), content, &bar);
        ui.focus(at(&name));
        ui.set_input_selection(at(&name), 0..start.len());
        let mut dialog = SaveDialog {
            kit: kit.clone(),
            node,
            naming,
            search,
            waits: false,
            name,
            note,
            bar,
        };
        dialog.show(ui, None);
        dialog
    }

    pub fn show(&mut self, ui: &mut Ui, trouble: Option<&str>) {
        self.waits = false;
        let (go, hint) = match &self.naming {
            Naming::New { .. } => (
                tr!("Save"),
                tr!("It stands in the sidebar and searches again with one press."),
            ),
            Naming::Again { .. } => (tr!("Rename"), ""),
        };
        let colors = &self.kit.colors;
        let color = match trouble {
            Some(_) => colors.danger,
            None => colors.muted,
        };
        ui.set_text(at(&self.note), trouble.unwrap_or(hint));
        ui.set_text_color(at(&self.note), color);
        let named = !self.typed(ui).is_empty();
        self.bar.show(ui, &self.kit, go, named, "", false);
    }

    pub fn typed(&self, ui: &Ui) -> String {
        typed(ui, &self.name).trim().into()
    }

    pub fn work(&mut self, ui: &Ui) -> Result<Option<Work>, ()> {
        let name = self.typed(ui);
        if self.waits || name.is_empty() {
            return Err(());
        }
        let before = match &self.naming {
            Naming::New { .. } => None,
            Naming::Again { before } if *before == name => return Ok(None),
            Naming::Again { before } => Some(before.clone()),
        };
        self.waits = true;
        let search = self.search.clone();
        let search = SavedSearch { name, search };
        Ok(Some(Work::PutSearch { before, search }))
    }
}
