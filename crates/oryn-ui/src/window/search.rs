use organza::Ui;

use super::Window;
use super::pane::Pane;
use crate::folder::{Crumb, Open, Place, Tab, Travel};
use crate::message::Message;
use crate::results::{FoundHit, LookAgain, Results, State};
use crate::saved::{KnownSearch, SavedSearch};
use crate::search::{Hit, Search, Searched};
use crate::work::Went;

impl Window {
    pub fn searching(&self) -> Option<u32> {
        let mut tabs = self.panes().flat_map(|pane| &pane.tabs);
        tabs.find_map(|tab| {
            let results = tab.open.results.as_ref()?;
            results.is_searching().then_some(results.ticket)
        })
    }

    pub(super) fn list_all(&mut self) {
        let open = self.pane.open();
        if !self.can(&Message::ListAll) {
            return;
        }
        let known = KnownSearch {
            saved: SavedSearch {
                name: String::new(),
                search: Search::all_in(open.path().clone(), self.pane.view.hidden),
            },
            trail: open.trail.clone(),
        };
        self.run_known(known, None);
    }

    pub(super) fn show_results(
        &mut self,
        ui: &mut Ui,
        ticket: u32,
        trail: Vec<Crumb>,
        search: Search,
        now: i64,
    ) {
        for tab in self.panes_mut().flat_map(|pane| &mut pane.tabs) {
            tab.open.results.iter_mut().for_each(Results::stop);
        }
        if let Some(other) = self.other.as_mut().filter(|other| other.shown) {
            other.show_state(ui);
        }
        let results = Results::new(ticket, search);
        *self.pane.open_mut() = Open::searched(trail, results, now);
        self.show_tab(ui);
    }

    pub(super) fn make_room(&mut self, ui: &mut Ui, index: Option<usize>) {
        if let Some(index) = index {
            self.pane.insert_tab(ui, index, Tab::default());
        } else if !self.pane.open().is_results() {
            self.pane.add_tab(ui);
        }
    }

    pub(super) fn open_beside_results(
        &mut self,
        ui: &mut Ui,
        folder: Place,
        picks: Option<String>,
    ) {
        self.pane.add_tab(ui);
        self.ask_for(folder, Travel::To);
        self.pane.tab_mut().picks = picks;
        self.show_tab(ui);
    }

    pub fn hits(&mut self, ui: &mut Ui, ticket: u32, hits: Vec<Hit>) {
        self.hear(ui);
        if let Some(index) = searching_tab(&self.pane, ticket) {
            let quick = self.quick_entry();
            let moves = self.pane.add_hits(ui, index, hits);
            if let Some(moves) = moves.filter(|_| index == self.pane.current) {
                let entries = &self.pane.open().entries;
                self.preview
                    .carry(ui, |entry| moves.to_same(entry, entries));
                self.quick_moved(quick, &moves);
                self.show_selection(ui);
            }
        } else if let Some(other) = &mut self.other
            && let Some(index) = searching_tab(other, ticket)
        {
            other.add_hits(ui, index, hits);
        }
    }

    pub fn next_look(&mut self) -> Option<LookAgain> {
        let mut tabs = self.panes_mut().flat_map(|pane| &mut pane.tabs);
        tabs.find_map(|tab| tab.open.results.as_mut()?.next_look())
    }

    pub fn looked_again(&mut self, ui: &mut Ui, ticket: u32, found: Vec<FoundHit>) {
        self.hear(ui);
        if let Some(index) = tab_of(&self.pane, ticket) {
            let moves = (self.pane).change_results(ui, index, |open| open.looked(found));
            if let Some(moves) = moves.filter(|_| index == self.pane.current) {
                let entries = &self.pane.open().entries;
                self.preview
                    .carry(ui, |entry| moves.to_same(entry, entries));
                self.show_selection(ui);
                self.renew_tags_panel(ui);
                self.quick_again(ui);
            }
        } else if let Some(other) = &mut self.other
            && let Some(index) = tab_of(other, ticket)
        {
            other.change_results(ui, index, |open| open.looked(found));
        }
    }

    pub(super) fn follow(&mut self, went: &[Went]) {
        self.shelf.follow(went);
        self.views.follow(went);
        for tab in self.panes_mut().flat_map(|pane| &mut pane.tabs) {
            if let Some(results) = &mut tab.open.results {
                results.follow(went);
            }
        }
    }

    pub fn searched(&mut self, ui: &mut Ui, ticket: u32, how: Option<Searched>) {
        self.hear(ui);
        self.end_search(ui, ticket, how.map_or(State::Failed, State::Done));
    }

    pub(super) fn stop_search(&mut self, ui: &mut Ui) {
        let results = self.pane.open().results.as_ref();
        if let Some(ticket) = results.map(|results| results.ticket) {
            self.end_search(ui, ticket, State::Stopped);
        }
    }

    fn end_search(&mut self, ui: &mut Ui, ticket: u32, state: State) {
        for pane in self.panes_mut() {
            let Some(index) = searching_tab(pane, ticket) else {
                continue;
            };
            if let Some(results) = &mut pane.tabs[index].open.results {
                results.end(state);
            }
            pane.show_state(ui);
        }
        self.show_status(ui);
        if ui.focused().is_none() && ui.overlays().is_empty() {
            self.pane.files.focus(ui);
        }
    }
}

fn searching_tab(pane: &Pane, ticket: u32) -> Option<usize> {
    let results = |index: &usize| pane.tabs[*index].open.results.as_ref();
    tab_of(pane, ticket).filter(|index| results(index).is_some_and(Results::is_searching))
}

fn tab_of(pane: &Pane, ticket: u32) -> Option<usize> {
    let results = |tab: &Tab| (tab.open.results.as_ref()).is_some_and(|r| r.ticket == ticket);
    pane.tabs.iter().position(results)
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;
    use crate::work::Selected;
    use crate::{FileView, View};

    #[test]
    fn new_files_are_not_looked_for_among_results() {
        let text = Box::new(FakeText::default());
        let mut ui = Ui::new(text, size(1200., 800.), 1., div().size_full());
        let mut window = Window::new(&mut ui, Vec::new(), View::default(), FileView::default());
        let results = Results::new(1, Search::default());
        *window.pane.open_mut() = Open::searched(Vec::new(), results, 0);
        let hit = Hit {
            parent: "/home".into(),
            name: "a".into(),
            ..Hit::default()
        };
        window.hits(&mut ui, 1, vec![hit]);
        assert_eq!(window.pane.open().order.len(), 1);
        for folder in ["", "/home"] {
            let mut made = Some(Selected {
                folder: folder.into(),
                names: vec!["a".into()],
            });
            assert!(!window.pane.select_made(&mut ui, &mut made));
            assert!(made.is_some(), "they are for another tab");
        }
    }
}
