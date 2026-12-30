//! An open folder, and the tab that shows it.

use std::path::{Path, PathBuf};

use organza_files::{Listing, Sort, local_time};

use crate::format;
use crate::message::Step;
use crate::pattern::Pattern;
use crate::results::Results;
use crate::search::Hit;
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

impl Place {
    pub(crate) fn path(&self) -> PathBuf {
        match self {
            Place::At(path) => path.into(),
            Place::Inside { parent, name } => Path::new(parent).join(name),
        }
    }
}

/// Which files of a folder are shown, and in what order.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Arrangement {
    pub sort: Sort,
    /// Whether those that the system hides are shown.
    pub hidden: bool,
}

/// A folder in a tab, with what is shown and selected of it. The default is
/// what a tab holds before its first folder has come.
///
/// The results of a search stand in a tab as a folder does. They are not in one
/// folder, so what needs that of a file asks [`Open::parent`], and [`Open::path`]
/// leads nowhere. A tab holds either results or folders as long as it is there.
#[derive(Default)]
pub(crate) struct Open {
    /// The way to the folder, or to the one that was searched.
    pub trail: Vec<Crumb>,
    /// The search that found the files, unless it is a folder.
    pub results: Option<Results>,
    pub entries: Listing,
    /// Whether results came while they were out of sight.
    pub grew: bool,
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
    arrangement: Arrangement,
}

impl Open {
    fn new(folder: Folder, arrangement: Arrangement) -> Open {
        let order = arranged(&folder.entries, arrangement, "");
        Open {
            trail: folder.trail,
            results: None,
            grew: false,
            entries: folder.entries,
            now: local_time(folder.now),
            gone: None,
            order,
            selection: Selection::default(),
            filter: String::new(),
            offset: 0.,
            arrangement,
        }
    }

    /// The results of a search below the folder at the end of `trail`. None has
    /// come so far. `now` is the time in seconds since 1970 in UTC.
    pub fn searched(trail: Vec<Crumb>, results: Results, now: i64) -> Open {
        Open {
            trail,
            results: Some(results),
            now: local_time(now),
            ..Open::default()
        }
    }

    /// Whether a folder has come.
    pub fn is_here(&self) -> bool {
        !self.trail.is_empty()
    }

    pub fn is_results(&self) -> bool {
        self.results.is_some()
    }

    /// The path of the open folder. Results have none, so that nothing is done to
    /// files of the same names in the folder that was searched.
    pub fn path(&self) -> &str {
        if self.is_results() { "" } else { self.root() }
    }

    /// The path of the open folder, or of the one that was searched.
    pub fn root(&self) -> &str {
        self.trail.last().map_or("", |c| &c.path)
    }

    /// The path of the folder that the entry is in.
    pub fn parent(&self, entry: u32) -> &str {
        match &self.results {
            Some(results) => results.parent(entry),
            None => self.path(),
        }
    }

    pub fn label(&self) -> &str {
        match &self.results {
            Some(results) => &results.label,
            None => self.folder_label(),
        }
    }

    fn folder_label(&self) -> &str {
        self.trail.last().map_or("", |c| &c.label)
    }

    /// Where the entry is, in words: its folder, and for a result the way to it.
    pub fn place(&self, entry: u32) -> String {
        let label = self.folder_label();
        match &self.results {
            Some(results) => results.place(entry, self.root(), label),
            None => label.into(),
        }
    }

    /// Takes more results of the search. What was selected stays so. Returns
    /// where the entries went.
    pub fn add(&mut self, hits: Vec<Hit>) -> Option<Moves> {
        let (entries, places) = self.results.as_mut()?.add(hits);
        let old = std::mem::replace(&mut self.entries, entries);
        let moves = Moves { old, places };
        self.show(|entry| moves.to(entry));
        Some(moves)
    }

    /// Shows the files in this way. What goes out of sight is not selected any more.
    pub fn arrange(&mut self, arrangement: Arrangement) {
        // The user has said for the search whether it finds hidden files.
        let arrangement = Arrangement {
            hidden: arrangement.hidden || self.is_results(),
            ..arrangement
        };
        if self.arrangement != arrangement {
            self.arrangement = arrangement;
            self.show(Some);
        }
    }

