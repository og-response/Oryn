use organza::{Menu, NodeId, Point, Ui};

use super::{Window, steps};
use crate::folder::{Place, Travel};
use crate::message::Message;

/// What is open above the files, and what a click in it took at that time.
pub(super) struct Above {
    node: NodeId,
    takes: Takes,
}

pub(super) enum Takes {
    /// What the items say themselves.
    Own,
    /// The view of the active pane, which is the right one or not.
    View(bool),
    Files {
        right: bool,
        folder: String,
        results: Option<u32>,
        files: Vec<Place>,
        /// Whether a click can take `pair`, as Compare files does.
        compares: bool,
        pair: Option<[Place; 2]>,
    },
    /// Some of them can go.
    Tagged(Vec<Place>),
    Tab(usize, TabNow),
    Steps(bool, Travel, Vec<String>),
}

/// The side of its pane, the tab in front, how many there are, and its path.
type TabNow = (bool, usize, usize, Option<String>);

impl Window {
    pub(super) fn open_menu(&mut self, ui: &mut Ui, at: Point, menu: Menu, takes: Takes) {
        let node = self.parts.kit.menus.open_menu(ui, at, menu);
        self.put_above(ui, node, takes);
    }

    pub(super) fn put_above(&mut self, ui: &mut Ui, node: NodeId, takes: Takes) {
        self.close_above(ui);
        self.above = Some(Above { node, takes });
    }

    pub(super) fn takes_files(&self, compares: bool) -> Takes {
        let open = self.pane.open();
        Takes::Files {
            right: self.right,
            folder: open.path().into(),
            results: open.results.as_ref().map(|results| results.ticket),
            files: open.chosen().map(|entry| open.place_of(entry)).collect(),
            compares,
            pair: self.two_files(),
        }
    }

    pub(super) fn tab_now(&self, index: usize) -> TabNow {
        let tabs = &self.pane.tabs;
        let path = tabs.get(index).and_then(|tab| tab.path());
        (
            self.right,
            self.pane.current,
            tabs.len(),
            path.map(Into::into),
        )
    }

    pub(super) fn still_takes(&self, takes: &Takes) -> bool {
        let open = self.pane.open();
        let count = open.selection.count();
        match takes {
            Takes::Own => true,
            Takes::View(right) => self.right == *right,
            Takes::Files {
                right,
                folder,
                results,
                files,
                compares,
                pair,
            } => {
                self.right == *right
                    && open.path() == folder
                    && open.results.as_ref().map(|results| results.ticket) == *results
                    && count == files.len()
                    && open.chosen_are_of(files)
                    && (!compares || self.two_files() == *pair)
            }
            Takes::Tagged(files) => count > 0 && open.chosen_are_of(files),
            Takes::Tab(index, tab) => self.tab_now(*index) == *tab,
            Takes::Steps(right, travel, paths) => {
                let now = self.pane.tab().steps(*travel).take(steps::MOST);
                self.right == *right && now.eq(paths.iter().map(String::as_str))
            }
        }
    }

    /// Closes the menu, or the panel of the tags, when a click in it would take
    /// something else now.
    pub(super) fn check_above(&mut self, ui: &mut Ui) {
        let same = |above: &Above| self.still_takes(&above.takes);
        if !self.above.as_ref().is_none_or(same) {
            self.close_above(ui);
        }
    }

    fn close_above(&mut self, ui: &mut Ui) {
        if let Some(above) = self.above.take() {
            ui.close_overlay(above.node);
            self.tags_panel.take_if(|panel| panel.node == above.node);
        }
    }

    /// The message itself. One of a menu that is not for the same any more is
    /// none.
    pub(super) fn of_menu(&mut self, message: Message) -> Option<Message> {
        match message {
            Message::OfMenu(message) => self.above.take().map(|_| *message),
            message => Some(message),
        }
    }

    pub(super) fn forget_closed(&mut self, ui: &Ui) {
        self.above
            .take_if(|above| !ui.overlays().contains(&above.node));
    }
}
