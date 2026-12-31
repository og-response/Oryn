use std::path::Path;

use organza::Ui;
use oryn_words::tr;

use super::browser::{Answer, Browser, trail};
use crate::saved::{KnownSearch, SavedSearch};

pub trait KeepSearches: Send + Sync {
    fn read(&self) -> Result<Vec<SavedSearch>, String>;

    fn put(&self, before: Option<&str>, search: &SavedSearch) -> Result<Vec<SavedSearch>, String>;

    fn remove(&self, name: &str) -> Result<Vec<SavedSearch>, String>;
}

fn known(saved: SavedSearch) -> KnownSearch {
    KnownSearch {
        trail: trail(Path::new(&saved.search.folder)),
        saved,
    }
}

impl Browser {
    pub(super) fn read_searches(&self) {
        if let Some(searches) = self.searches.clone() {
            self.outbox
                .start(move |_| Answer::Searches(searches.read()));
        }
    }

    pub(super) fn show_searches(
        &mut self,
        ui: &mut Ui,
        searches: Result<Vec<SavedSearch>, String>,
    ) {
        let trouble = match searches {
            Ok(list) => {
                self.saved = list;
                None
            }
            Err(why) => Some(why),
        };
        self.show_places(ui);
        let known = self.saved.iter().cloned().map(known).collect();
        self.window.set_searches(ui, known, trouble.as_deref());
    }

    pub(super) fn put_search(&mut self, ui: &mut Ui, before: Option<&str>, search: &SavedSearch) {
        let kept = match &self.searches {
            Some(searches) => searches.put(before, search),
            None => Err(tr!("This window does not keep them").into()),
        };
        self.show_searches(ui, kept);
    }

    pub(super) fn drop_search(&mut self, ui: &mut Ui, name: &str) {
        let kept = match &self.searches {
            Some(searches) => searches.remove(name),
            None => Err(tr!("This window does not keep them").into()),
        };
        self.show_searches(ui, kept);
    }
}
