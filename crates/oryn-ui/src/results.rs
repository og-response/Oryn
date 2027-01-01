use std::collections::{HashMap, VecDeque};
use std::path::{MAIN_SEPARATOR, Path};

use organza_files::{Entry, Listing, ListingBuilder};
use oryn_words::tr;

use crate::location::Location;
use crate::search::{Hit, Search, Searched};
use crate::work::Went;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Searching,
    Stopped,
    Failed,
    Done(Searched),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundHit {
    pub hit: Hit,
    pub there: bool,
    pub thrown: bool,
}

impl FoundHit {
    pub fn new(hit: Hit) -> FoundHit {
        FoundHit {
            hit,
            there: true,
            thrown: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookAgain {
    pub ticket: u32,
    pub folder: Location,
    pub here: bool,
    pub found: Vec<FoundHit>,
    pub went: Vec<Went>,
}

pub(crate) struct Results {
    pub ticket: u32,
    pub search: Search,
    pub label: String,
    pub state: State,
    found: Vec<FoundHit>,
    rows: Vec<u32>,
    went: Vec<Went>,
    wants: bool,
    looks: bool,
    again: bool,
}

impl Results {
    pub fn new(ticket: u32, search: Search) -> Results {
        Results {
            ticket,
            label: search.label(),
            search,
            state: State::Searching,
            found: Vec::new(),
            rows: Vec::new(),
            went: Vec::new(),
            wants: false,
            looks: false,
            again: false,
        }
    }

    pub fn is_searching(&self) -> bool {
        self.state == State::Searching
    }

    pub fn stop(&mut self) {
        if self.is_searching() {
            self.end(State::Stopped);
        }
    }

    pub fn end(&mut self, state: State) {
        self.state = state;
        if std::mem::take(&mut self.again) {
            self.look_again();
        }
    }

    pub fn parent(&self, entry: u32) -> &Location {
        &self.found[self.rows[entry as usize] as usize].hit.parent
    }

    pub fn place(&self, entry: u32, root: &Location, label: &str) -> String {
        let parent = self.parent(entry);
        let paths = parent.here().zip(root.here());
        let below = paths.and_then(|(path, root)| Path::new(path).strip_prefix(root).ok());
        match below {
            Some(below) if below.as_os_str().is_empty() => label.into(),
            Some(below) => format!("{label}{MAIN_SEPARATOR}{}", below.display()),
            None => parent.to_string(),
        }
    }

    pub fn add(&mut self, hits: Vec<Hit>) -> (Listing, Vec<Option<u32>>) {
        self.found.extend(hits.into_iter().map(FoundHit::new));
        self.build()
    }

    pub fn follow(&mut self, went: &[Went]) {
        self.went.extend_from_slice(went);
        self.look_again();
    }

    pub fn look_again(&mut self) {
        self.wants |= !self.found.is_empty();
    }

    pub fn next_look(&mut self) -> Option<LookAgain> {
        if self.looks || !std::mem::take(&mut self.wants) {
            return None;
        }
        self.looks = true;
        self.again |= self.is_searching() && !self.went.is_empty();
        Some(LookAgain {
            ticket: self.ticket,
            folder: self.search.folder.clone(),
            here: self.search.here,
            found: self.found.clone(),
            went: std::mem::take(&mut self.went),
        })
    }

    pub fn looked(&mut self, now: Vec<FoundHit>) -> Option<(Listing, Vec<Option<u32>>)> {
        self.looks = false;
        let before = self.found.get_mut(..now.len())?;
        if *before == now[..] {
            return None;
        }
        before.clone_from_slice(&now);
        Some(self.build())
    }

    fn build(&mut self) -> (Listing, Vec<Option<u32>>) {
        let mut listed = ListingBuilder::default();
        let mut alike: HashMap<(bool, &str), VecDeque<u32>> = HashMap::new();
        let there = self.found.iter().enumerate();
        for (index, FoundHit { hit, .. }) in there.filter(|(_, found)| found.there) {
            listed.push(Entry {
                name: &hit.name,
                folder: hit.folder,
                link: hit.link,
                hidden: hit.hidden,
                size: hit.size,
                modified: hit.modified,
            });
            let alike = alike.entry((hit.folder, &hit.name)).or_default();
            alike.push_back(index as u32);
        }
        let entries = listed.build();
        let mut rows = Vec::with_capacity(entries.len());
        for entry in entries.iter() {
            let alike = alike.get_mut(&(entry.folder, entry.name));
            rows.extend(alike.and_then(VecDeque::pop_front));
        }
        assert_eq!(rows.len(), entries.len(), "every entry is a result");
        let mut entry_of = vec![None; self.found.len()];
        for (entry, &hit) in rows.iter().enumerate() {
            entry_of[hit as usize] = Some(entry as u32);
        }
        let before = std::mem::replace(&mut self.rows, rows);
        let moves = before.iter().map(|&hit| entry_of[hit as usize]);
        (entries, moves.collect())
    }

    pub fn says(&self, words: &str) -> String {
        match self.state {
            State::Searching => tr!("Searching… {words}", words = words),
            State::Stopped => tr!("Stopped early. {words}", words = words),
            State::Failed => tr!("The search failed. {words}", words = words),
            State::Done(Searched { gone: true, .. }) => {
                tr!("The folder of this search cannot be opened").into()
            }
            State::Done(Searched { more, unread, .. }) => {
                let more = more.then(|| tr!("Too many to show them all").to_string());
                let unread = (unread > 0).then(|| {
                    tr!(
                        "{count} item could not be read",
                        "{count} items could not be read",
                        count = unread,
                    )
                });
                let all = [more, Some(words.into()), unread].into_iter();
                all.flatten().collect::<Vec<String>>().join(". ")
            }
        }
    }

    pub fn says_empty(&self) -> &'static str {
        match self.state {
            State::Searching => tr!("Searching…"),
            State::Failed => tr!("The search failed"),
            State::Stopped => tr!("Stopped before anything was found"),
            State::Done(Searched { gone: true, .. }) => {
                tr!("The folder of this search cannot be opened")
            }
            State::Done(_) if !self.found.is_empty() => tr!("Nothing is left of what was found"),
            State::Done(_) if self.search.all => tr!("There are no files here"),
            State::Done(_) => tr!("Nothing was found"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(parent: &str, name: &str) -> Hit {
        Hit {
            parent: parent.into(),
            folder: name.ends_with('/'),
            name: name.trim_end_matches('/').into(),
            ..Hit::default()
        }
    }

    #[test]
    fn every_result_keeps_its_folder_while_more_come() {
        let mut results = Results::new(1, Search::default());
        let mut all: Vec<(Location, String)> = Vec::new();
        let mut before = Listing::default();
        for round in 0..20 {
            let names = ["same", "same/", "b", "same", "a10", "a9"];
            let names = names.iter().enumerate();
            let hits: Vec<Hit> = names
                .map(|(i, name)| Hit {
                    size: all.len() as u64 * 10 + i as u64,
                    ..hit(&format!("/{round}/{i}"), name)
                })
                .collect();
            all.extend(hits.iter().map(|h| (h.parent.clone(), h.name.clone())));
            let was: Vec<Location> = (0..before.len())
                .map(|e| results.parent(e as u32).clone())
                .collect();
            let (now, moves) = results.add(hits);
            for (old, new) in moves.into_iter().enumerate() {
                let new = new.expect("no result goes");
                assert_eq!(*results.parent(new), was[old]);
                assert_eq!(now.get(new as usize), before.get(old));
            }
            let mut shown: Vec<(Location, String)> = (now.iter().enumerate())
                .map(|(e, entry)| (results.parent(e as u32).clone(), entry.name.into()))
                .collect();
            let mut right = all.clone();
            let key = |(folder, name): &(Location, String)| (folder.to_string(), name.clone());
            shown.sort_by_key(key);
            right.sort_by_key(key);
            assert_eq!(shown, right);
            for (e, entry) in now.iter().enumerate().filter(|(_, e)| !e.folder) {
                let parent = results.parent(e as u32);
                let of = results.found.iter().find(|h| h.hit.parent == *parent);
                assert_eq!(of.map(|h| h.hit.size), Some(entry.size));
            }
            before = now;
        }
    }

    #[test]
    fn a_place_starts_with_the_folder_that_was_searched() {
        let mut results = Results::new(1, Search::default());
        let hits = ["/", "/home", "/home/a/b", "/homes"];
        results.add(hits.iter().map(|p| hit(p, "x")).collect());
        let at = |root: &str, label| [0, 1, 2, 3].map(|e| results.place(e, &root.into(), label));
        let deep = |label: &str, below: &str| format!("{label}{MAIN_SEPARATOR}{below}");
        assert_eq!(
            at("/home", "home"),
            [
                "/".into(),
                "home".into(),
                deep("home", "a/b"),
                "/homes".into()
            ]
        );
        assert_eq!(at("/", "Disk")[..2], ["Disk".into(), deep("Disk", "home")]);
    }
}
