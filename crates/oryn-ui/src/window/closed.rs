use std::path::Path;

use organza::Ui;
use oryn_words::tr;

use super::Window;
use super::pane::Pane;
use crate::folder::{Place, Seek, Tab, Travel};
use crate::saved::{KnownSearch, SavedSearch};
use crate::work::Work;

const LIMIT: usize = 20;

enum Was {
    Folder(Box<Tab>),
    Results(KnownSearch),
}

struct Closed {
    index: usize,
    was: Was,
}

#[derive(Default)]
pub(super) struct ClosedTabs(Vec<Closed>);

impl ClosedTabs {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn keep(&mut self, index: usize, tab: Tab) {
        let was = match &tab.open.results {
            Some(results) => Was::Results(KnownSearch {
                saved: SavedSearch {
                    name: String::new(),
                    search: results.search.clone(),
                },
                trail: tab.open.trail.clone(),
            }),
            None => match tab.close() {
                Some(tab) => Was::Folder(Box::new(tab)),
                None => return,
            },
        };
        if self.0.len() == LIMIT {
            self.0.remove(0);
        }
        self.0.push(Closed { index, was });
    }

    pub fn tag_renamed(&mut self, from: &str, to: &str) {
        for closed in &mut self.0 {
            if let Was::Folder(tab) = &mut closed.was {
                tab.tag_renamed(from, to);
            }
        }
    }
}

pub(super) struct Run {
    pub ticket: u32,
    pub known: KnownSearch,
    pub index: Option<usize>,
}

impl Window {
    pub(super) fn reopen_tab(&mut self, ui: &mut Ui) {
        let Some(Closed { index, was }) = self.pane.closed.0.pop() else {
            return;
        };
        match was {
            Was::Folder(tab) => {
                self.pane.insert_tab(ui, index, *tab);
                self.travel(Travel::Forward);
                self.pane.tab_mut().seek = Some(Seek::Closed);
                self.show_tab(ui);
            }
            Was::Results(known) => self.run_known(known, Some(index)),
        }
    }

    pub(super) fn run_known(&mut self, known: KnownSearch, index: Option<usize>) {
        self.jobs.ticket += 1;
        let ticket = self.jobs.ticket;
        let search = known.saved.search.clone();
        self.jobs.runs.push(Run {
            ticket,
            known,
            index,
        });
        self.jobs.ask(Work::Search { ticket, search });
    }

    pub(super) fn seek_above(&mut self, beside: bool, index: usize) -> bool {
        let pane = match &mut self.other {
            Some(other) if beside => other,
            _ => &mut self.pane,
        };
        let tab = &mut pane.tabs[index];
        let Some(seek) = tab.seek.take() else {
            return false;
        };
        let above = Path::new(&tab.asked).parent().and_then(Path::to_str);
        let Some(above) = above.filter(|above| !above.is_empty()).map(String::from) else {
            return false;
        };
        let gone = match seek {
            Seek::Closed => tab.asked.clone(),
            Seek::Above(gone) => gone,
        };
        tab.skip_back(&above);
        self.lists.ask(tab, Place::At(above), Travel::To);
        tab.seek = Some(Seek::Above(gone));
        true
    }

    pub(super) fn tell_found(&mut self, seek: Option<Seek>) {
        if let Some(Seek::Above(gone)) = seek {
            let name = Path::new(&gone).file_name();
            let name = name.map_or(gone.as_str().into(), |name| name.to_string_lossy());
            self.jobs.tell(tr!(
                "{name} cannot be opened any more. This is the nearest folder.",
                name = name
            ));
        }
    }
}

impl Pane {
    pub fn insert_tab(&mut self, ui: &Ui, index: usize, tab: Tab) {
        self.leave_tab(ui);
        self.current = index.min(self.tabs.len());
        self.tabs.insert(self.current, tab);
    }
}
