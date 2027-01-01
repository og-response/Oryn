//! A pane: its tabs, the files of the tab in front, and how they are shown.

use std::path::PathBuf;
use std::time::Instant;

use organza::{Image, Ui};
use organza_files::SortKey;

use super::closed::ClosedTabs;
use super::columns::Columns;
use super::{has_picture, picture_request, pixels};
use crate::details;
use crate::files::{Files, Stand};
use crate::folder::{Arrival, Folder, Moves, Open, Place, Tab, Travel};
use crate::folder_views::{FolderViews, Look};
use crate::group::{Group, Groups};
use crate::location::{Location, NOWHERE};
use crate::measures::Fact;
use crate::message::Step;
use crate::pictures::{PictureRequest, PictureTicket, Pictures};
use crate::search::Hit;
use crate::tags::Tags;
use crate::tiles;
use crate::utility::JobRequest;
use crate::view::{FileView, FoldersFirst, ICON, Mode, sort_clicked};
use crate::work::Selected;

pub(super) struct Pane {
    pub tabs: Vec<Tab>,
    /// The tab in front.
    pub current: usize,
    pub closed: ClosedTabs,
    pub files: Files,
    pub view: FileView,
    common: FileView,
    views: FolderViews,
    /// Whether it is on the screen. While it is not, the tab in front keeps
    /// how far it is scrolled, as the tabs behind do.
    pub shown: bool,
    pub columns: Columns,
    /// The pictures of the files in view.
    thumbs: Pictures,
}

/// How a press or a key changes the selection.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Go,
    Only,
    Toggle,
    /// From the anchor to here, in place of the selection or added to it.
    Range {
        keep: bool,
    },
}

impl Pane {
    /// A pane that is not on the screen yet.
    pub fn new(files: Files, view: FileView, views: FolderViews) -> Pane {
        let view = FileView {
            icon: view.icon.clamp(ICON.0, ICON.1),
            ..view
        };
        Pane {
            tabs: vec![Tab::default()],
            current: 0,
            closed: ClosedTabs::default(),
            files,
            view,
            common: view,
            views,
            shown: false,
            columns: Columns::default(),
            thumbs: Pictures::default(),
        }
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }

    pub fn share_views(&mut self, views: FolderViews) {
        self.views = views;
    }

    pub fn common_view(&self) -> FileView {
        self.common
    }

    fn view_at(&self, path: &Location) -> FileView {
        let own = self.views.of(path).filter(|_| !path.is_nowhere());
        own.map_or(self.common, |look| {
            let view = look.on(self.common);
            FileView {
                icon: view.icon.clamp(ICON.0, ICON.1),
                ..view
            }
        })
    }

    pub fn has_own_view(&self) -> bool {
        self.views.of(self.open().path()).is_some()
    }

    fn keep_view(&mut self) {
        let path = self.tabs[self.current].open.path();
        let look = match self.views.of(path) {
            Some(_) => {
                self.views.set(path, Look::of(&self.view));
                Look::of(&self.common)
            }
            None => Look::of(&self.view),
        };
        self.common = look.on(self.view);
    }

    pub fn own_view(&mut self, ui: &mut Ui, own: bool) {
        let path = self.tabs[self.current].open.path();
        if own {
            self.views.set(path, Look::of(&self.view));
            return;
        }
        self.views.forget(path);
        self.take_view(ui);
        let arrangement = self.view.arrangement();
        let open = &mut self.tabs[self.current].open;
        if open.arrange(arrangement) {
            self.files.tiles.refill(ui, open);
        }
        self.reveal(ui, self.single());
    }

    fn take_view(&mut self, ui: &mut Ui) {
        let view = self.view_at(self.open().path());
        if view != self.view {
            self.view = view;
            self.files.restyle(ui, &self.view);
            self.restyle_columns(ui);
            self.size_pictures(ui);
            self.thumbs.clear(ui);
        }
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
        ui: &mut Ui,
        index: usize,
        folder: Result<Folder, String>,
    ) -> Option<Arrival> {
        let picks = self.tabs[index].picks.as_deref();
        if !self.view.hidden
            && let (Some(name), Ok(folder)) = (picks, &folder)
            && let Some(entry) = folder.entries.position(name)
            && folder.entries.get(entry).hidden
        {
            // The user asked for a file that would be out of sight.
            self.show_hidden(ui, true);
        }
        let in_view = self.shown && index == self.current;
        let path = folder.as_ref().ok().and_then(|folder| folder.trail.last());
        let view = self.view_at(path.map_or(&NOWHERE, |crumb| &crumb.path));
        let tab = &mut self.tabs[index];
        let offset = if in_view {
            self.files.tiles.offset(ui)
        } else {
            tab.open.offset
        };
        let mut arrival = tab.arrive(folder, view.arrangement(), offset)?;
        let left = arrival.left.take();
        if in_view {
            self.columns.leave(left);
        } else {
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
            self.columns.picture().carry(ui, to);
            self.columns.tell_again();
            self.files.tiles.refill(ui, &tab.open);
        }
        Some(moves)
    }

