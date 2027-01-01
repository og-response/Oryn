//! An open folder, and the tab that shows it.

use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

use organza_files::{Entry, Listing, ListingBuilder, Sort, SortKey, local_time};

use crate::format;
use crate::git::{GitMark, GitState};
use crate::group::Groups;
use crate::location::{Location, NOWHERE};
use crate::mask::extension;
use crate::measures::Measures;
use crate::message::Step;
use crate::pattern::Pattern;
use crate::results::{FoundHit, Results};
use crate::search::Hit;
use crate::selection::Selection;
use crate::sizes::Sizes;
use crate::utility::JobRequest;
use crate::work::Selected;

/// A folder on the way to the open one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: Location,
}

/// A folder the host has listed.
pub struct Folder {
    /// The folders from the outermost to this one, which is the last.
    pub trail: Vec<Crumb>,
    pub entries: Listing,
    /// Where the folder is that each entry is in, or none when all are in this one.
    pub parents: Vec<Arc<Location>>,
    /// The time of the listing, in seconds since 1970 in UTC. The words
    /// "Today" and "Yesterday" go by it.
    pub now: i64,
    pub archive: Option<String>,
    /// How many files are there besides, with names that nothing can be done with.
    /// Only a server has such.
    pub left_out: usize,
}

impl Folder {
    /// One listing of files from many folders of this computer, each a path with
    /// what to list of it.
    pub fn of_many(trail: Vec<Crumb>, folders: Vec<(String, Listing)>, now: i64) -> Folder {
        let mut found = ListingBuilder::default();
        // Files with one name stay in the order in which they come, and so do folders.
        let mut parents: HashMap<&str, [VecDeque<Arc<Location>>; 2]> = HashMap::new();
        for (path, listing) in &folders {
            let path = Arc::new(Location::from(&path[..]));
            for entry in listing.iter() {
                found.push(entry);
                let same = parents.entry(entry.name).or_default();
                same[usize::from(entry.folder)].push_back(path.clone());
            }
        }
        let entries = found.build();
        let parents = entries.iter().map(|entry| {
            let same = parents.get_mut(entry.name);
            let first = same.and_then(|same| same[usize::from(entry.folder)].pop_front());
            first.unwrap_or_default()
        });
        let parents = parents.collect();
        Folder {
            trail,
            entries,
            parents,
            now,
            archive: None,
            left_out: 0,
        }
    }
}

/// A folder to list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    At(Location),
    /// The folder with this name in the folder at `parent`.
    Inside {
        parent: Location,
        name: String,
    },
}

impl Place {
    pub(crate) fn location(&self) -> Location {
        match self {
            Place::At(location) => location.clone(),
            Place::Inside { parent, name } => parent.join(name),
        }
    }
}

/// Which files of a folder are shown, and in what order.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Arrangement {
    pub sort: Sort,
    /// Whether those that the system hides are shown.
    pub hidden: bool,
    pub mixed: bool,
}

/// A folder in a tab, with what is shown and selected of it. The default is
/// what a tab holds before its first folder has come.
///
/// The results of a search stand in a tab as a folder does, and so do the files
/// with a tag. They are not in one folder, so what needs that of a file asks
/// [`Open::parent`]. For results [`Open::path`] leads nowhere. A tab holds either
/// results or folders as long as it is there.
#[derive(Default)]
pub(crate) struct Open {
    /// The way to the folder, or to the one that was searched.
    pub trail: Vec<Crumb>,
    /// The search that found the files, unless it is a folder.
    pub results: Option<Results>,
    pub entries: Listing,
    /// Whether results came while they were out of sight.
    pub grew: bool,
    /// The folder of each entry, or none when all are in this one.
    parents: Vec<Arc<Location>>,
    /// The time of the listing on the user's clock.
    pub now: i64,
    /// As in [`Folder`].
    pub left_out: usize,
    /// Why the folder can not be read any more, when it changed and cannot.
    pub gone: Option<String>,
    pub archive: Option<String>,
    /// The entries shown, in their order.
    pub order: Vec<u32>,
    pub selection: Selection,
    pub filter: String,
    pub groups: Groups,
    /// How far it was scrolled when its tab went behind another.
    pub offset: f32,
    arrangement: Arrangement,
    ranks: OnceCell<Vec<u32>>,
    pub sizes: Sizes,
    pub measures: Measures,
    pub git: Option<Rc<GitState>>,
}

