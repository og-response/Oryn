//! A pane: its tabs, the files of the tab in front, and how they are shown.

use organza::{Image, Ui};
use organza_files::SortKey;

use super::{has_picture, picture_request, pixels};
use crate::files::{self, Files};
use crate::folder::{Arrival, Folder, Moves, Open, Tab, Travel};
use crate::message::Step;
use crate::pictures::{PictureRequest, PictureTicket, Pictures};
use crate::view::{FileView, ICON, Mode, sort_clicked};

pub(super) struct Pane {
    pub tabs: Vec<Tab>,
    /// The tab in front.
    pub current: usize,
    pub files: Files,
    pub view: FileView,
    /// The pictures of the files in view.
    thumbs: Pictures,
}

/// How a press or a key changes the selection.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Only,
    Toggle,
    /// From the anchor to here, in place of the selection or added to it.
    Range {
        keep: bool,
    },
}

impl Pane {
    pub fn new(files: Files, view: FileView) -> Pane {
        Pane {
            tabs: vec![Tab::default()],
            current: 0,
            files,
            view: FileView {
                icon: view.icon.clamp(ICON.0, ICON.1),
                ..view
            },
            thumbs: Pictures::default(),
        }
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }

    /// The folder in front.
    pub fn open(&self) -> &Open {
        &self.tab().open
    }

    pub fn open_mut(&mut self) -> &mut Open {
        &mut self.tab_mut().open
    }

    /// The tab that waits for the listing with this ticket, and how it gets there.
    pub fn waiting(&self, ticket: u32) -> Option<(usize, Travel)> {
        let mut tabs = self.tabs.iter().enumerate();
        tabs.find_map(|(i, tab)| Some((i, tab.waiting(ticket)?)))
    }

    /// Takes the folder that a tab waited for. See [`Tab::arrive`].
    pub fn arrive(
        &mut self,
        ui: &Ui,
        index: usize,
        folder: Result<Folder, String>,
    ) -> Option<Arrival> {
        let front = index == self.current;
        let tab = &mut self.tabs[index];
        let offset = if front {
            self.files.offset(ui)
        } else {
            tab.open.offset
        };
        let arrival = tab.arrive(folder, self.view.arrangement(), offset)?;
        if !front {
            tab.open.offset = arrival.offset;
        }
        Some(arrival)
    }

    /// Takes what is in the folder of a tab now. See [`Tab::refresh`].
    pub fn refresh(
        &mut self,
        ui: &mut Ui,
        index: usize,
        folder: Result<Folder, String>,
    ) -> Option<Moves> {
        let tab = &mut self.tabs[index];
        let moves = tab.refresh(folder)?;
        if index == self.current {
            let to = |entry| moves.to_same(entry, &tab.open.entries);
            self.thumbs.carry(ui, to);
            self.files.refill(ui, &tab.open);
        }
        Some(moves)
    }

    /// Something changed in the folder at `path`.
    pub fn changed(&mut self, path: &str) {
        for tab in self.tabs.iter_mut().filter(|tab| tab.open.path() == path) {
            tab.went_stale();
        }
    }

    /// Keeps how far the tab in front is scrolled.
    pub fn leave_tab(&mut self, ui: &Ui) {
        self.open_mut().offset = self.files.offset(ui);
    }

    /// Puts a tab without a folder in front, next to the one that was there.
    pub fn add_tab(&mut self, ui: &Ui) {
        self.leave_tab(ui);
        self.current += 1;
        self.tabs.insert(self.current, Tab::default());
    }

    pub fn remove_tab(&mut self, index: usize) {
        self.tabs.remove(index);
        if index < self.current || self.current == self.tabs.len() {
            self.current -= 1;
        }
    }

    /// Shows the folder that came to the front.
    pub fn show_folder(&mut self, ui: &mut Ui, arrival: Arrival) {
        self.files.refill(ui, &self.tabs[self.current].open);
        self.files.scroll_to(ui, arrival.offset);
        self.reveal(ui, arrival.cursor);
        // The pictures of another folder go.
        self.thumbs.clear(ui);
    }

    /// Shows the files in another way.
    pub fn restyle(&mut self, ui: &mut Ui, view: FileView) {
        if view.mode != self.view.mode {
            // The rows of the list have no pictures.
            self.thumbs.clear(ui);
        }
        self.view = view;
        self.files.restyle(ui, &self.view);
        self.reveal(ui, self.single());
    }