    /// Takes more results of the search in a tab. What the user looks at stays
    /// where it is on the screen: the file with the cursor if it is in view, or
    /// else the first one, unless the files are not scrolled at all.
    pub fn add_hits(&mut self, ui: &mut Ui, index: usize, hits: Vec<Hit>) -> Option<Moves> {
        self.change_results(ui, index, |open| open.add(hits))
    }

    pub fn change_results(
        &mut self,
        ui: &mut Ui,
        index: usize,
        change: impl FnOnce(&mut Open) -> Option<Moves>,
    ) -> Option<Moves> {
        let front = index == self.current;
        let first = || {
            let scrolled = self.shown && self.files.tiles.offset(ui) > 0.;
            self.files
                .tiles
                .near(self.open())
                .first()
                .filter(|_| scrolled)
        };
        let held = self.cursor_in_view(ui).filter(|_| front).map(|cursor| {
            let depth = self.files.tiles.depth(ui, cursor);
            (self.open().order[cursor], depth)
        });
        let held = held.or_else(|| {
            let &entry = first().filter(|_| front)?;
            let index = self.open().index_of(entry)?;
            Some((entry, self.files.tiles.depth(ui, index)))
        });
        let tab = &mut self.tabs[index];
        let moves = change(&mut tab.open)?;
        tab.open.grew |= !front || !self.shown;
        if front {
            let to = |entry| moves.to_same(entry, &tab.open.entries);
            self.thumbs.carry(ui, to);
            self.files.tiles.refill(ui, &tab.open);
            let held = held.and_then(|(entry, depth)| Some((moves.to(entry)?, depth)));
            if let Some((entry, depth)) = held
                && let Some(index) = tab.open.index_of(entry)
            {
                self.files.tiles.sink(ui, index, depth);
            }
        }
        Some(moves)
    }

    /// Shows how far the search in front has come, where it has no results.
    pub fn show_state(&mut self, ui: &mut Ui) {
        self.files.tiles.refill(ui, &self.tabs[self.current].open);
    }

    pub fn renew_sizes(&mut self, ui: &mut Ui, ended: bool) {
        let seen = self.cursor_in_view(ui).is_some();
        let open = &mut self.tabs[self.current].open;
        let moves = ended && self.view.sort.key == SortKey::Size;
        if moves {
            open.arrange_again();
        }
        self.files.tiles.renew(open.order.len());
        if moves && seen {
            self.reveal(ui, self.cursor());
        }
    }

    /// Something changed in the folder at `path`.
    pub fn changed(&mut self, path: &str) {
        let path = path.into();
        for tab in self.tabs.iter_mut().filter(|tab| tab.open.is_of(&path)) {
            tab.went_stale();
        }
        self.columns.changed(&path);
    }

    /// Other files may have the tags whose files are listed.
    pub fn tags_changed(&mut self) {
        for tab in self.tabs.iter_mut().filter(|tab| !tab.open.is_folder()) {
            tab.went_stale();
        }
    }

    pub fn tag_renamed(&mut self, from: &str, to: &str) {
        for tab in &mut self.tabs {
            tab.tag_renamed(from, to);
        }
        self.closed.tag_renamed(from, to);
    }

    /// Keeps how far the tab in front is scrolled.
    pub fn leave_tab(&mut self, ui: &Ui) {
        if self.shown {
            self.open_mut().offset = self.files.tiles.offset(ui);
        }
    }

    /// How the tab in front was left, with its files as this pane shows them.
    pub fn come_back(&mut self) -> Arrival {
        let arrangement = self.view_at(self.open().path()).arrangement();
        let open = self.open_mut();
        open.arrange(arrangement);
        // Results that came meanwhile have moved it.
        let grew = std::mem::take(&mut open.grew);
        Arrival {
            offset: open.offset,
            cursor: open.cursor().filter(|_| grew),
            left: None,
        }
    }

    /// Puts the pane where it goes in the window, or takes it off the screen.
    pub fn stand(&mut self, ui: &mut Ui, stand: Stand) {
        let shown = stand != Stand::Hidden;
        if !shown {
            self.leave_tab(ui);
            self.thumbs.clear(ui);
            self.columns.clear(ui);
        }
        self.shown = shown;
        self.files.stand(ui, stand);
        self.name(ui);
        self.mark(ui);
    }

