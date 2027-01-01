use organza::Ui;
use oryn_words::tr;

use super::Window;
use super::closed::Run;
use super::menu::Takes;
use crate::dialog::Dialog;
use crate::menus;
use crate::saved::{KnownSearch, Naming, SaveDialog, SavedAct, SavedSearch, search_path};
use crate::search::{Search, SearchDialog};
use crate::work::Work;

impl Window {
    pub fn set_searches(&mut self, ui: &mut Ui, searches: Vec<KnownSearch>, trouble: Option<&str>) {
        self.hear(ui);
        self.searches = searches;
        self.mark_place(ui);
        match (&mut self.jobs.dialog, trouble) {
            (Some(Dialog::Save(dialog)), Some(why)) if dialog.waits => dialog.show(ui, Some(why)),
            (Some(Dialog::Save(dialog)), None) if dialog.waits => {
                let name = dialog.typed(ui);
                let runs = matches!(dialog.naming, Naming::New { from: Some(_) });
                self.close_dialog(ui);
                match runs {
                    true => self.run_search(&name),
                    false => self.say(ui, tr!("Saved the search “{name}”", name = name)),
                }
                self.ask_next(ui);
            }
            (Some(Dialog::Search(dialog)), Some(why)) if dialog.saves => {
                dialog.show(ui, Some(why));
            }
            (Some(Dialog::Search(dialog)), None) if dialog.saves => {
                let name = dialog.edits.take().unwrap_or_default();
                self.close_dialog(ui);
                self.say(ui, tr!("Saved the search “{name}”", name = name));
                self.ask_next(ui);
            }
            (_, Some(why)) => self.say(ui, why),
            (_, None) => {}
        }
    }

    pub(super) fn mark_place(&self, ui: &mut Ui) {
        let open = self.pane.open();
        let results = open.results.as_ref();
        let saved = results.and_then(|results| {
            let mut known = self.searches.iter();
            known.find(|known| known.saved.search == results.search)
        });
        let saved = saved.map(|known| search_path(&known.saved.name).into());
        let path = saved.as_ref().unwrap_or(open.path());
        self.parts.sidebar.mark(ui, path);
    }

    fn known(&self, name: &str) -> Option<&KnownSearch> {
        self.searches.iter().find(|known| known.saved.name == name)
    }

    pub(super) fn act_on_saved(&mut self, ui: &mut Ui, act: SavedAct) {
        match act {
            SavedAct::Run(name) => self.run_search(&name),
            SavedAct::Menu { name, at } => {
                let menu = menus::saved_search(&self.parts.kit, &name);
                self.open_menu(ui, at, menu, Takes::Own);
            }
            SavedAct::Save => self.save_search(ui),
            SavedAct::Edit(name) => self.edit_search(ui, &name),
            SavedAct::Rename(name) => {
                let Some(search) = self.known(&name).map(|known| known.saved.search.clone()) else {
                    return;
                };
                let naming = Naming::Again { before: name };
                self.name_search(ui, search, naming);
            }
            SavedAct::Remove(name) => self.jobs.ask(Work::DropSearch(name)),
        }
    }

    fn run_search(&mut self, name: &str) {
        if let Some(known) = self.known(name).cloned() {
            self.run_known(known, None);
        }
    }

    pub(super) fn known_search_begins(
        &mut self,
        ui: &mut Ui,
        ticket: u32,
        begins: Result<i64, String>,
    ) {
        let runs = &mut self.jobs.runs;
        let Some(place) = runs.iter().position(|run| run.ticket == ticket) else {
            return;
        };
        let Run { known, index, .. } = runs.remove(place);
        match begins {
            Ok(now) => {
                self.make_room(ui, index);
                self.show_results(ui, ticket, known.trail, known.saved.search, now);
            }
            Err(why) => self.say(ui, why),
        }
    }

    fn edit_search(&mut self, ui: &mut Ui, name: &str) {
        let Some(KnownSearch { saved, trail }) = self.known(name).cloned() else {
            return;
        };
        self.close_path(ui);
        let kit = &self.parts.kit;
        let dialog = SearchDialog::open(ui, kit, trail, saved.search, Some(saved.name));
        self.jobs.dialog = Some(Dialog::Search(dialog));
    }

    fn save_search(&mut self, ui: &mut Ui) {
        if let Some(Dialog::Search(dialog)) = &mut self.jobs.dialog {
            if !dialog.is_ready(ui) {
                return;
            }
            let search = dialog.search.clone();
            if let Some(name) = dialog.edits.clone() {
                dialog.saves = true;
                self.jobs.ask(Work::PutSearch {
                    before: Some(name.clone()),
                    search: SavedSearch { name, search },
                });
                return;
            }
            let from = Some(std::mem::take(&mut dialog.trail));
            self.close_dialog(ui);
            return self.name_search(ui, search, Naming::New { from });
        }
        if let Some(results) = &self.pane.open().results {
            let search = results.search.clone();
            self.name_search(ui, search, Naming::New { from: None });
        }
    }

    fn name_search(&mut self, ui: &mut Ui, search: Search, naming: Naming) {
        self.close_path(ui);
        let dialog = SaveDialog::open(ui, &self.parts.kit, search, naming);
        self.jobs.dialog = Some(Dialog::Save(dialog));
    }

    pub(super) fn search_not_named(&mut self, ui: &mut Ui, dialog: SaveDialog) {
        if let Naming::New { from: Some(trail) } = dialog.naming {
            let kit = &self.parts.kit;
            let dialog = SearchDialog::open(ui, kit, trail, dialog.search, None);
            self.jobs.dialog = Some(Dialog::Search(dialog));
        }
    }
}
