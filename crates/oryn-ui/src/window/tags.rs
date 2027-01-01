//! The tags of the files, and the panel that gives them to the selected ones.

use organza::{Point, Ui};
use oryn_words::tr;

use super::Window;
use super::menu::Takes;
use super::pane::Pane;
use crate::dialog::Dialog;
use crate::kit::Ticked;
use crate::message::Message;
use crate::tags::{Tags, TagsPanel};
use crate::tags_dialog::{TagEdit, TagsDialog};
use crate::work::Work;

impl Window {
    /// Shows other tags on the files, and has the files of a tag listed again.
    pub fn set_tags(&mut self, ui: &mut Ui, tags: Tags) {
        if tags != self.tags {
            self.tags = tags;
            for pane in self.panes().filter(|pane| pane.shown) {
                pane.show_tags(ui, &self.tags);
            }
            self.renew_tags_panel(ui);
            if let Some(Dialog::Tags(dialog)) = &mut self.jobs.dialog {
                dialog.show(ui, &self.tags);
            }
            self.panes_mut().for_each(Pane::tags_changed);
            self.list_again();
            self.list_again_beside();
        }
    }

    pub fn tag_kept(&mut self, ui: &mut Ui, trouble: Option<&str>) {
        self.hear(ui);
        if let Some(Dialog::Tags(dialog)) = &mut self.jobs.dialog {
            if dialog.kept(ui, trouble) {
                self.cancel(ui);
            }
        } else if let Some(why) = trouble {
            self.say(ui, tr!("The tags stay as they were. {why}", why = why));
        }
    }

    pub fn tag_renamed(&mut self, ui: &mut Ui, from: &str, to: &str) {
        for pane in self.panes_mut() {
            pane.tag_renamed(from, to);
        }
        self.show_tabs(ui);
        self.show_path(ui);
        let path = self.pane.open().path();
        self.parts.sidebar.mark(ui, path);
    }

    pub(super) fn edit_tags(&mut self, ui: &mut Ui, edit: TagEdit) {
        if self.jobs.dialog.is_none() {
            self.close_tags(ui);
            self.close_path(ui);
            let once = edit != TagEdit::List;
            let mut dialog = TagsDialog::open(ui, &self.parts.kit, self.tags.clone(), once);
            let work = dialog.edit(ui, edit);
            self.jobs.dialog = Some(Dialog::Tags(dialog));
            work.into_iter().for_each(|work| self.jobs.ask(work));
        } else {
            self.work(ui, Message::EditTags(edit));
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
        let open = self.pane.open();
        if open.selection.count() > 0 {
            let files = open.chosen().map(|entry| open.place_of(entry)).collect();
            let panel = TagsPanel::open(ui, &self.parts.kit, at, &self.tags, &self.ticked());
            self.put_above(ui, panel.node, Takes::Tagged(files));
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
        if let Some(ticked) = ticked.filter(|_| self.tags_panel.is_some()) {
            let on = ticked != Ticked::Yes;
            self.jobs.ask(Work::Tag { files, tag, on });
        }
    }
}
