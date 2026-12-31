//! What a search has found, for the tab that shows it.

use std::collections::{HashMap, VecDeque};
use std::path::{MAIN_SEPARATOR, Path};

use organza_files::{Entry, Listing, ListingBuilder};
use oryn_words::tr;

use crate::search::{Hit, Search, Searched};

/// How far a search has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Searching,
    Stopped,
    Failed,
    Done(Searched),
}

/// The files in a tab are results of a search. Each is in a folder of its own.
pub(crate) struct Results {
    /// The number of the search, which the host tells its results by.
    pub ticket: u32,
    pub search: Search,
    pub label: String,
    pub state: State,
    /// In the order they came.
    hits: Vec<Hit>,
    /// The hit that each entry of the listing is.
    rows: Vec<u32>,
}

impl Results {
    pub fn new(ticket: u32, search: Search) -> Results {
        Results {
            ticket,
            label: search.label(),
            search,
            state: State::Searching,
            hits: Vec::new(),
            rows: Vec::new(),
        }
    }

    pub fn is_searching(&self) -> bool {
        self.state == State::Searching
    }

    /// Takes no more results.
    pub fn stop(&mut self) {
        if self.is_searching() {
            self.state = State::Stopped;
        }
    }

    /// The path of the folder that the entry is in.
    pub fn parent(&self, entry: u32) -> &str {
        &self.hits[self.rows[entry as usize] as usize].parent
    }

    /// That path from the searched folder on, which has this path and this label.
    pub fn place(&self, entry: u32, root: &str, label: &str) -> String {
        let parent = self.parent(entry);
        match Path::new(parent).strip_prefix(root) {
            Ok(below) if below.as_os_str().is_empty() => label.into(),
            Ok(below) => format!("{label}{MAIN_SEPARATOR}{}", below.display()),
            Err(_) => parent.into(),
        }
    }

    /// Takes more results. Returns all of them in the order of their names, and
    /// where each entry of the listing before is in it.
    pub fn add(&mut self, hits: Vec<Hit>) -> (Listing, Vec<Option<u32>>) {
        self.hits.extend(hits);
        let mut found = ListingBuilder::default();
        // Entries of one name stay in the order they are added in.
        let mut alike: HashMap<(bool, &str), VecDeque<u32>> = HashMap::new();
        for (index, hit) in self.hits.iter().enumerate() {
            found.push(Entry {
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
        let entries = found.build();
        let mut rows = Vec::with_capacity(entries.len());
        for entry in entries.iter() {
            let alike = alike.get_mut(&(entry.folder, entry.name));
            rows.extend(alike.and_then(VecDeque::pop_front));
        }
        assert_eq!(rows.len(), entries.len(), "every entry is a result");
        let mut entry_of = vec![0; self.hits.len()];
        for (entry, &hit) in rows.iter().enumerate() {
            entry_of[hit as usize] = entry as u32;
        }
        let before = std::mem::replace(&mut self.rows, rows);
        let moves = before.iter().map(|&hit| Some(entry_of[hit as usize]));
        (entries, moves.collect())
    }

    /// What the row at the bottom says, with `words` for the files.
    pub fn says(&self, words: &str) -> String {
        match self.state {
            State::Searching => tr!("Searching… {words}", words = words),
            State::Stopped => tr!("Stopped early. {words}", words = words),
            State::Failed => tr!("The search failed. {words}", words = words),
            State::Done(Searched { more, unread }) => {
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

    /// What stands in place of the files when there are none.
    pub fn says_empty(&self) -> &'static str {
        match self.state {
            State::Searching => tr!("Searching…"),
            State::Failed => tr!("The search failed"),
            State::Stopped => tr!("Stopped before anything was found"),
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
        let mut all: Vec<(String, String)> = Vec::new();
        let mut before = Listing::default();
        for round in 0..20 {
            // Many of one name, a folder of that name too, and others around them.
            let names = ["same", "same/", "b", "same", "a10", "a9"];
            let names = names.iter().enumerate();
            let hits: Vec<Hit> = names
                .map(|(i, name)| Hit {
                    size: all.len() as u64 * 10 + i as u64,
                    ..hit(&format!("/{round}/{i}"), name)
                })
                .collect();
            all.extend(hits.iter().map(|h| (h.parent.clone(), h.name.clone())));
            let was: Vec<String> = (0..before.len())
                .map(|e| results.parent(e as u32).into())
                .collect();
            let (now, moves) = results.add(hits);
            for (old, new) in moves.into_iter().enumerate() {
                let new = new.expect("no result goes");
                assert_eq!(results.parent(new), was[old]);
                assert_eq!(now.get(new as usize), before.get(old));
            }
            let mut shown: Vec<(String, String)> = (now.iter().enumerate())
                .map(|(e, entry)| (results.parent(e as u32).into(), entry.name.into()))
                .collect();
            let mut right = all.clone();
            shown.sort();
            right.sort();
            assert_eq!(shown, right);
            // What is told of an entry is of the file in that folder.
            for (e, entry) in now.iter().enumerate().filter(|(_, e)| !e.folder) {
                let parent = results.parent(e as u32);
                let of = results.hits.iter().find(|h| h.parent == parent);
                assert_eq!(of.map(|h| h.size), Some(entry.size));
            }
            before = now;
        }
    }

    #[test]
    fn a_place_starts_with_the_folder_that_was_searched() {
        let mut results = Results::new(1, Search::default());
        let hits = ["/", "/home", "/home/a/b", "/homes"];
        results.add(hits.iter().map(|p| hit(p, "x")).collect());
        let at = |root, label| [0, 1, 2, 3].map(|e| results.place(e, root, label));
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
