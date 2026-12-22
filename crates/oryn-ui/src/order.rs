//! Which files are shown, and in what order.

use std::cmp::Reverse;

use crate::entries::Entries;

/// The column the files are sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    #[default]
    Name,
    Modified,
    Size,
}

/// A column and its direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Sort {
    /// The sort after a click on `key`: a second click turns it round.
    pub(crate) fn clicked(self, key: SortKey) -> Sort {
        Sort {
            key,
            descending: self.key == key && !self.descending,
        }
    }

    pub(crate) fn arrow(self) -> char {
        if self.descending { '↓' } else { '↑' }
    }
}

/// The indices of the entries whose name holds `filter`, in the order of
/// `sort`. Folders stay first, and entries that are equal stay in name order.
/// Folders have no size, so they stay in name order when sorted by it.
pub(crate) fn arrange(entries: &Entries, sort: Sort, filter: &str) -> Vec<u32> {
    let mut order: Vec<u32> = matching(entries, filter);
    let folders = order.partition_point(|&i| (i as usize) < entries.folders());
    let (folders, files) = order.split_at_mut(folders);
    let modified = |i: &u32| entries.get(*i as usize).modified;
    let size = |i: &u32| entries.get(*i as usize).size;
    match (sort.key, sort.descending) {
        (SortKey::Name, false) => {}
        (SortKey::Name, true) => {
            folders.reverse();
            files.reverse();
        }
        (SortKey::Modified, false) => {
            folders.sort_by_cached_key(modified);
            files.sort_by_cached_key(modified);
        }
        (SortKey::Modified, true) => {
            folders.sort_by_cached_key(|i| Reverse(modified(i)));
            files.sort_by_cached_key(|i| Reverse(modified(i)));
        }
        (SortKey::Size, false) => files.sort_by_cached_key(size),
        (SortKey::Size, true) => files.sort_by_cached_key(|i| Reverse(size(i))),
    }
    order
}

fn matching(entries: &Entries, filter: &str) -> Vec<u32> {
    let all = 0..entries.len() as u32;
    if filter.is_empty() {
        return all.collect();
    }
    let wanted = filter.to_lowercase();
    let mut lower = String::new();
    all.filter(|&i| {
        let name = entries.get(i as usize).name;
        lower.clear();
        if name.is_ascii() {
            lower.push_str(name);
            lower.make_ascii_lowercase();
        } else {
            lower.extend(name.chars().flat_map(char::to_lowercase));
        }
        lower.contains(&wanted)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::tests::{entries, names};

    fn shown(sort: Sort, filter: &str) -> Vec<String> {
        // By name: old, sub, a.txt, b.txt, C.md. Sizes and dates go up in this order.
        let e = entries(&["C.md", "sub/", "b.txt", "old/", "a.txt"]);
        let all = names(&e);
        arrange(&e, sort, filter)
            .iter()
            .map(|&i| all[i as usize].to_string())
            .collect()
    }

    fn sort(key: SortKey, descending: bool) -> Sort {
        Sort { key, descending }
    }

    #[test]
    fn each_column_sorts_both_ways_with_folders_first() {
        assert_eq!(
            shown(sort(SortKey::Name, false), ""),
            ["old", "sub", "a.txt", "b.txt", "C.md"]
        );
        assert_eq!(
            shown(sort(SortKey::Name, true), ""),
            ["sub", "old", "C.md", "b.txt", "a.txt"]
        );
        assert_eq!(
            shown(sort(SortKey::Modified, false), ""),
            ["sub", "old", "C.md", "b.txt", "a.txt"]
        );
        assert_eq!(
            shown(sort(SortKey::Modified, true), ""),
            ["old", "sub", "a.txt", "b.txt", "C.md"]
        );
        assert_eq!(
            shown(sort(SortKey::Size, true), ""),
            ["old", "sub", "a.txt", "b.txt", "C.md"]
        );
    }

    #[test]
    fn the_filter_finds_a_part_of_the_name_in_any_letter_case() {
        assert_eq!(shown(Sort::default(), "TXT"), ["a.txt", "b.txt"]);
        assert_eq!(shown(Sort::default(), "c."), ["C.md"]);
        assert!(shown(Sort::default(), "nothing").is_empty());
        let e = entries(&["Ёлка.txt"]);
        assert_eq!(arrange(&e, Sort::default(), "ёЛ"), [0]);
    }

    #[test]
    fn a_second_click_on_a_column_turns_it_round_and_another_column_starts_up() {
        let by_size = Sort::default().clicked(SortKey::Size);
        assert_eq!(by_size, sort(SortKey::Size, false));
        assert_eq!(by_size.clicked(SortKey::Size), sort(SortKey::Size, true));
        assert_eq!(
            by_size.clicked(SortKey::Size).clicked(SortKey::Name),
            sort(SortKey::Name, false)
        );
    }
}