impl Open {
    pub fn new(folder: Folder, arrangement: Arrangement) -> Open {
        let mut open = Open {
            trail: folder.trail,
            results: None,
            grew: false,
            entries: folder.entries,
            parents: folder.parents,
            now: local_time(folder.now),
            left_out: folder.left_out,
            gone: None,
            archive: folder.archive,
            order: Vec::new(),
            selection: Selection::default(),
            filter: String::new(),
            groups: Groups::default(),
            offset: 0.,
            arrangement,
            ranks: OnceCell::new(),
            sizes: Sizes::default(),
            measures: Measures::default(),
            git: None,
        };
        open.order = open.ordered("");
        open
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

    pub fn unread(crumb: Crumb, why: String) -> Open {
        Open {
            trail: vec![crumb],
            gone: Some(why),
            ..Open::default()
        }
    }

    pub fn rest(&mut self) {
        self.selection.clear();
        if !self.filter.is_empty() || !self.groups.is_empty() {
            self.groups = Groups::default();
            self.filter(String::new());
        }
    }

    pub fn rest_on(&mut self, name: &str) -> Option<usize> {
        self.rest();
        let entry = self.find(&Place::Inside {
            parent: self.path().clone(),
            name: name.into(),
        })?;
        let index = self.index_of(entry)?;
        self.selection.only(&self.entries, entry);
        Some(index)
    }

    /// Whether a folder has come.
    pub fn is_here(&self) -> bool {
        !self.trail.is_empty()
    }

    pub fn is_results(&self) -> bool {
        self.results.is_some()
    }

    /// Whether it lists the files of a folder, and not results or all that have
    /// a tag.
    pub fn is_folder(&self) -> bool {
        !self.is_results() && self.path().tag().is_none()
    }

    pub fn takes_files(&self) -> bool {
        self.is_folder() && !self.is_far() && self.archive.is_none()
    }

    /// Where the open folder is. Results have no such place, so that nothing is done
    /// to files of the same names in the folder that was searched.
    pub fn path(&self) -> &Location {
        if self.is_results() {
            &NOWHERE
        } else {
            self.root()
        }
    }

    /// Where the open folder is, or the one that was searched.
    pub fn root(&self) -> &Location {
        self.trail.last().map_or(&NOWHERE, |c| &c.path)
    }

    /// Whether it is a folder on a server, where files are only looked at so far.
    pub fn is_far(&self) -> bool {
        self.root().here().is_none()
    }

    /// Where the folder is that the entry is in.
    pub fn parent(&self, entry: u32) -> &Location {
        match &self.results {
            Some(results) => results.parent(entry),
            None => {
                let own = self.parents.get(entry as usize);
                own.map_or(self.path(), |path| path)
            }
        }
    }

    pub fn git_mark(&self, entry: u32) -> Option<GitMark> {
        let git = self.git.as_ref()?;
        git.mark(self.entries.get(entry as usize).name)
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

    /// Where the entry is, in words: its folder, for a result the way to it, and
    /// for a file with a tag its path.
    pub fn place(&self, entry: u32) -> String {
        let label = self.folder_label();
        match &self.results {
            Some(results) => results.place(entry, self.root(), label),
            None if self.is_folder() => label.into(),
            None => self.parent(entry).to_string(),
        }
    }

    /// Whether `folder` is this one, or has some of the entries.
    pub fn is_of(&self, folder: &Location) -> bool {
        self.path() == folder || self.parents.iter().any(|parent| **parent == *folder)
    }

    /// The entry by its folder and its name.
    pub fn place_of(&self, entry: u32) -> Place {
        Place::Inside {
            parent: self.parent(entry).clone(),
            name: self.entries.get(entry as usize).name.into(),
        }
    }

    /// The entry at this place.
    pub fn find(&self, place: &Place) -> Option<u32> {
        let Place::Inside { parent, name } = place else {
            return None;
        };
        let named = |&entry: &u32| self.entries.get(entry as usize).name == name;
        let mut entries = 0..self.entries.len() as u32;
        entries.find(|entry| named(entry) && self.parent(*entry) == parent)
    }

    /// The selected entries in the order on the screen.
    pub fn chosen(&self) -> impl Iterator<Item = u32> + '_ {
        let shown = self.order.iter().copied();
        shown.filter(|&entry| self.selection.contains(entry))
    }

    /// Whether all selected entries are among these files.
    pub fn chosen_are_of(&self, files: &[Place]) -> bool {
        let of = |entry: u32| (self.parent(entry), self.entries.get(entry as usize).name);
        let known = files.iter().filter_map(|place| match place {
            Place::Inside { parent, name } => Some((parent, &name[..])),
            Place::At(_) => None,
        });
        // Most often they are the same ones in the same order.
        self.chosen().map(of).eq(known.clone()) || {
            let known: HashSet<_> = known.collect();
            self.chosen().all(|entry| known.contains(&of(entry)))
        }
    }

    pub fn selected(&self) -> Selected {
        self.files(self.chosen())
    }

    pub fn add(&mut self, hits: Vec<Hit>) -> Option<Moves> {
        let now = self.results.as_mut()?.add(hits);
        Some(self.take(now))
    }

    pub fn looked(&mut self, found: Vec<FoundHit>) -> Option<Moves> {
        let now = self.results.as_mut()?.looked(found)?;
        Some(self.take(now))
    }

    fn take(&mut self, (entries, places): (Listing, Vec<Option<u32>>)) -> Moves {
        let old = std::mem::replace(&mut self.entries, entries);
        self.ranks.take();
        let moves = Moves { old, places };
        self.measures.carry(&moves, &self.entries);
        self.show(|entry| moves.to(entry));
        moves
    }

    /// These entries, as files to do something with. Those of several folders have
    /// their paths on this computer for names, so there are none for files on a server.
    pub fn files(&self, entries: impl Iterator<Item = u32>) -> Selected {
        let entries: Vec<u32> = entries.collect();
        let folder = entries.first().map_or(self.path(), |&e| self.parent(e));
        let of_one = self.parents.is_empty() && !self.is_results();
        let one = of_one || entries.iter().all(|&e| self.parent(e) == folder);
        let name = |entry: u32| match one {
            true => Some(self.entries.get(entry as usize).name.into()),
            false => self.place_of(entry).location().here().map(String::from),
        };
        let names: Option<Vec<String>> = entries.into_iter().map(name).collect();
        Selected {
            folder: if one { folder.clone() } else { NOWHERE.clone() },
            names: names.unwrap_or_default(),
        }
    }

    /// Shows the files in this way. What goes out of sight is not selected any more.
    pub fn arrange(&mut self, arrangement: Arrangement) -> bool {
        // The user has said for the search whether it finds hidden files.
        let arrangement = Arrangement {
            hidden: arrangement.hidden || self.is_results(),
            ..arrangement
        };
        let other = self.arrangement != arrangement;
        if other {
            self.arrangement = arrangement;
            self.sizes.look_again();
            self.show(Some);
        }
        other
    }

    pub fn arrange_again(&mut self) {
        self.show(Some);
    }

    pub fn begin_count(&mut self, ticket: &mut u32, always: bool) -> Option<JobRequest> {
        let folder = self.root().local()?;
        let entries = (&folder, &self.entries, self.arrangement.hidden);
        self.sizes.begin(ticket, always, entries)
    }

    pub fn size(&self, entry: u32) -> String {
        let file = self.entries.get(entry as usize);
        match file.folder {
            true => self.sizes.words(entry),
            false => format::size(file.size),
        }
    }

    pub fn selected_size(&self) -> u64 {
        let folders = self.selection.iter();
        let folders = folders.take_while(|&entry| (entry as usize) < self.entries.folders());
        self.selection.size() + folders.map(|entry| self.sizes.bytes(entry)).sum::<u64>()
    }

    fn ordered(&self, filter: &str) -> Vec<u32> {
        let mut order = arranged(&self.entries, self.arrangement, filter);
        if !self.groups.is_empty() {
            order.retain(|&entry| {
                let file = self.entries.get(entry as usize);
                self.groups.fit(file.name, file.folder)
            });
        }
        match self.arrangement.mixed {
            true => self.mix(&mut order),
            false => self.sizes.arrange(&mut order, self.arrangement.sort),
        }
        order
    }

    fn mix(&self, order: &mut [u32]) {
        let ranks = self.ranks.get_or_init(|| ranks(&self.entries));
        let Sort { key, descending } = self.arrangement.sort;
        order.sort_unstable_by_key(|&entry| ranks[entry as usize]);
        match key {
            SortKey::Name if descending => order.reverse(),
            SortKey::Name => {}
            SortKey::Modified => {
                sort_by(order, descending, |entry| {
                    self.entries.get(entry as usize).modified
                });
            }
            SortKey::Size => sort_by(order, descending, |entry| {
                let file = self.entries.get(entry as usize);
                match file.folder {
                    true => self.sizes.bytes(entry),
                    false => file.size,
                }
            }),
        }
    }

    /// Shows what the entries are now. `to` says where one is that was shown before.
    fn show(&mut self, to: impl Fn(u32) -> Option<u32>) {
        let at = self.cursor();
        let (entries, hidden) = (&self.entries, self.arrangement.hidden);
        let to = |entry| to(entry).filter(|&e| hidden || !entries.get(e as usize).hidden);
        self.selection = self.selection.moved(entries, to);
        let order = self.ordered(&self.filter);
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
        self.order = self.ordered(&filter);
        self.filter = filter;
    }

    pub fn leave_only(&mut self, groups: Groups) -> bool {
        let other = self.groups != groups;
        if other {
            self.groups = groups;
            self.filter(self.filter.clone());
        }
        other
    }

    /// Takes what is in the folder now, and nothing when it cannot be read any
    /// more. What was selected stays so, by its name. Returns where the
    /// entries went, or None when nothing changed.
    pub fn refresh(&mut self, folder: Result<Folder, String>) -> Option<Moves> {
        let (entries, parents, now, left_out, gone) = match folder {
            Ok(folder) => {
                let now = local_time(folder.now);
                self.archive = folder.archive;
                (folder.entries, folder.parents, now, folder.left_out, None)
            }
            Err(why) => (Listing::default(), Vec::new(), self.now, 0, Some(why)),
        };
        self.left_out = left_out;
        // Another day has other words for the dates.
        let same_day = format::day(now) == format::day(self.now);
        let same = entries == self.entries && parents == self.parents;
        if gone == self.gone && same && same_day {
            return None;
        }
        self.now = now;
        let old = std::mem::replace(&mut self.entries, entries);
        self.ranks.take();
        let old_parents = std::mem::replace(&mut self.parents, parents);
        let places = if old_parents.is_empty() {
            old.places_in(&self.entries)
        } else {
            places_in(&self.entries, &self.parents, &old, &old_parents)
        };
        let moves = Moves { old, places };
        self.sizes.carry(&moves, &self.entries);
        self.measures.carry(&moves, &self.entries);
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

    pub fn current(&self) -> Option<u32> {
        let cursor = self.selection.cursor.filter(|_| !self.selection.gap);
        cursor.or_else(|| self.selection.single())
    }

    pub fn fitting(&self, mask: &str) -> Vec<u32> {
        if mask.is_empty() {
            return Vec::new();
        }
        let mut fits = vec![false; self.entries.len()];
        for entry in self.ordered(mask) {
            fits[entry as usize] = true;
        }
        let shown = self.order.iter().copied();
        shown.filter(|&entry| fits[entry as usize]).collect()
    }

    pub fn same_extension(&self) -> Vec<u32> {
        let own = |entry: u32| {
            let file = self.entries.get(entry as usize);
            extension(file.name).filter(|_| !file.folder)
        };
        let Some(wanted) = self.current().and_then(own).map(str::to_lowercase) else {
            return Vec::new();
        };
        let same = |entry: &u32| own(*entry).is_some_and(|own| own.to_lowercase() == wanted);
        self.order.iter().copied().filter(same).collect()
    }

    /// Where the entry stands among those shown.
    pub fn index_of(&self, entry: u32) -> Option<usize> {
        self.order.iter().position(|&e| e == entry)
    }
}

/// The entries to show, in their order.
fn arranged(entries: &Listing, arrangement: Arrangement, filter: &str) -> Vec<u32> {
    let Arrangement { sort, hidden, .. } = arrangement;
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

fn sort_by<K: Ord>(order: &mut [u32], descending: bool, key: impl Fn(u32) -> K) {
    match descending {
        true => order.sort_by_key(|&entry| Reverse(key(entry))),
        false => order.sort_by_key(|&entry| key(entry)),
    }
}

fn ranks(entries: &Listing) -> Vec<u32> {
    let mut all = ListingBuilder::default();
    for (size, entry) in (0..).zip(entries.iter()) {
        all.push(Entry {
            folder: false,
            size,
            ..entry
        });
    }
    let mut ranks = vec![0; entries.len()];
    for (rank, entry) in (0..).zip(all.build().iter()) {
        ranks[entry.size as usize] = rank;
    }
    ranks
}

/// Where each of the `old` entries is now, when they are of many folders: a name
/// may stand for several.
fn places_in(
    now: &Listing,
    parents: &[Arc<Location>],
    old: &Listing,
    old_parents: &[Arc<Location>],
) -> Vec<Option<u32>> {
    let now = now.iter().zip(parents).zip(0..);
    let now: HashMap<_, u32> = now
        .map(|((entry, parent), i)| ((entry.folder, entry.name, parent), i))
        .collect();
    let old = old.iter().zip(old_parents);
    old.map(|(entry, parent)| now.get(&(entry.folder, entry.name, parent)).copied())
        .collect()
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
    path: Location,
    offset: f32,
    /// The file the cursor was on, unless it went.
    cursor: Option<Place>,
}

impl Stop {
    fn at(path: Location) -> Stop {
        Stop {
            path,
            offset: 0.,
            cursor: None,
        }
    }

    fn of(open: &Open, offset: f32) -> Stop {
        let cursor = open.selection.cursor.filter(|_| !open.selection.gap);
        Stop {
            cursor: cursor.map(|entry| open.place_of(entry)),
            path: open.path().clone(),
            offset,
        }
    }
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

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Seek {
    Closed,
    Above(String),
}

#[derive(Default)]
pub(crate) struct Tab {
    pub open: Open,
    /// Where the last folder is that was asked for.
    pub asked: Location,
    /// Why the last folder did not open.
    pub trouble: Option<String>,
    /// The file to select in the folder that was asked for.
    pub picks: Option<String>,
    pub seek: Option<Seek>,
    pub pin: Option<String>,
    pub skips: usize,
    pub follows: bool,
    back: Vec<Stop>,
    forward: Vec<Stop>,
    /// The listing the tab waits for.
    waits: Option<(u32, Travel)>,
    /// Whether the folder changed since its listing was asked for.
    stale: bool,
    /// Whether it is only there for an address that may lead nowhere.
    pub tries: bool,
}

/// What to show of a folder that has just opened.
pub(crate) struct Arrival {
    pub offset: f32,
    pub cursor: Option<usize>,
    pub left: Option<(Open, bool)>,
}

impl Tab {
    pub fn asleep(home: String) -> Tab {
        Tab {
            forward: vec![Stop::at(home.as_str().into())],
            pin: Some(home),
            ..Tab::default()
        }
    }

    pub fn sleeps_at(&self) -> Option<&Location> {
        let still = self.waits.is_none() && self.trouble.is_none() && !self.open.is_here();
        let stop = self.forward.last().filter(|_| still)?;
        Some(&stop.path)
    }

    pub fn close(mut self) -> Option<Tab> {
        if self.open.is_here() {
            self.forward.push(Stop::of(&self.open, self.open.offset));
        } else if !self.asked.is_nowhere() {
            let ends_there = |stop: &Stop| stop.path == self.asked;
            if !self.forward.last().is_some_and(ends_there) {
                self.forward.push(Stop::at(self.asked));
            }
        } else if self.forward.is_empty() {
            return None;
        }
        Some(Tab {
            back: self.back,
            forward: self.forward,
            ..Tab::default()
        })
    }

    pub fn skip_back(&mut self, path: &Location) {
        self.back.pop_if(|stop| stop.path == *path);
    }

    pub fn shift(&mut self, open: Open, stale: bool, offset: f32) -> (Open, bool) {
        let listed = matches!(self.waits.take(), Some((_, Travel::Stay)));
        let was_stale = std::mem::replace(&mut self.stale, stale) || listed;
        (self.trouble, self.picks) = (None, None);
        self.asked = open.path().clone();
        self.back.push(Stop::of(&self.open, offset));
        self.forward.clear();
        (std::mem::replace(&mut self.open, open), was_stale)
    }

    pub fn waits_for(&mut self, ticket: u32, travel: Travel) {
        // The answer to a question that is overtaken does not come to the tab.
        self.stale =
            travel != Travel::Stay && (self.stale || matches!(self.waits, Some((_, Travel::Stay))));
        self.waits = Some((ticket, travel));
        (self.picks, self.seek) = (None, None);
        (self.skips, self.follows) = (0, false);
    }

    /// Where the open folder is, or the one that was searched, or the one that was
    /// asked for until one has come.
    pub fn path(&self) -> Option<&Location> {
        let path = if self.open.is_here() {
            self.open.root()
        } else {
            &self.asked
        };
        (!path.is_nowhere()).then_some(path)
    }

    pub fn listed(&self) -> Option<&str> {
        let open = Some(&self.open).filter(|open| open.is_here() && !open.is_results());
        open.and_then(|open| open.path().here())
    }

    /// The folder to put files into: the one it is on its way to, or else the open
    /// one, unless that is gone. Results and the files with a tag are no such folder.
    pub fn target(&self) -> Option<&Location> {
        if self.leaves() {
            return Some(&self.asked).filter(|path| path.tag().is_none());
        }
        let there = self.open.is_here() && self.open.takes_files() && self.open.gone.is_none();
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

    /// The folder on a server that it waits for.
    pub fn calls(&self) -> Option<&Location> {
        let far = self.waits.is_some() && self.asked.here().is_none();
        far.then_some(&self.asked)
    }

    /// The listing that it waits for.
    pub fn ticket(&self) -> Option<u32> {
        self.waits.map(|(ticket, _)| ticket)
    }

    /// Waits no more, and stays as it is. A folder of this computer that changed
    /// meanwhile is still to be listed again.
    pub fn give_up(&mut self) {
        (self.waits, self.picks) = (None, None);
        self.stale &= !self.open.is_far();
    }

    /// The files of the open folder changed.
    pub fn went_stale(&mut self) {
        self.stale = self.open.is_here() && !self.open.is_results();
    }

    pub fn tag_renamed(&mut self, from: &str, to: &str) {
        let (from, path) = (Location::of_tag(from), Location::of_tag(to));
        if *self.open.path() == from {
            let label = to.into();
            self.open.trail = vec![Crumb {
                label,
                path: path.clone(),
            }];
            self.went_stale();
        }
        let stops = self.back.iter_mut().chain(&mut self.forward);
        let paths = stops.map(|stop| &mut stop.path).chain([&mut self.asked]);
        for old in paths.filter(|old| **old == from) {
            old.clone_from(&path);
        }
    }

    /// The path to list again now. A tab asks for one listing at a time.
    pub fn again(&self) -> Option<&Location> {
        (self.stale && self.waits.is_none()).then(|| self.open.path())
    }

    /// Takes the answer to a question that was asked to [`Travel::Stay`]. See [`Open::refresh`].
    pub fn refresh(&mut self, folder: Result<Folder, String>) -> Option<Moves> {
        self.waits = None;
        self.open.refresh(folder)
    }

    /// Where Back or Forward leads.
    pub fn next(&self, travel: Travel) -> Option<Place> {
        let path = self.steps(travel).next()?;
        Some(Place::At(path.clone()))
    }

    pub fn steps(&self, travel: Travel) -> impl Iterator<Item = &Location> {
        let stops = match travel {
            Travel::Back => &self.back[..],
            Travel::Forward => &self.forward[..],
            Travel::To | Travel::Stay => &[],
        };
        stops.iter().rev().map(|stop| &stop.path)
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
        let skips = std::mem::take(&mut self.skips);
        let folder = match folder {
            Ok(folder) => folder,
            Err(why) => {
                self.trouble = Some(why);
                // The next step goes past it.
                match travel {
                    Travel::Back => drop(self.back.remove(self.back.len() - 1 - skips)),
                    Travel::Forward => drop(self.forward.remove(self.forward.len() - 1 - skips)),
                    Travel::To | Travel::Stay => {}
                }
                return None;
            }
        };
        self.trouble = None;
        let was_stale = std::mem::take(&mut self.stale);
        let mut open = Open::new(folder, arrangement);
        let mut passed = Vec::new();
        let stop = match travel {
            Travel::Back => {
                passed = self.back.split_off(self.back.len() - skips);
                self.back.pop()
            }
            Travel::Forward => {
                passed = self.forward.split_off(self.forward.len() - skips);
                self.forward.pop()
            }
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
            .map(|left| Stop::of(left, offset));
        let here = |name: String| Place::Inside {
            parent: open.path().clone(),
            name,
        };
        // The way up selects the folder it came from.
        let came_from = left
            .as_ref()
            .filter(|_| travel == Travel::To)
            .and_then(|left| open.path().toward(&left.path))
            .map(here);
        let passed = passed.into_iter().rev();
        match travel {
            Travel::Back => self.forward.extend(left.into_iter().chain(passed)),
            Travel::Forward => self.back.extend(left.into_iter().chain(passed)),
            Travel::To | Travel::Stay => self
                .back
                .extend(left.filter(|left| left.path != *open.path())),
        }
        let (offset, file) = stop.map_or((0., came_from), |stop| (stop.offset, stop.cursor));
        let entry = picks.map(here).or(file).and_then(|file| open.find(&file));
        let cursor = entry.and_then(|entry| open.index_of(entry));
        if let Some(cursor) = cursor {
            open.selection.only(&open.entries, open.order[cursor]);
        }
        let left = std::mem::replace(&mut self.open, open);
        Some(Arrival {
            offset,
            cursor,
            left: Some((left, was_stale)),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use organza_files::{Entry, ListingBuilder, SortKey};

    use super::*;
    use crate::location::tests::far;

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
            parents: Vec::new(),
            now: 0,
            archive: None,
            left_out: 0,
        }
    }

    /// The files of many folders, each a path with the names in it.
    fn many(folders: &[(&str, &[&str])]) -> Folder {
        let trail = vec![Crumb {
            label: "Many".into(),
            path: "many".into(),
        }];
        let folders = folders.iter();
        let folders = folders.map(|(path, names)| (path.to_string(), listing(names)));
        Folder::of_many(trail, folders.collect(), 0)
    }

    fn inside(parent: &str, name: &str) -> Place {
        Place::Inside {
            parent: parent.into(),
            name: name.into(),
        }
    }

    #[test]
    fn folders_stand_among_the_files_in_every_sort() {
        let sorted = |key, descending| Arrangement {
            sort: Sort { key, descending },
            hidden: true,
            mixed: true,
        };
        let names = |open: &Open| {
            let name = |&entry: &u32| open.entries.get(entry as usize).name.to_string();
            open.order.iter().map(name).collect::<Vec<_>>().join(" ")
        };
        let list = ["c", "b10/", "b9", "a/"];
        let mut open = Open::new(folder(&list), sorted(SortKey::Name, false));
        for (key, descending, right) in [
            (SortKey::Name, false, "a b9 b10 c"),
            (SortKey::Name, true, "c b10 b9 a"),
            (SortKey::Modified, false, "c b10 b9 a"),
            (SortKey::Modified, true, "a b9 b10 c"),
            (SortKey::Size, false, "a b10 c b9"),
            (SortKey::Size, true, "b9 a b10 c"),
        ] {
            open.arrange(sorted(key, descending));
            assert_eq!(names(&open), right, "{key:?} {descending}");
        }
        open.arrange(sorted(SortKey::Name, false));
        open.refresh(Ok(folder(&["c", "b10/", "b9", "a/", "b"])));
        assert_eq!(names(&open), "a b b9 b10 c");
        open.filter("b".into());
        assert_eq!(names(&open), "b b9 b10");
    }

    #[test]
    fn files_of_many_folders_know_where_they_are() {
        let folders: [(&str, &[&str]); 3] = [
            ("/b", &["x", "z"]),
            ("/a", &["y", "x", "sub/"]),
            ("/c", &["x/"]),
        ];
        let open = Open::new(many(&folders), Arrangement::default());
        let all: Vec<_> = open
            .order
            .iter()
            .map(|&entry| open.place_of(entry))
            .collect();
        let right = [
            inside("/a", "sub"),
            inside("/c", "x"),
            inside("/b", "x"),
            inside("/a", "x"),
            inside("/a", "y"),
            inside("/b", "z"),
        ];
        assert_eq!(all, right);
        for (entry, place) in (0..).zip(&right) {
            assert_eq!(open.find(place), Some(entry));
        }
        assert_eq!(open.find(&inside("/c", "z")), None);
        let is_of = |path: &str| open.is_of(&path.into());
        assert!(is_of("many") && is_of("/c") && !is_of("/d"));
        assert!(!open.is_of(&far("/c")));
        assert_eq!(open.find(&Place::At("/c/x".into())), None);
        let there = Place::Inside {
            parent: far("/c"),
            name: "x".into(),
        };
        assert_eq!(open.find(&there), None);

        let files = open.files([0, 3].into_iter());
        assert_eq!(files.folder, "/a".into());
        assert_eq!(files.words(), "2 items");
        let both = [2, 3].map(|file: usize| right[file].location().local().expect("a path"));
        assert_eq!(open.files([2, 3].into_iter()).paths(), Some(both.into()));
    }

    #[test]
    fn a_file_stays_selected_beside_one_of_the_same_name_that_goes() {
        let mut open = Open::new(
            many(&[("/a", &["x"]), ("/b", &["x", "y"])]),
            Arrangement::default(),
        );
        open.selection.only(&open.entries, 1);
        assert_eq!(open.place_of(1), inside("/b", "x"));
        let same = many(&[("/a", &["x"]), ("/b", &["x", "y"])]);
        assert!(open.refresh(Ok(same)).is_none());
        let moves = open.refresh(Ok(many(&[("/b", &["x", "y"])])));
        assert_eq!(
            moves.map(|moves| moves.places),
            Some(vec![None, Some(0), Some(1)])
        );
        let file = inside("/b", "x").location().local().expect("a path");
        assert_eq!(open.selected().paths(), Some(vec![file]));
        // Another file of this name is not the selected one.
        assert!(open.refresh(Ok(many(&[("/c", &["x", "y"])]))).is_some());
        assert_eq!(open.selection.count(), 0);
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
            mixed: false,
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
        assert_eq!(tab.again(), Some(&"/a".into()));
        tab.waits_for(2, Travel::Stay);
        assert_eq!(tab.again(), None);
        tab.went_stale();
        assert!(tab.refresh(Ok(folder(&["b", "c"]))).is_some());
        assert_eq!(
            tab.again(),
            Some(&"/a".into()),
            "it changed again meanwhile"
        );
        tab.waits_for(3, Travel::Stay);
        // The way to another folder overtakes the answer, and then fails.
        tab.waits_for(4, Travel::To);
        assert!(tab.arrive(Err("gone".into()), shown, 0.).is_none());
        assert_eq!(tab.again(), Some(&"/a".into()));
    }
}