    /// Puts a tab without a folder in front, next to the one that was there.
    pub fn add_tab(&mut self, ui: &Ui) {
        self.leave_tab(ui);
        self.current = (self.current + 1).max(self.pinned());
        self.tabs.insert(self.current, Tab::default());
    }

    pub fn remove_tab(&mut self, index: usize) {
        let tab = self.tabs.remove(index);
        self.closed.keep(index, tab);
        if index < self.current || self.current == self.tabs.len() {
            self.current -= 1;
        }
    }

    /// Shows the folder that came to the front.
    pub fn show_folder(&mut self, ui: &mut Ui, arrival: Arrival) {
        self.take_view(ui);
        let (places, far) = (!self.open().is_folder(), self.open().is_far());
        self.files.show_places(ui, &self.view, places, far);
        self.files.show_groups(ui, &self.view, self.open().groups);
        self.files.tiles.refill(ui, &self.tabs[self.current].open);
        self.name(ui);
        self.files.tiles.scroll_to(ui, arrival.offset);
        self.reveal(ui, arrival.cursor);
        // The pictures of another folder go.
        self.thumbs.clear(ui);
        self.columns.picture().clear(ui);
        self.columns.tell_again();
    }

    /// Shows the files in another way.
    pub fn restyle(&mut self, ui: &mut Ui, view: FileView) {
        if view.mode != self.view.mode {
            // The rows of the list have no pictures.
            self.thumbs.clear(ui);
        }
        self.view = view;
        self.keep_view();
        self.files.restyle(ui, &self.view);
        self.restyle_columns(ui);
        self.columns.tell_again();
        self.name(ui);
        self.reveal(ui, self.single());
    }

    /// Has the pictures made as large as this view and this screen show them.
    pub fn size_pictures(&mut self, ui: &Ui) {
        self.thumbs
            .resize(pixels(ui, tiles::picture(self.view.icon)));
        self.columns.picture().resize(pixels(ui, details::PICTURE));
    }

    /// Sorts by a column, or turns the sort round.
    pub fn sort(&mut self, ui: &mut Ui, key: SortKey) {
        self.view.sort = sort_clicked(self.view.sort, key);
        self.keep_view();
        let open = &mut self.tabs[self.current].open;
        open.arrange(self.view.arrangement());
        self.files.show_titles(ui, &self.view);
        self.files.tiles.refill(ui, open);
        self.reveal(ui, self.single());
    }

    pub fn put_folders(&mut self, ui: &mut Ui, folders: FoldersFirst) {
        if self.view.folders == folders {
            return;
        }
        self.view.folders = folders;
        self.keep_view();
        let open = &mut self.tabs[self.current].open;
        if open.arrange(self.view.arrangement()) {
            self.files.tiles.refill(ui, open);
            self.reveal(ui, self.single());
        }
    }

