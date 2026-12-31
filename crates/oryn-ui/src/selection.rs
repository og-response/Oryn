//! Which entries are selected.

use organza_files::Listing;

/// A set of entries by their index, one bit each, with their count and size.
#[derive(Default)]
pub(crate) struct Selection {
    bits: Vec<u64>,
    count: usize,
    size: u64,
    /// Where a range starts: the last entry picked without Shift.
    pub anchor: Option<u32>,
    /// Where the arrow keys start.
    pub cursor: Option<u32>,
    /// Whether the entry the keys were at went. They start in its gap then,
    /// which is below `cursor`, or at the top without one.
    pub gap: bool,
    marking: bool,
}

impl Selection {
    pub fn count(&self) -> usize {
        self.count
    }

    /// The bytes in the selected files. Folders count as nothing.
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn contains(&self, index: u32) -> bool {
        self.bits
            .get(index as usize / 64)
            .is_some_and(|word| word >> (index % 64) & 1 == 1)
    }

    /// The selected entries, by index.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.bits.iter().enumerate().flat_map(|(w, &word)| {
            let bits = std::iter::successors(Some(word), |b| Some(b & b.wrapping_sub(1)));
            bits.take_while(|&b| b != 0)
                .map(move |b| w as u32 * 64 + b.trailing_zeros())
        })
    }

    /// The selected entry, when it is one.
    pub fn single(&self) -> Option<u32> {
        self.iter().next().filter(|_| self.count == 1)
    }

    /// The same selection in another listing. `to` says where an entry is there, if it is.
    pub fn moved(&self, entries: &Listing, to: impl Fn(u32) -> Option<u32>) -> Selection {
        let mut moved = Selection {
            anchor: self.anchor.and_then(&to),
            cursor: self.cursor.and_then(&to),
            gap: self.gap,
            marking: self.marking,
            ..Selection::default()
        };
        for index in self.iter().filter_map(&to) {
            moved.set(entries, index, true);
        }
        moved
    }

    pub fn clear(&mut self) {
        *self = Selection::default();
    }

    /// Selects `index` and nothing else.
    pub fn only(&mut self, entries: &Listing, index: u32) {
        self.clear();
        self.toggle(entries, index);
    }

    /// Selects `index`, or no longer.
    pub fn toggle(&mut self, entries: &Listing, index: u32) {
        self.set(entries, index, !self.contains(index));
        (self.anchor, self.cursor) = (Some(index), Some(index));
        self.gap = false;
    }

    /// Selects `range`, in place of what was selected unless `keep`. The
    /// cursor goes to `to` and the anchor stays.
    pub fn range(&mut self, entries: &Listing, range: &[u32], to: u32, keep: bool) {
        let anchor = self.anchor;
        if !keep {
            self.clear();
        }
        for &index in range {
            self.set(entries, index, true);
        }
        (self.anchor, self.cursor) = (anchor.or(Some(to)), Some(to));
        self.gap = false;
    }

    pub fn is_marking(&self) -> bool {
        self.marking && self.count > 0
    }

    pub fn mark(&mut self, entries: &Listing, index: u32) {
        let first = !self.marking && self.single() == Some(index);
        if !first {
            self.set(entries, index, !self.contains(index));
        }
        self.marking = true;
        self.go(index);
    }

    pub fn go(&mut self, index: u32) {
        (self.anchor, self.cursor) = (Some(index), Some(index));
        self.gap = false;
    }

    pub fn put(&mut self, entries: &Listing, group: &[u32], on: bool) {
        for &index in group {
            self.set(entries, index, on);
        }
    }

    pub fn turn(&mut self, entries: &Listing, group: &[u32]) {
        for &index in group {
            self.set(entries, index, !self.contains(index));
        }
    }

    fn set(&mut self, entries: &Listing, index: u32, on: bool) {
        if self.contains(index) == on {
            return;
        }
        if self.bits.is_empty() {
            self.bits = vec![0; entries.len().div_ceil(64)];
        }
        let entry = entries.get(index as usize);
        let size = if entry.folder { 0 } else { entry.size };
        self.bits[index as usize / 64] ^= 1 << (index % 64);
        if on {
            self.count += 1;
            self.size += size;
        } else {
            self.count -= 1;
            self.size -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::tests::listing;

    fn chosen(s: &Selection) -> Vec<u32> {
        s.iter().collect()
    }

    #[test]
    fn it_counts_the_entries_and_their_bytes_but_not_those_of_folders() {
        // The sizes are 0, 1000, 2000, 3000 in the order given.
        let e = listing(&["a", "b", "c", "folder/"]);
        let mut s = Selection::default();
        s.only(&e, 2);
        s.toggle(&e, 0);
        s.toggle(&e, 3);
        assert_eq!(
            (chosen(&s), s.count(), s.size()),
            (vec![0, 2, 3], 3, 1000 + 2000)
        );
        s.toggle(&e, 2);
        assert_eq!((chosen(&s), s.count(), s.size()), (vec![0, 3], 2, 2000));
        assert_eq!(s.single(), None);
        s.only(&e, 1);
        assert_eq!((s.single(), s.size()), (Some(1), 0));
    }

    #[test]
    fn marking_goes_on_from_the_one_file_that_the_keys_selected() {
        let e = listing(&["a", "b", "c", "d"]);
        let mut s = Selection::default();
        s.only(&e, 0);
        assert!(!s.is_marking());
        s.mark(&e, 0);
        s.go(2);
        s.mark(&e, 2);
        assert_eq!((chosen(&s), s.is_marking()), (vec![0, 2], true));
        assert!(s.moved(&e, Some).is_marking());
        s.mark(&e, 2);
        s.mark(&e, 0);
        assert_eq!((s.count(), s.is_marking()), (0, false));
        s.only(&e, 1);
        assert!(!s.is_marking());
        s.turn(&e, &[0, 1, 2]);
        s.put(&e, &[2, 3], true);
        s.put(&e, &[0], false);
        assert_eq!((chosen(&s), s.size()), (vec![2, 3], 5000));
    }

    #[test]
    fn a_range_replaces_the_selection_or_adds_to_it_and_keeps_its_anchor() {
        let names: Vec<String> = (0..200).map(|i| format!("{i}")).collect();
        let e = listing(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let mut s = Selection::default();
        s.only(&e, 100);
        s.range(&e, &[100, 101, 102], 102, false);
        s.range(&e, &[100, 99], 99, false);
        assert_eq!(
            (chosen(&s), s.anchor, s.cursor),
            (vec![99, 100], Some(100), Some(99))
        );
        s.range(&e, &[199, 0], 0, true);
        assert_eq!(chosen(&s), [0, 99, 100, 199]);
        s.clear();
        assert_eq!((s.count(), s.contains(99), s.anchor), (0, false, None));
    }
}
