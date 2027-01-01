use std::path::{Path, PathBuf};

use organza::Ui;
use oryn_words::{tr, translated};

use super::Window;
use crate::files::Stand;
use crate::folder::{Place, Travel};
use crate::location::Location;
use crate::work::{ON_SERVER, Work};

pub(super) struct Sync {
    bases: [PathBuf; 2],
    side: usize,
    last: Location,
}

impl Window {
    pub(super) fn swap_panes(&mut self, ui: &mut Ui) {
        if !self.other.as_ref().is_some_and(|other| other.shown) {
            return;
        }
        self.close_path(ui);
        self.close_quick(ui);
        self.pane.stand(ui, Stand::Hidden);
        if let Some(other) = &mut self.other {
            other.stand(ui, Stand::Hidden);
            std::mem::swap(&mut self.pane, other);
            std::mem::swap(&mut self.pane.files, &mut other.files);
        }
        if let Some(sync) = &mut self.sync {
            sync.bases.swap(0, 1);
            sync.last = self.pane.open().path().clone();
        }
        self.show_all(ui);
        self.pane.files.focus(ui);
        let pins = self.pins();
        if pins.iter().any(|side| !side.is_empty()) {
            self.jobs.ask(Work::KeepPins(pins));
        }
    }

    pub(super) fn toggle_sync(&mut self, ui: &mut Ui) {
        if self.sync.take().is_some() {
            return self.tell_sync(ui, tr!("Each pane goes its own way again"));
        }
        let Some(other) = self.other.as_ref().filter(|other| other.shown) else {
            return;
        };
        let folders = [self.pane.open(), other.open()];
        if !folders
            .iter()
            .all(|open| open.is_here() && open.is_folder())
        {
            return self.tell_sync(ui, tr!("Open a folder in each pane first"));
        }
        let [Some(mine), Some(theirs)] = folders.map(|open| open.path().local()) else {
            return self.tell_sync(ui, translated(ON_SERVER));
        };
        let mut bases = [mine, theirs];
        let last = self.pane.open().path().clone();
        let side = usize::from(self.right);
        if self.right {
            bases.swap(0, 1);
        }
        self.sync = Some(Sync { bases, side, last });
        self.tell_sync(ui, tr!("The other pane goes along with this one now"));
    }

    pub(super) fn settle_sync(&mut self, ui: &mut Ui) {
        let Some(sync) = &mut self.sync else {
            return;
        };
        let path = self.pane.open().path();
        let side = usize::from(self.right);
        if side != sync.side {
            (sync.side, sync.last) = (side, path.clone());
            return;
        }
        let Some(other) = self.other.as_mut().filter(|other| other.shown) else {
            self.sync = None;
            return;
        };
        if *path == sync.last || path.is_nowhere() {
            return;
        }
        sync.last = path.clone();
        let path = path.here().map(Path::new);
        let way = path.and_then(|path| path.strip_prefix(&sync.bases[side]).ok());
        let Some(way) = way else {
            self.sync = None;
            let words = tr!("This folder is outside. Each pane goes its own way again");
            return self.tell_sync(ui, words);
        };
        let there = sync.bases[1 - side].components();
        let there: PathBuf = there.chain(way.components()).collect();
        let there = Location::from(there);
        if other.open().is_results() || other.open().path().is_same(&there) {
            return;
        }
        let place = Place::At(there);
        self.lists.ask(other.tab_mut(), place, Travel::To);
        other.tab_mut().follows = true;
    }

    pub(super) fn stays_apart(&mut self, ui: &mut Ui, index: usize) {
        let Some(other) = &mut self.other else {
            return;
        };
        let tab = &mut other.tabs[index];
        if !std::mem::take(&mut tab.follows) {
            return;
        }
        tab.trouble = None;
        let words = tr!(
            "The other pane has no folder {name}",
            name = tab.asked.name()
        );
        tab.asked = tab.open.path().clone();
        self.tell_sync(ui, &words);
    }

    fn tell_sync(&mut self, ui: &mut Ui, words: &str) {
        self.jobs.tell(words.into());
        self.show_status(ui);
    }
}
