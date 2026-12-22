//! The files of one folder, held so that a folder of 100,000 files stays small.

/// One file or folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub folder: bool,
    /// In bytes. It means nothing for a folder.
    pub size: u64,
    /// Seconds since 1970 on the clock of the user, so with the time zone added.
    pub modified: i64,
}

#[derive(Clone, Copy)]
struct Facts {
    /// Where the name ends in the shared text. It starts where the last one ends.
    end: u32,
    folder: bool,
    size: u64,
    modified: i64,
}

/// What a listing found so far, in any order.
#[derive(Default)]
pub struct Found {
    names: String,
    facts: Vec<Facts>,
}

/// The files of a folder: the folders first, each part by name. All names lie
/// in one text, so there is no allocation per file, and names that are shown
/// together lie together.
#[derive(Default)]
pub struct Entries {
    names: Box<str>,
    facts: Box<[Facts]>,
    folders: usize,
}

impl Found {
    /// Adds a file. One that no longer fits, past 4 GB of names, is left out.
    pub fn push(&mut self, entry: Entry) {
        let Ok(end) = u32::try_from(self.names.len() + entry.name.len()) else {
            return;
        };
        self.names.push_str(entry.name);
        self.facts.push(Facts {
            end,
            folder: entry.folder,
            size: entry.size,
            modified: entry.modified,
        });
    }

    /// Puts the files in order. For a large folder this is the slow part of a
    /// listing, so do it on the thread that read the folder.
    pub fn sorted(self) -> Entries {
        let name = |i: u32| name_in(&self.names, &self.facts, i as usize);
        let mut keys = Vec::with_capacity(self.names.len() + self.facts.len());
        let mut order: Vec<(bool, u64, u32, u32)> = Vec::with_capacity(self.facts.len());
        for (i, facts) in self.facts.iter().enumerate() {
            let start = keys.len();
            push_key(name(i as u32), &mut keys);
            order.push((!facts.folder, head(&keys[start..]), start as u32, i as u32));
        }
        let key = |start: u32| &keys[start as usize..];
        order.sort_unstable_by(|a, b| {
            (a.0, a.1)
                .cmp(&(b.0, b.1))
                .then_with(|| compare(key(a.2), key(b.2)))
                .then_with(|| name(a.3).cmp(name(b.3)))
        });
        let mut names = String::with_capacity(self.names.len());
        let mut facts = Vec::with_capacity(self.facts.len());
        for &(.., i) in &order {
            names.push_str(name(i));
            let end = names.len() as u32;
            facts.push(Facts {
                end,
                ..self.facts[i as usize]
            });
        }
        Entries {
            names: names.into(),
            folders: facts.iter().filter(|f| f.folder).count(),
            facts: facts.into(),
        }
    }
}

impl Entries {
    pub fn len(&self) -> usize {
        self.facts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }

    /// How many folders there are. They are the first entries.
    pub fn folders(&self) -> usize {
        self.folders
    }

    /// The entry at `index`. Panics past the end, as a slice does.
    pub fn get(&self, index: usize) -> Entry<'_> {
        let facts = self.facts[index];
        Entry {
            name: name_in(&self.names, &self.facts, index),
            folder: facts.folder,
            size: facts.size,
            modified: facts.modified,
        }
    }

    /// The index of the entry with this very name.
    pub fn position(&self, name: &str) -> Option<usize> {
        (0..self.len()).find(|&i| self.get(i).name == name)
    }
}

fn name_in<'a>(names: &'a str, facts: &[Facts], index: usize) -> &'a str {
    let start = index.checked_sub(1).map_or(0, |i| facts[i].end);
    &names[start as usize..facts[index].end as usize]
}

/// Ends a key. No character of a name comes before it, so a name comes before
/// a longer one that starts with it.
const END: u8 = 0;

/// Appends bytes that compare as `name` does for a reader: letter case does
/// not count, and digits in a row count as one number.
fn push_key(name: &str, out: &mut Vec<u8>) {
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let number = rest[..digits].trim_start_matches('0');
            // The longer number is the larger one.
            out.extend([b'0', number.len().min(255) as u8 + 1]);
            out.extend(number.bytes());
            rest = &rest[digits..];
        } else {
            for lower in c.to_lowercase() {
                out.extend(lower.encode_utf8(&mut [0; 4]).bytes());
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out.push(END);
}

/// The first eight bytes of a key as a number that compares as they do. It
/// settles most comparisons without a look at the key itself.
fn head(key: &[u8]) -> u64 {
    let mut bytes = [0; 8];
    let n = key.len().min(8);
    bytes[..n].copy_from_slice(&key[..n]);
    u64::from_be_bytes(bytes)
}

/// Compares two keys that are followed by others.
fn compare(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    for (x, y) in a.iter().zip(b) {
        if x != y {
            return x.cmp(y);
        }
        if *x == END {
            break;
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Entries from names. A name that ends in `/` is a folder. The size and
    /// the date count up in the order given.
    pub(crate) fn entries(names: &[&str]) -> Entries {
        let mut found = Found::default();
        for (i, name) in names.iter().enumerate() {
            found.push(Entry {
                name: name.trim_end_matches('/'),
                folder: name.ends_with('/'),
                size: i as u64 * 1000,
                modified: i as i64 * 60,
            });
        }
        found.sorted()
    }

    pub(crate) fn names(entries: &Entries) -> Vec<&str> {
        (0..entries.len()).map(|i| entries.get(i).name).collect()
    }

    #[test]
    fn folders_come_first_and_names_sort_as_people_read_them() {
        let e = entries(&[
            "b.txt", "File 10", "file 9", "Zoo/", "apple/", "A.txt", "file 09", "ёлка", "Яма",
        ]);
        assert_eq!(
            names(&e),
            [
                "apple", "Zoo", "A.txt", "b.txt", "file 09", "file 9", "File 10", "Яма", "ёлка"
            ]
        );
        assert_eq!(e.folders(), 2);
    }

    #[test]
    fn a_name_comes_before_a_longer_one_that_starts_with_it() {
        assert_eq!(
            names(&entries(&["ab", "a", "a b", "a1", "a01b"])),
            ["a", "a b", "a1", "a01b", "ab"]
        );
    }

    #[test]
    fn long_numbers_and_common_beginnings_still_sort() {
        let e = entries(&[
            "photo-00000000000000000010.jpg",
            "photo-2.jpg",
            "photo-1.jpg",
            "photo-.jpg",
        ]);
        assert_eq!(
            names(&e),
            [
                "photo-.jpg",
                "photo-1.jpg",
                "photo-2.jpg",
                "photo-00000000000000000010.jpg"
            ]
        );
    }

    #[test]
    fn an_entry_keeps_its_facts_when_it_moves() {
        let e = entries(&["b", "a/"]);
        assert_eq!(
            e.get(0),
            Entry {
                name: "a",
                folder: true,
                size: 1000,
                modified: 60
            }
        );
        assert_eq!(
            e.get(1),
            Entry {
                name: "b",
                folder: false,
                size: 0,
                modified: 0
            }
        );
        assert_eq!((e.position("b"), e.position("c")), (Some(1), None));
    }
}