    /// Shows what the entries are now. `to` says where one is that was shown before.
    fn show(&mut self, to: impl Fn(u32) -> Option<u32>) {
        let at = self.cursor();
        let (entries, hidden) = (&self.entries, self.arrangement.hidden);
        let to = |entry| to(entry).filter(|&e| hidden || !entries.get(e as usize).hidden);
        self.selection = self.selection.moved(entries, to);
        let order = arranged(entries, self.arrangement, &self.filter);
        let shown = std::mem::replace(&mut self.order, order);
        if let Some(at) = at.filter(|_| self.selection.cursor.is_none()) {
            let mut above = shown[..at].iter().rev();
            self.selection.cursor = above.find_map(|&entry| to(entry));
            self.selection.gap = true;
        }
    }

    /// Shows the files with `filter` in their names, or those that fit it as a
    /// pattern. The selection goes, so that no file is selected that is not shown.
    pub fn filter(&mut self, filter: String) {
        self.selection.clear();
        self.order = arranged(&self.entries, self.arrangement, &filter);
        self.filter = filter;
    }

    /// Takes what is in the folder now, and nothing when it cannot be read any
    /// more. What was selected stays so, by its name. Returns where the
    /// entries went, or None when nothing changed.
    pub fn refresh(&mut self, folder: Result<Folder, String>) -> Option<Moves> {
        let (entries, now, gone) = match folder {
            Ok(folder) => (folder.entries, local_time(folder.now), None),
            Err(why) => (Listing::default(), self.now, Some(why)),
        };
        // Another day has other words for the dates.
        let same_day = format::day(now) == format::day(self.now);
        if gone == self.gone && entries == self.entries && same_day {
            return None;
        }
        self.now = now;
        let old = std::mem::replace(&mut self.entries, entries);
        let places = old.places_in(&self.entries);
        let moves = Moves { old, places };
        self.show(|entry| moves.to(entry));
        self.gone = gone;
        Some(moves)
    }

    /// The place of the cursor among the entries shown.
    pub fn cursor(&self) -> Option<usize> {
        self.selection.cursor.and_then(|entry| self.index_of(entry))
    }

    /// Where a step of the arrow keys starts. In a gap it is the file above for
    /// a step down and the one below for a step up, so that both reach the
    /// file next to the gap.
    pub fn start(&self, step: Step) -> Option<usize> {
        let back = matches!(step, Step::Left | Step::Up | Step::PageUp);
        if self.selection.gap && back {
            return Some(self.cursor().map_or(0, |above| above + 1));
        }
        self.cursor()
    }

    /// Where the entry stands among those shown.
    pub fn index_of(&self, entry: u32) -> Option<usize> {
        self.order.iter().position(|&e| e == entry)
    }
}

/// The entries to show, in their order.
fn arranged(entries: &Listing, arrangement: Arrangement, filter: &str) -> Vec<u32> {
    let Arrangement { sort, hidden } = arrangement;
    let mut order = entries.order(sort, filter);
    if let Some(pattern) = Pattern::new(filter) {
        // A name may have a real `*` or `?`, and is found by a part of it as well.
        let mut found = pattern.fits(entries);
        for entry in order {
            found[entry as usize] = true;
        }
        order = entries.order(sort, "");
        order.retain(|&entry| found[entry as usize]);
    }
    if !hidden {
        order.retain(|&entry| !entries.get(entry as usize).hidden);
    }
    order
}

/// Where entries went when their folder was listed again.
pub(crate) struct Moves {
    old: Listing,
    places: Vec<Option<u32>>,
}

impl Moves {
    pub fn to(&self, entry: u32) -> Option<u32> {
        self.places[entry as usize]
    }

    /// Where the entry is in the listing `now`, if its content did not change.
    pub fn to_same(&self, entry: u32, now: &Listing) -> Option<u32> {
        let old = self.old.get(entry as usize);
        self.to(entry).filter(|&to| now.get(to as usize) == old)
    }
}

