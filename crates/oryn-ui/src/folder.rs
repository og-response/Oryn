//! An open folder, and the tab that shows it.

use std::collections::HashMap;

use organza_files::{Listing, Sort, local_time};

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
    pub entries: Listing,
    /// The time of the listing, in seconds since 1970 in UTC. The words
    /// "Today" and "Yesterday" go by it.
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
    pub entries: Listing,
    /// The time of the listing on the user's clock.
    pub now: i64,
    /// Why the folder can not be read any more, when it changed and cannot.
    pub gone: Option<String>,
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
        let order = folder.entries.order(sort, "");
        Open {
            trail: folder.trail,
            entries: folder.entries,
            now: local_time(folder.now),
            gone: None,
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
            self.order = self.entries.order(sort, &self.filter);
        }
        changed
    }

    /// Shows the files with `filter` in their names. The selection goes, so
    /// that no file is selected that is not shown.
    pub fn filter(&mut self, filter: String) {
        self.selection.clear();
        self.order = self.entries.order(self.sort, &filter);
        self.filter = filter;
    }

    /// Takes what is in the folder now, and nothing when it cannot be read any
    /// more. What was selected stays so, by its name. Returns where the
    /// selected entries and those in `shown` went, or None when nothing changed.
    pub fn refresh(&mut self, folder: Result<Folder, String>, shown: &[u32]) -> Option<Moves> {
        let (entries, gone) = match folder {
            Ok(folder) => {
                self.now = local_time(folder.now);
                (folder.entries, None)
            }
            Err(why) => (Listing::default(), Some(why)),
        };
        if gone == self.gone && entries == self.entries {
            return None;
        }
        let old = std::mem::replace(&mut self.entries, entries);
        let picked = &self.selection;
        let ends = picked.anchor.into_iter().chain(picked.cursor);
        let known = picked.iter().chain(ends).chain(shown.iter().copied());
        let mut known: HashMap<&str, u32> = known
            .map(|entry| (old.get(entry as usize).name, entry))
            .collect();
        let mut moves = Moves::default();
        for (to, entry) in (0..).zip(self.entries.iter()) {
            if let Some(from) = known.remove(entry.name) {
                let same = entry == old.get(from as usize);
                moves.0.insert(from, Move { to, same });
            }
        }
        self.selection = picked.moved(&self.entries, |entry| moves.to(entry));
        self.order = self.entries.order(self.sort, &self.filter);
        self.gone = gone;
        Some(moves)
    }

    /// Where the entry stands among those shown.
    pub fn index_of(&self, entry: u32) -> Option<usize> {
        self.order.iter().position(|&e| e == entry)
    }
}

/// Where entries went when their folder was listed again.
#[derive(Default)]
pub(crate) struct Moves(HashMap<u32, Move>);

struct Move {
    to: u32,
    /// Whether the size and the date are the same too.
    same: bool,
}

impl Moves {
    /// Where the entry is now.
    pub fn to(&self, entry: u32) -> Option<u32> {
        self.0.get(&entry).map(|m| m.to)
    }

    /// Where the entry is now, if its content did not change.
    pub fn to_same(&self, entry: u32) -> Option<u32> {
        self.0.get(&entry).filter(|m| m.same).map(|m| m.to)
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
    /// It lists the folder that is open again.
    Stay,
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
    /// Whether the folder changed since its listing was asked for.
    stale: bool,
}

/// What to show of a folder that has just opened.
pub(crate) struct Arrival {
    pub offset: f32,
    pub cursor: Option<usize>,
}

impl Tab {
    pub fn waits_for(&mut self, ticket: u32, travel: Travel) {
        // The answer to a question that is overtaken does not come to the tab.
        self.stale =
            travel != Travel::Stay && (self.stale || matches!(self.waits, Some((_, Travel::Stay))));
        self.waits = Some((ticket, travel));
    }

    /// How the tab gets to the folder of this ticket, if it waits for it.
    pub fn waiting(&self, ticket: u32) -> Option<Travel> {
        self.waits
            .filter(|(t, _)| *t == ticket)
            .map(|(_, travel)| travel)
    }

    /// The files of the open folder changed.
    pub fn is_stale(&mut self) {
        self.stale = self.open.is_here();
    }

