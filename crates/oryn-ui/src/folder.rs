//! An open folder, and the tab that shows it.

use crate::entries::Entries;
use crate::order::{Sort, arrange};
use crate::selection::Selection;

/// A folder on the way to the open one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: String,
}

/// A folder the host has listed.
pub struct Folder {
    /// The folders from the outermost to this one, which is the last.
    pub trail: Vec<Crumb>,
    pub entries: Entries,
    /// The time of the listing, counted as [`crate::Entry::modified`]. The
    /// words "Today" and "Yesterday" go by it.
    pub now: i64,
}

/// A folder to list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    At(String),
    /// The folder with this name in the folder at `parent`.
    Inside {
        parent: String,
        name: String,
    },
}

/// A folder in a tab, with what is shown and selected of it. The default is
/// what a tab holds before its first folder has come.
#[derive(Default)]
pub(crate) struct Open {
    pub trail: Vec<Crumb>,
    pub entries: Entries,
    pub now: i64,
    /// The entries shown, in their order.
    pub order: Vec<u32>,
    pub selection: Selection,
    pub filter: String,
    /// How far it was scrolled when its tab went behind another.
    pub offset: f32,
    sort: Sort,
}

impl Open {
    fn new(folder: Folder, sort: Sort) -> Open {
        let order = arrange(&folder.entries, sort, "");
        Open {
            trail: folder.trail,
            entries: folder.entries,
            now: folder.now,
            order,
            selection: Selection::default(),
            filter: String::new(),
            offset: 0.,
            sort,
        }
    }

    /// Whether a folder has come.
    pub fn is_here(&self) -> bool {
        !self.trail.is_empty()
    }

    pub fn path(&self) -> &str {
        self.trail.last().map_or("", |c| &c.path)
    }

    pub fn label(&self) -> &str {
        self.trail.last().map_or("", |c| &c.label)
    }

    /// Puts the files in the order of `sort`. Returns whether that changed anything.
    pub fn sort(&mut self, sort: Sort) -> bool {
        let changed = self.sort != sort;
        if changed {
            self.sort = sort;
            self.order = arrange(&self.entries, sort, &self.filter);
        }
        changed
    }

    /// Shows the files with `filter` in their names. The selection goes, so
    /// that no file is selected that is not shown.
    pub fn filter(&mut self, filter: String) {
        self.selection.clear();
        self.order = arrange(&self.entries, self.sort, &filter);
        self.filter = filter;
    }

    /// Where the entry stands among those shown.
    pub fn index_of(&self, entry: u32) -> Option<usize> {
        self.order.iter().position(|&e| e == entry)
    }
}

/// A place in the history of a tab, as it was left.
struct Stop {
    path: String,
    offset: f32,
    /// The file the cursor was on.
    cursor: Option<String>,
}

/// How a tab gets to a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Travel {
    To,
    Back,
    Forward,
}

#[derive(Default)]
pub(crate) struct Tab {
    pub open: Open,
    /// Why the last folder did not open.
    pub trouble: Option<String>,
    back: Vec<Stop>,
    forward: Vec<Stop>,
    /// The listing the tab waits for.
    waits: Option<(u32, Travel)>,
}

/// What to show of a folder that has just opened.
pub(crate) struct Arrival {
    pub offset: f32,
    pub cursor: Option<usize>,
}

impl Tab {
    pub fn waits_for(&mut self, ticket: u32, travel: Travel) {
        self.waits = Some((ticket, travel));
    }

    pub fn is_waiting_for(&self, ticket: u32) -> bool {
        self.waits.is_some_and(|(t, _)| t == ticket)
    }

    /// Where Back or Forward leads.
    pub fn next(&self, travel: Travel) -> Option<Place> {
        let stops = match travel {
            Travel::Back => &self.back,
            Travel::Forward => &self.forward,
            Travel::To => return None,
        };
        stops.last().map(|stop| Place::At(stop.path.clone()))
    }

    /// Takes the answer the tab waited for. A folder that could not be read
    /// leaves the tab where it is. `offset` is how far the tab is scrolled.
    pub fn arrive(
        &mut self,
        folder: Result<Folder, String>,
        sort: Sort,
        offset: f32,
    ) -> Option<Arrival> {
        let (_, travel) = self.waits.take()?;
        let folder = match folder {
            Ok(folder) => folder,
            Err(why) => {
                self.trouble = Some(why);
                return None;
            }
        };
        self.trouble = None;
        let mut open = Open::new(folder, sort);
        let stop = match travel {
            Travel::To => {
                self.forward.clear();
                None
            }
            Travel::Back => self.back.pop(),
            Travel::Forward => self.forward.pop(),
        };
        let left = Some(&self.open)
            .filter(|left| left.is_here())
            .map(|left| Stop {
                cursor: left
                    .selection
                    .cursor
                    .map(|i| left.entries.get(i as usize).name.into()),
                path: left.path().into(),
                offset,
            });
        // The way up selects the folder it came from.
        let came_from = left
            .as_ref()
            .filter(|_| travel == Travel::To)
            .and_then(|left| {
                let name = left.path.strip_prefix(open.path())?;
                Some(name.trim_matches(['/', '\\']).to_string())
            });
        match travel {
            Travel::Back => self.forward.extend(left),
            Travel::Forward => self.back.extend(left),
            // The same folder again is no step.
            Travel::To => self
                .back
                .extend(left.filter(|left| left.path != open.path())),
        }
        let (offset, name) = stop.map_or((0., came_from), |stop| (stop.offset, stop.cursor));
        let entry = name.and_then(|name| open.entries.position(&name));
        if let Some(entry) = entry {
            open.selection.only(&open.entries, entry as u32);
        }
        let cursor = entry.and_then(|entry| open.index_of(entry as u32));
        self.open = open;
        Some(Arrival { offset, cursor })
    }
}
