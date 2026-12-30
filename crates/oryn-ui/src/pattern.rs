//! A search by name with `*` for any letters and `?` for one.

use std::collections::HashMap;

use organza_files::{Entry, Listing, ListingBuilder, Sort};

/// More letters than a name can have on any disk.
const TOO_MANY: usize = 256;

/// A pattern for the whole name. Letter case and accents count as little as in
/// [`Listing::order`], which is asked what letters are the same.
pub(crate) struct Pattern {
    /// The letters in the pattern. What is the same is known by the first of them.
    letters: Listing,
    /// Which of these each ASCII character is, as most names have no others.
    ascii: Vec<Option<u32>>,
    parts: Vec<Part>,
}

#[derive(PartialEq)]
enum Part {
    Any,
    One,
    Letter(u32),
}

impl Pattern {
    /// Reads a search, unless it is for a part of the name as it is written.
    pub fn new(search: &str) -> Option<Pattern> {
        if !search.contains(['*', '?']) {
            return None;
        }
        // No name fits so many letters, and more of them would only take time.
        let mut room = TOO_MANY;
        let search = letters(search.trim()).take_while(|letter| {
            let fits = *letter == "*" || room > 0;
            room -= usize::from(*letter != "*" && room > 0);
            fits
        });
        let search: Vec<&str> = search.collect();
        let is_letter = |letter: &&str| !matches!(*letter, "*" | "?");
        let letters = listing(search.iter().copied().filter(is_letter));
        let ascii = (0..128u8).map(|c| find(&letters, char::from(c).encode_utf8(&mut [0; 4])));
        let part = |letter| match letter {
            "*" => Some(Part::Any),
            "?" => Some(Part::One),
            _ => find(&letters, letter).map(Part::Letter),
        };
        Some(Pattern {
            ascii: ascii.collect(),
            parts: search.into_iter().filter_map(part).collect(),
            letters,
        })
    }

    /// Whether each of the entries has a name that fits.
    pub fn fits(&self, entries: &Listing) -> Vec<bool> {
        let mut others = HashMap::new();
        let mut name = Vec::new();
        let fits = entries.iter().map(|entry| {
            name.clear();
            name.extend(letters(entry.name).map(|letter| match letter.as_bytes() {
                [c] => self.ascii[usize::from(*c)],
                _ => *(others.entry(letter)).or_insert_with(|| find(&self.letters, letter)),
            }));
            self.fits_name(&name)
        });
        fits.collect()
    }

    /// Goes back to the last `*` only, so a pattern with many takes no longer. What
    /// comes after the last one of all is compared with the end of the name alone.
    fn fits_name(&self, name: &[Option<u32>]) -> bool {
        let last = self.parts.iter().rposition(|part| *part == Part::Any);
        let (mut at, mut part, mut back) = (0, 0, None);
        while at < name.len() {
            match self.parts.get(part) {
                Some(Part::Any) if Some(part) == last => {
                    part += 1;
                    let Some(end) = name.len().checked_sub(self.parts.len() - part) else {
                        return false;
                    };
                    if end < at {
                        return false;
                    }
                    (at, back) = (end, None);
                }
                Some(Part::Any) => {
                    part += 1;
                    back = Some((at, part));
                }
                Some(Part::One) => (at, part) = (at + 1, part + 1),
                Some(Part::Letter(letter)) if name[at] == Some(*letter) => {
                    (at, part) = (at + 1, part + 1);
                }
                _ => {
                    // The `*` takes one letter more.
                    let Some((from, after)) = back else {
                        return false;
                    };
                    (at, part) = (from + 1, after);
                    back = Some((at, part));
                }
            }
        }
        self.parts[part..].iter().all(|part| *part == Part::Any)
    }
}

/// The letters of a text, each with its marks. A syllable of Hangul is one, also
/// when it is written in parts.
fn letters(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let is_mark = |c| {
            matches!(c, '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{655}'
                | '\u{1160}'..='\u{11ff}' | '\u{3099}' | '\u{309a}')
        };
        let mut chars = rest.char_indices().skip(1);
        let end = chars.find(|&(_, c)| !is_mark(c));
        let (letter, after) = rest.split_at(end.map_or(rest.len(), |(end, _)| end));
        rest = after;
        (!letter.is_empty()).then_some(letter)
    })
}

/// The first of the `letters` that is the same as this one.
fn find(letters: &Listing, letter: &str) -> Option<u32> {
    let has = |all: &Listing, letter| all.order(Sort::default(), letter);
    let own = listing([letter]);
    // Each has the other in it.
    let mut same = has(letters, letter).into_iter();
    same.find(|&i| !has(&own, letters.get(i as usize).name).is_empty())
}

fn listing<'a>(names: impl IntoIterator<Item = &'a str>) -> Listing {
    let mut listing = ListingBuilder::default();
    for name in names {
        listing.push(Entry {
            name,
            ..Entry::default()
        });
    }
    listing.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(pattern: &str, name: &str) -> bool {
        let pattern = Pattern::new(pattern).expect("a pattern");
        pattern.fits(&listing([name])) == [true]
    }

    #[test]
    fn a_pattern_is_for_the_whole_name() {
        for (pattern, fit, not) in [
            ("*.txt", "a.txt", "a.txt.bak"),
            ("a*", "a", "ba"),
            ("a?c", "abc", "ac"),
            ("?", "x", "xy"),
            ("??*", "xy", "x"),
            ("*a*b*", "xaxbx", "xbxa"),
            ("*ab", "aab", "aba"),
            ("a*bc*d", "abxbcxd", "abxcxd"),
            ("  my *.txt ", "my notes.txt", "notes.txt"),
            ("*[1]", "a[1]", "a1"),
            (r"*\", r"a\", "a"),
        ] {
            assert!(fits(pattern, fit), "{pattern} {fit}");
            assert!(!fits(pattern, not), "{pattern} {not}");
        }
        for all in ["*", "**", " * "] {
            assert!(fits(all, "a") && fits(all, "Příliš"), "{all}");
        }
        for plain in ["", " ", "a.txt", "[ab]"] {
            assert!(Pattern::new(plain).is_none(), "{plain}");
        }
    }

    #[test]
    fn letters_are_the_same_as_in_a_search_for_a_part() {
        for (pattern, name) in [
            ("*.TXT", "a.txt"),
            ("pri*", "Příliš"),
            ("PŘÍ*", "prilis"),
            ("?afé.*", "Cafe\u{301}.txt"),
            ("caf?.txt", "Cafe\u{301}.txt"),
            ("*й", "и\u{306}"),
            ("*ёл*", "Елка"),
            ("가?", "\u{1100}\u{1161}각"),
        ] {
            assert!(fits(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [("*й", "и"), ("가*", "각"), ("각*", "가")] {
            assert!(!fits(pattern, name), "{pattern} {name}");
        }
    }

    #[test]
    fn a_pattern_with_many_stars_ends_soon() {
        let pattern = "*a".repeat(100) + "b";
        assert!(!fits(&pattern, &"a".repeat(250)));
    }

    #[test]
    fn a_long_text_with_a_question_mark_fits_nothing_and_is_read_soon() {
        let start = std::time::Instant::now();
        assert!(!fits(&("lorem ipsum ".repeat(5_000) + "?"), "lorem"));
        assert!(fits(&"*".repeat(50_000), "lorem"));
        assert!(fits(&"?".repeat(255), &"a".repeat(255)));
        assert!(!fits(&"?".repeat(300), &"a".repeat(255)));
        assert!(start.elapsed().as_secs() < 5);
    }
}