/// A place in the history of a tab, as it was left.
struct Stop {
    path: String,
    offset: f32,
    /// The file the cursor was on, unless it went.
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
    /// The path of the last folder that was asked for.
    pub asked: String,
    /// Why the last folder did not open.
    pub trouble: Option<String>,
    /// The file to select in the folder that was asked for.
    pub picks: Option<String>,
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
        self.picks = None;
    }

    /// The path of the open folder, or of the one that was searched, or of the
    /// one that was asked for until one has come.
    pub fn path(&self) -> Option<&str> {
        let path = if self.open.is_here() {
            self.open.root()
        } else {
            &self.asked
        };
        (!path.is_empty()).then_some(path)
    }

    /// The path of the folder to put files into: the one it is on its way to,
    /// or else the open one, unless that is gone. Results are no such folder.
    pub fn target(&self) -> Option<&str> {
        if self.leaves() {
            return Some(&self.asked);
        }
        let there = self.open.is_here() && !self.open.is_results() && self.open.gone.is_none();
        there.then(|| self.open.path())
    }

    /// How the tab gets to the folder of this ticket, if it waits for it.
    pub fn waiting(&self, ticket: u32) -> Option<Travel> {
        self.waits
            .filter(|(t, _)| *t == ticket)
            .map(|(_, travel)| travel)
    }

    /// Whether it is on its way to another folder.
    pub fn leaves(&self) -> bool {
        self.waits.is_some_and(|(_, travel)| travel != Travel::Stay)
    }

    /// The files of the open folder changed.
    pub fn went_stale(&mut self) {
        self.stale = self.open.is_here() && !self.open.is_results();
    }

    /// The path to list again now. A tab asks for one listing at a time.
    pub fn again(&self) -> Option<&str> {
        (self.stale && self.waits.is_none()).then(|| self.open.path())
    }

    /// Takes the answer to a question that was asked to [`Travel::Stay`]. See [`Open::refresh`].
    pub fn refresh(&mut self, folder: Result<Folder, String>) -> Option<Moves> {
        self.waits = None;
        self.open.refresh(folder)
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
        arrangement: Arrangement,
        offset: f32,
    ) -> Option<Arrival> {
        let (_, travel) = self.waits.take()?;
        let picks = self.picks.take();
        let folder = match folder {
            Ok(folder) => folder,
            Err(why) => {
                self.trouble = Some(why);
                // The next step goes past it.
                match travel {
                    Travel::Back => drop(self.back.pop()),
                    Travel::Forward => drop(self.forward.pop()),
                    Travel::To | Travel::Stay => {}
                }
                return None;
            }
        };
        (self.trouble, self.stale) = (None, false);
        let mut open = Open::new(folder, arrangement);
        let stop = match travel {
            Travel::Back => self.back.pop(),
            Travel::Forward => self.forward.pop(),
            Travel::To | Travel::Stay => {
                // The same folder again is no step.
                if self.open.path() != open.path() {
                    self.forward.clear();
                }
                None
            }
        };
        let left = Some(&self.open)
            .filter(|left| left.is_here())
            .map(|left| Stop {
                cursor: left
                    .selection
                    .cursor
                    .filter(|_| !left.selection.gap)
                    .map(|i| left.entries.get(i as usize).name.into()),
                path: left.path().into(),
                offset,
            });
        // The way up selects the folder it came from.
        let came_from = left
            .as_ref()
            .filter(|_| travel == Travel::To)
            .and_then(|left| {
                let below = Path::new(&left.path).strip_prefix(open.path()).ok()?;
                Some(below.iter().next()?.to_str()?.to_string())
            });
        match travel {
            Travel::Back => self.forward.extend(left),
            Travel::Forward => self.back.extend(left),
            Travel::To | Travel::Stay => self
                .back
                .extend(left.filter(|left| left.path != open.path())),
        }
        let (offset, name) = stop.map_or((0., came_from), |stop| (stop.offset, stop.cursor));
        let entry = picks.or(name).and_then(|name| open.entries.position(&name));
        let cursor = entry.and_then(|entry| open.index_of(entry as u32));
        if let Some(cursor) = cursor {
            open.selection.only(&open.entries, open.order[cursor]);
        }
        self.open = open;
        Some(Arrival { offset, cursor })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use organza_files::{Entry, ListingBuilder, SortKey};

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
                hidden: name.starts_with('.'),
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
        let mut open = Open::new(folder(&["b", "c", "d"]), Arrangement::default());
        let all = open.order.clone();
        open.selection.range(&open.entries, &all[1..], 2, false);
        assert!(open.refresh(Ok(folder(&["b", "c", "d"]))).is_none());
        // `a` came, `b` changed and `c` went.
        let moves = open.refresh(Ok(folder(&["a", "b", "d"])));
        let moves = moves.expect("it changed");
        assert_eq!(
            (moves.to(0), moves.to_same(0, &open.entries)),
            (Some(1), None)
        );
        assert_eq!(
            (moves.to(1), moves.to_same(2, &open.entries)),
            (None, Some(2))
        );
        assert_eq!(open.selection.iter().collect::<Vec<_>>(), [2]);
        assert_eq!((open.selection.count(), open.selection.size()), (1, 2000));
        assert_eq!(open.selection.cursor, Some(2));
        assert!(open.refresh(Err("gone".into())).is_some());
        assert_eq!(open.gone.as_deref(), Some("gone"));
        assert_eq!(open.selection.count() + open.order.len(), 0);
        assert!(open.refresh(Ok(folder(&[]))).is_some() && open.gone.is_none());
    }

    #[test]
    fn a_pattern_also_finds_names_that_have_it_as_it_is_written() {
        let names = ["a.txt", "b*.txt.bak", "c?.md", "cd.md", ".e.txt", "f/"];
        let entries = listing(&names);
        let found = |arrangement, filter| {
            let order = arranged(&entries, arrangement, filter);
            let names = order.iter().map(|&i| entries.get(i as usize).name);
            names.collect::<Vec<_>>().join(" ")
        };
        let all = Arrangement {
            hidden: true,
            sort: Sort {
                key: SortKey::Size,
                descending: true,
            },
        };
        for (filter, right, with_hidden) in [
            ("*.txt", "a.txt b*.txt.bak", ".e.txt b*.txt.bak a.txt"),
            ("?.m", "c?.md", "c?.md"),
            ("c?.md", "c?.md cd.md", "cd.md c?.md"),
            (
                "*",
                "f a.txt b*.txt.bak c?.md cd.md",
                "f .e.txt cd.md c?.md b*.txt.bak a.txt",
            ),
            (".txt", "a.txt b*.txt.bak", ".e.txt b*.txt.bak a.txt"),
            (" ", "", ""),
        ] {
            assert_eq!(found(Arrangement::default(), filter), right, "{filter}");
            assert_eq!(found(all, filter), with_hidden, "{filter}");
        }
    }

    #[test]
    fn hidden_files_leave_the_selection_when_they_go_out_of_sight() {
        let shown = Arrangement {
            hidden: true,
            ..Arrangement::default()
        };
        let mut open = Open::new(folder(&[".a", ".b", "c"]), shown);
        let all = open.order.clone();
        assert_eq!(all, [0, 1, 2]);
        open.selection.range(&open.entries, &all, 1, false);
        open.arrange(Arrangement::default());
        assert_eq!(open.order, [2]);
        assert_eq!(open.selection.iter().collect::<Vec<_>>(), [2]);
        assert_eq!(open.start(Step::Down), None, "it was above the first file");
        open.arrange(shown);
        assert_eq!(open.order, all);
        assert_eq!(open.selection.count(), 1, "they do not come back selected");
    }

    #[test]
    fn a_selected_file_that_the_system_hides_by_now_is_not_selected() {
        let hidden = |hidden| {
            let mut found = ListingBuilder::default();
            for name in ["a", "b"] {
                found.push(Entry {
                    name,
                    hidden: hidden && name == "b",
                    ..Entry::default()
                });
            }
            Folder {
                entries: found.build(),
                ..folder(&[])
            }
        };
        let mut open = Open::new(hidden(false), Arrangement::default());
        open.selection.only(&open.entries, 1);
        assert!(open.refresh(Ok(hidden(true))).is_some());
        assert_eq!((open.selection.count(), &open.order[..]), (0, &[0][..]));
    }

    #[test]
    fn a_folder_without_a_change_is_shown_anew_only_on_another_day() {
        let at = |now| Folder {
            now,
            ..folder(&["a"])
        };
        let mut open = Open::new(at(0), Arrangement::default());
        assert!(open.refresh(Ok(at(60))).is_none());
        assert!(open.refresh(Ok(at(86_400))).is_some());
        assert!(open.refresh(Ok(at(86_460))).is_none());
    }

    #[test]
    fn a_tab_asks_again_once_for_what_changed_while_it_waited() {
        let mut tab = Tab::default();
        tab.went_stale();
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
        let shown = Arrangement::default();
        assert!(tab.arrive(Ok(there), shown, 0.).is_some());
        tab.went_stale();
        assert_eq!(tab.again(), Some("/a"));
        tab.waits_for(2, Travel::Stay);
        assert_eq!(tab.again(), None);
        tab.went_stale();
        assert!(tab.refresh(Ok(folder(&["b", "c"]))).is_some());
        assert_eq!(tab.again(), Some("/a"), "it changed again meanwhile");
        tab.waits_for(3, Travel::Stay);
        // The way to another folder overtakes the answer, and then fails.
        tab.waits_for(4, Travel::To);
        assert!(tab.arrive(Err("gone".into()), shown, 0.).is_none());
        assert_eq!(tab.again(), Some("/a"));
    }
}
