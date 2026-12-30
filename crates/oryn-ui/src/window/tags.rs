//! The tags of the files, and the panel that gives them to the selected ones.

use organza::{Point, Ui};

use super::Window;
use super::pane::Pane;
use crate::kit::Ticked;
use crate::tags::{Tags, TagsPanel};
use crate::work::Work;

impl Window {
    /// Shows other tags on the files, and has the files of a tag listed again.
    pub fn set_tags(&mut self, ui: &mut Ui, tags: Tags) {
        if tags != self.tags {
            self.tags = tags;
            for pane in self.panes().filter(|pane| pane.shown) {
                pane.files.show_tags(ui, pane.open(), &self.tags);
            }
            self.renew_tags_panel(ui);
            self.panes_mut().for_each(Pane::tags_changed);
            self.list_again();
            self.list_again_beside();
        }
    }

    /// Which tags the selected files have.
    fn ticked(&self) -> Vec<Ticked> {
        let open = self.pane.open();
        self.tags
            .ticked(open.chosen().map(|entry| open.place_of(entry)))
    }

    pub(super) fn open_tags(&mut self, ui: &mut Ui, at: Point) {
        self.close_tags(ui);
        if self.pane.open().selection.count() > 0 {
            let panel = TagsPanel::open(ui, &self.parts.kit, at, &self.tags, &self.ticked());
            self.tags_panel = Some(panel);
        }
    }

    pub(super) fn close_tags(&mut self, ui: &mut Ui) {
        if let Some(panel) = self.tags_panel.take() {
            ui.close_overlay(panel.node);
        }
    }

    /// The tags or the selected files are others now. Without files the panel
    /// is of no use.
    pub(super) fn renew_tags_panel(&mut self, ui: &mut Ui) {
        let ticked = match &self.tags_panel {
            None => return,
            Some(_) if self.pane.open().selection.count() == 0 => return self.close_tags(ui),
            Some(_) => self.ticked(),
        };
        if let Some(panel) = &mut self.tags_panel {
            panel.show(ui, &self.tags, &ticked);
        }
    }

    /// Gives the selected files a tag, or takes it away when all have it.
    pub(super) fn toggle_tag(&mut self, tag: String) {
        let place = self.tags.list().iter().position(|t| t.name == tag);
        let ticked = place.and_then(|place| self.ticked().get(place).copied());
        let files = self.pane.open().selected();
        if let Some(ticked) = ticked.filter(|_| !files.names.is_empty()) {
            let on = ticked != Ticked::Yes;
            self.jobs.ask(Work::Tag { files, tag, on });
        }
    }
}