    /// Has the pictures made as large as this view and this screen show them.
    pub fn size_pictures(&mut self, ui: &Ui) {
        self.thumbs
            .resize(pixels(ui, files::picture(self.view.icon)));
    }

    /// Sorts by a column, or turns the sort round.
    pub fn sort(&mut self, ui: &mut Ui, key: SortKey) {
        self.view.sort = sort_clicked(self.view.sort, key);
        let open = &mut self.tabs[self.current].open;
        open.arrange(self.view.arrangement());
        self.files.show_titles(ui, &self.view);
        self.files.refill(ui, open);
        self.reveal(ui, self.single());
    }

    /// Shows the files that the system hides, or leaves them out.
    pub fn show_hidden(&mut self, ui: &mut Ui, hidden: bool) {
        self.view.hidden = hidden;
        let seen = self.cursor_in_view(ui);
        let open = &mut self.tabs[self.current].open;
        open.arrange(self.view.arrangement());
        self.files.refill(ui, open);
        if seen.is_some() {
            self.reveal(ui, self.cursor());
        }
    }

    /// Shows the files with `filter` in their names. Returns whether it is another filter.
    pub fn filter(&mut self, ui: &mut Ui, filter: String) -> bool {
        let open = &mut self.tabs[self.current].open;
        let other = open.filter != filter;
        if other {
            open.filter(filter);
            self.files.refill(ui, open);
        }
        other
    }

    pub fn select_all(&mut self) {
        let open = self.open_mut();
        if let Some(&last) = open.order.last() {
            open.selection
                .range(&open.entries, &open.order, last, false);
        }
    }

    /// Changes the selection with the tile at `index`. Returns whether there is one.
    pub fn pick(&mut self, index: usize, pick: Pick) -> bool {
        let open = self.open_mut();
        let Some(&entry) = open.order.get(index) else {
            return false;
        };
        match pick {
            Pick::Only => open.selection.only(&open.entries, entry),
            Pick::Toggle => open.selection.toggle(&open.entries, entry),
            Pick::Range { keep } => {
                let anchor = open
                    .selection
                    .anchor
                    .and_then(|a| open.index_of(a))
                    .unwrap_or(index);
                let range = &open.order[anchor.min(index)..=anchor.max(index)];
                open.selection.range(&open.entries, range, entry, keep);
            }
        }
        true
    }

    /// The tile that a step of the arrow keys leads to.
    pub fn stepped(&self, step: Step) -> Option<usize> {
        self.files.stepped(self.open().start(step), step)
    }

    /// The tile the arrow keys start from.
    pub fn cursor(&self) -> Option<usize> {
        self.open().cursor()
    }

    /// The tile of the selected file, when it is one.
    fn single(&self) -> Option<usize> {
        let open = self.open();
        open.selection.single().and_then(|i| open.index_of(i))
    }

    pub fn cursor_in_view(&self, ui: &Ui) -> Option<usize> {
        self.cursor().filter(|&index| self.files.shows(ui, index))
    }

    pub fn reveal(&mut self, ui: &mut Ui, index: Option<usize>) {
        if let Some(index) = index {
            self.files.reveal(ui, index);
        }
    }

    /// Shows what is selected.
    pub fn mark(&mut self, ui: &mut Ui) {
        self.files.mark(ui, &self.tabs[self.current].open);
    }

    /// The next picture to make for the files in view.
    pub fn next_picture(&mut self, ticket: PictureTicket) -> Option<PictureRequest> {
        let next = self.thumbs.next(ticket)?;
        Some(picture_request(ticket, self.open(), next))
    }

    /// Shows a picture that has come. Returns whether this pane asked for it.
    pub fn pictured(
        &mut self,
        ui: &mut Ui,
        ticket: PictureTicket,
        picture: Option<&Image>,
    ) -> bool {
        let Some(entry) = self.thumbs.arrived(ui, ticket, picture) else {
            return false;
        };
        self.files
            .show_picture(ui, self.open(), entry, &self.thumbs);
        true
    }

    /// Brings the files on the screen up to date, in every frame.
    pub fn settle(&mut self, ui: &mut Ui) {
        let open = &self.tabs[self.current].open;
        if self.files.settle(ui, open, &self.view, &self.thumbs) && self.view.mode == Mode::Grid {
            let near = self.files.near(open).iter().copied();
            self.thumbs.want(ui, near.filter(|&i| has_picture(open, i)));
        }
    }
}