    /// The path to list again now. A tab asks for one listing at a time.
    pub fn again(&self) -> Option<&str> {
        (self.stale && self.waits.is_none()).then(|| self.open.path())
    }

    /// Takes the answer to a question that was asked to [`Travel::Stay`]. See [`Open::refresh`].
    pub fn refresh(&mut self, folder: Result<Folder, String>, shown: &[u32]) -> Option<Moves> {
        self.waits = None;
        self.open.refresh(folder, shown)
    }

    /// Where Back or Forward leads.
    pub fn next(&self, travel: Travel) -> Option<Place> {
        let stops = match travel {
            Travel::Back => &self.back,
            Travel::Forward => &self.forward,
            Travel::To | Travel::Stay => return None,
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
        (self.trouble, self.stale) = (None, false);
        let mut open = Open::new(folder, sort);
        let stop = match travel {
            Travel::Back => self.back.pop(),
            Travel::Forward => self.forward.pop(),
            Travel::To | Travel::Stay => {
                self.forward.clear();
                None
            }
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
            Travel::To | Travel::Stay => self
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

#[cfg(test)]
pub(crate) mod tests {
    use organza_files::{Entry, ListingBuilder};

    use super::*;

    /// A listing from names. A name that ends in `/` is a folder. The size and
    /// the date count up in the order given.
    pub(crate) fn listing(names: &[&str]) -> Listing {
        let mut found = ListingBuilder::default();
        for (i, name) in names.iter().enumerate() {
            found.push(Entry {
                name: name.trim_end_matches('/'),
                folder: name.ends_with('/'),
                size: i as u64 * 1000,
                modified: i as i64 * 60,
                ..Entry::default()
            });
        }
        found.build()
    }

    fn folder(names: &[&str]) -> Folder {
        Folder {
            trail: Vec::new(),
            entries: listing(names),
            now: 0,
        }
    }

    #[test]
    fn a_folder_that_is_listed_again_keeps_what_was_selected_by_name() {
        let mut open = Open::new(folder(&["b", "c", "d"]), Sort::default());
        let all = open.order.clone();
        open.selection.range(&open.entries, &all[1..], 2, false);
        assert!(open.refresh(Ok(folder(&["b", "c", "d"])), &[]).is_none());
        // `a` came, `b` changed and `c` went.
        let moves = open.refresh(Ok(folder(&["a", "b", "d"])), &[0]);
        let moves = moves.expect("it changed");
        assert_eq!((moves.to(0), moves.to_same(0)), (Some(1), None));
        assert_eq!((moves.to(1), moves.to_same(2)), (None, Some(2)));
        assert_eq!(open.selection.iter().collect::<Vec<_>>(), [2]);
        assert_eq!((open.selection.count(), open.selection.size()), (1, 2000));
        assert_eq!(open.selection.cursor, Some(2));
        assert!(open.refresh(Err("gone".into()), &[]).is_some());
        assert_eq!(open.gone.as_deref(), Some("gone"));
        assert_eq!(open.selection.count() + open.order.len(), 0);
        assert!(open.refresh(Ok(folder(&[])), &[]).is_some() && open.gone.is_none());
    }

    #[test]
    fn a_tab_asks_again_once_for_what_changed_while_it_waited() {
        let mut tab = Tab::default();
        tab.is_stale();
        assert_eq!(tab.again(), None, "it has no folder yet");
        tab.waits_for(1, Travel::To);
        let at = |path: &str| Crumb {
            label: path.into(),
            path: path.into(),
        };
        let there = Folder {
            trail: vec![at("/a")],
            ..folder(&["b"])
        };
        assert!(tab.arrive(Ok(there), Sort::default(), 0.).is_some());
        tab.is_stale();
        assert_eq!(tab.again(), Some("/a"));
        tab.waits_for(2, Travel::Stay);
        assert_eq!(tab.again(), None);
        tab.is_stale();
        assert!(tab.refresh(Ok(folder(&["b", "c"])), &[]).is_some());
        assert_eq!(tab.again(), Some("/a"), "it changed again meanwhile");
        tab.waits_for(3, Travel::Stay);
        // The way to another folder overtakes the answer, and then fails.
        tab.waits_for(4, Travel::To);
        assert!(
            tab.arrive(Err("gone".into()), Sort::default(), 0.)
                .is_none()
        );
        assert_eq!(tab.again(), Some("/a"));
    }
}
