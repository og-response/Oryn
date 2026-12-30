//! A search in a folder and in all below it, whose results come into a tab.

use organza::Ui;

use super::Window;
use super::pane::Pane;
use crate::folder::{Crumb, Open, Place, Travel};
use crate::results::{Results, State};
use crate::search::{Hit, Search, Searched};

impl Window {
    /// The ticket of the search that goes on. There is one at a time, and it ends
    /// when its tab closes.
    pub fn searching(&self) -> Option<u32> {
        let mut tabs = self.panes().flat_map(|pane| &pane.tabs);
        tabs.find_map(|tab| {
            let results = tab.open.results.as_ref()?;
            results.is_searching().then_some(results.ticket)
        })
    }

    /// Shows a search that has begun: in a tab of its own, or in place of the
    /// results in front.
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
        if !self.pane.open().is_results() {
            self.pane.add_tab(ui);
        }
        let results = Results::new(ticket, search);
        *self.pane.open_mut() = Open::searched(trail, results, now);
        self.show_tab(ui);
    }

    /// Goes to a folder in a tab of its own next to the results in front, and
    /// selects the file `picks` in it. The tab says why if the folder is gone.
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

    /// Brings what a search has found since the last time. It does nothing when
    /// the search was stopped or its tab is closed.
    pub fn hits(&mut self, ui: &mut Ui, ticket: u32, hits: Vec<Hit>) {
        // What the user did so far is meant for the files on the screen.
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

    /// Says that a search has ended on its own, or without `how` that it broke.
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
                results.state = state;
            }
            pane.show_state(ui);
        }
        self.show_status(ui);
        // The button that was pressed is gone.
        if ui.focused().is_none() && ui.overlays().is_empty() {
            self.pane.files.focus(ui);
        }
    }
}

/// The tab of the pane where the search with this ticket goes on.
fn searching_tab(pane: &Pane, ticket: u32) -> Option<usize> {
    let results = |i: &usize| pane.tabs[*i].open.results.as_ref();
    let mut tabs = 0..pane.tabs.len();
    tabs.find(|i| results(i).is_some_and(|r| r.is_searching() && r.ticket == ticket))
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;
    use crate::work::Selected;
    use crate::{FileView, View};

    /// Nothing asks for it so far, as results are not listed again.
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