    /// Shows the files that the system hides, or leaves them out.
    pub fn show_hidden(&mut self, ui: &mut Ui, hidden: bool) {
        self.view.hidden = hidden;
        self.keep_view();
        let seen = self.cursor_in_view(ui);
        let open = &mut self.tabs[self.current].open;
        open.arrange(self.view.arrangement());
        self.files.tiles.refill(ui, open);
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
            self.files.tiles.refill(ui, open);
        }
        other
    }

    pub fn show_groups(&mut self, ui: &mut Ui, shown: bool) {
        self.view.groups = shown;
        self.keep_view();
        if !shown {
            for (index, tab) in self.tabs.iter_mut().enumerate() {
                if tab.open.leave_only(Groups::default()) && index == self.current {
                    self.files.tiles.refill(ui, &tab.open);
                }
            }
        }
        self.files
            .show_groups(ui, &self.view, self.tabs[self.current].open.groups);
    }

    pub fn turn_fact(&mut self, ui: &mut Ui, fact: Fact) {
        self.view.facts = self.view.facts.turned(fact);
        self.keep_view();
        self.files.fit_facts(ui, &self.view);
    }

    pub fn begin_measures(&mut self, ticket: &mut u32) -> Option<JobRequest> {
        let open = &mut self.tabs[self.current].open;
        if open.archive.is_some() {
            return None;
        }
        let (wanted, near) = (self.files.tiles.facts(), self.files.tiles.near(open));
        let due = open.measures.due(wanted, near, &open.entries);
        let path = |&entry: &u32| open.place_of(entry).location().local();
        let paths: Vec<PathBuf> = due.iter().map(path).collect::<Option<_>>()?;
        (!due.is_empty()).then(|| open.measures.begin(ticket, due, paths))
    }

    pub fn turn_group(&mut self, ui: &mut Ui, group: Group) {
        let open = &mut self.tabs[self.current].open;
        open.leave_only(open.groups.turned(group));
        self.files.tiles.refill(ui, open);
        self.files.tiles.scroll_to(ui, 0.);
        self.files.show_groups(ui, &self.view, open.groups);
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
            Pick::Go => open.selection.go(entry),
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

    pub fn mark_at(&mut self, index: usize) {
        let open = self.open_mut();
        open.selection.mark(&open.entries, open.order[index]);
        if let Some(&next) = open.order.get(index + 1) {
            open.selection.go(next);
        }
    }

    /// The tile that a step of the arrow keys leads to.
    pub fn stepped(&self, step: Step) -> Option<usize> {
        self.files.tiles.stepped(self.open().start(step), step)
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
        self.cursor()
            .filter(|&index| self.shown && self.files.tiles.shows(ui, index))
    }

    pub fn reveal(&mut self, ui: &mut Ui, index: Option<usize>) {
        if let Some(index) = index.filter(|_| self.shown) {
            self.files.tiles.reveal(ui, index);
        }
    }

    /// Shows what is selected.
    pub fn mark(&mut self, ui: &mut Ui) {
        self.columns.tell_again();
        self.files.tiles.mark(ui, &self.tabs[self.current].open);
    }

    /// Selects the files that were just made, if they are listed by now.
    /// Returns whether it did.
    pub fn select_made(&mut self, ui: &mut Ui, made: &mut Option<Selected>) -> bool {
        let tab = &mut self.tabs[self.current];
        let here = |made: &mut Selected| !tab.open.is_results() && tab.open.is_of(&made.folder);
        let Some(new) = made.take_if(here) else {
            return false;
        };
        let open = &tab.open;
        let find = |name: &String| {
            open.find(&Place::Inside {
                parent: new.folder.clone(),
                name: name.clone(),
            })
        };
        let found: Vec<u32> = new.names.iter().filter_map(find).collect();
        let elsewhere = found.is_empty() && !open.is_folder();
        if elsewhere || found.len() < new.names.len() && tab.again().is_some() {
            // The next listing has them, or their own folder.
            *made = Some(new);
            return false;
        }
        // The first of them in the order on the screen gets the keys.
        let open = &mut tab.open;
        let mut shown: Vec<usize> =
            (found.iter().filter_map(|&entry| open.index_of(entry))).collect();
        shown.sort_unstable();
        let Some(&first) = shown.first() else {
            return false;
        };
        let picked: Vec<u32> = shown.iter().map(|&index| open.order[index]).collect();
        open.selection.clear();
        open.selection
            .range(&open.entries, &picked, picked[0], false);
        self.reveal(ui, Some(first));
        self.mark(ui);
        true
    }

    /// The next picture to make for the files in view.
    pub fn next_picture(&mut self, ticket: PictureTicket) -> Option<PictureRequest> {
        let next = self.thumbs.next(ticket);
        let next = next.or_else(|| self.columns.picture().next(ticket))?;
        Some(picture_request(ticket, self.open(), next))
    }

    /// Shows a picture that has come. Returns whether this pane asked for it.
    pub fn pictured(
        &mut self,
        ui: &mut Ui,
        ticket: PictureTicket,
        picture: Option<&Image>,
    ) -> bool {
        if let Some(entry) = self.columns.picture().arrived(ui, ticket, picture) {
            let pictures = self.columns.picture();
            self.files.facts.show_picture(ui, pictures, entry);
            return true;
        }
        let Some(entry) = self.thumbs.arrived(ui, ticket, picture) else {
            return false;
        };
        self.files
            .tiles
            .show_picture(ui, self.open(), entry, &self.thumbs);
        true
    }

    /// Brings the files on the screen up to date, in every frame.
    pub fn settle(&mut self, ui: &mut Ui, tags: &Tags, now: Instant) {
        self.settle_columns(ui, tags, now);
        self.files.fit_facts(ui, &self.view);
        let open = &self.tabs[self.current].open;
        let filled = self
            .files
            .tiles
            .settle(ui, open, &self.view, &self.thumbs, tags);
        if filled && self.view.mode == Mode::Grid {
            let near = self.files.tiles.near(open).iter().copied();
            self.thumbs.want(ui, near.filter(|&i| has_picture(open, i)));
        }
    }
}
