use std::sync::atomic::{AtomicUsize, Ordering};

use crate::table::{CS, RU, Row};

struct Grammar {
    code: &'static str,
    name: &'static str,
    comma: char,
    between_thousands: char,
    form: fn(usize) -> usize,
    table: &'static [Row],
}

static GRAMMARS: [Grammar; 3] = [
    Grammar {
        code: "en",
        name: "English",
        comma: '.',
        between_thousands: ',',
        form: |count| usize::from(count != 1),
        table: &[],
    },
    Grammar {
        code: "ru",
        name: "Русский",
        comma: ',',
        between_thousands: '\u{a0}',
        form: |count| match (count % 10, count % 100) {
            (_, 11..=14) => 2,
            (1, _) => 0,
            (2..=4, _) => 1,
            _ => 2,
        },
        table: RU,
    },
    Grammar {
        code: "cs",
        name: "Čeština",
        comma: ',',
        between_thousands: '\u{a0}',
        form: |count| match count {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        },
        table: CS,
    },
];

static SPOKEN: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Language(usize);

impl Language {
    pub const ENGLISH: Language = Language(0);
    pub const RUSSIAN: Language = Language(1);
    pub const CZECH: Language = Language(2);

    pub fn all() -> impl Iterator<Item = Language> {
        (0..GRAMMARS.len()).map(Language)
    }

    pub fn spoken() -> Language {
        Language(SPOKEN.load(Ordering::Relaxed))
    }

    pub fn speak(self) {
        SPOKEN.store(self.0, Ordering::Relaxed);
    }

    pub fn of_code(code: &str) -> Option<Language> {
        let main = code.split(['-', '_', '.', '@']).next()?;
        Language::all().find(|language| language.code().eq_ignore_ascii_case(main))
    }

    pub fn first_of<S: AsRef<str>>(codes: impl IntoIterator<Item = S>) -> Language {
        let known = |code: S| Language::of_code(code.as_ref());
        codes.into_iter().find_map(known).unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        self.grammar().code
    }

    pub fn name(self) -> &'static str {
        self.grammar().name
    }

    pub fn number(self, number: usize) -> String {
        let digits = number.to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3 * 2);
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                out.push(self.grammar().between_thousands);
            }
            out.push(digit);
        }
        out
    }

    pub fn decimal(self, value: f64) -> String {
        let number = format!("{value:.1}");
        match self.grammar().comma {
            '.' => number,
            comma => number.replace('.', &comma.to_string()),
        }
    }

    pub(crate) fn find(self, text: &str, context: &str) -> Option<&'static [&'static str]> {
        let table = self.grammar().table;
        let row = table.binary_search_by(|(key, _)| key.cmp(&(text, context)));
        row.ok().map(|row| table[row].1)
    }

    pub(crate) fn form(self, count: usize) -> usize {
        (self.grammar().form)(count)
    }

    fn grammar(self) -> &'static Grammar {
        &GRAMMARS[self.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_known_by_the_first_part_of_its_code() {
        for code in ["ru", "ru-RU", "ru_RU.UTF-8", "RU"] {
            assert_eq!(Language::of_code(code), Some(Language::RUSSIAN), "{code}");
        }
        for code in ["cs", "cs-CZ", "cs_CZ.UTF-8"] {
            assert_eq!(Language::of_code(code), Some(Language::CZECH), "{code}");
        }
        for code in ["", "C", "rus", "xx-RU"] {
            assert_eq!(Language::of_code(code), None, "{code}");
        }
        for language in Language::all() {
            assert_eq!(Language::of_code(language.code()), Some(language));
        }
    }

    #[test]
    fn the_first_language_that_is_known_is_taken_and_else_english() {
        assert_eq!(
            Language::first_of(["xx-XX", "ru-RU", "en-US"]),
            Language::RUSSIAN
        );
        assert_eq!(Language::first_of(["en-GB", "ru-RU"]), Language::ENGLISH);
        assert_eq!(Language::first_of(["xx-XX"]), Language::ENGLISH);
        assert_eq!(Language::first_of([""; 0]), Language::ENGLISH);
    }

    #[test]
    fn numbers_are_written_as_each_language_does() {
        let (english, russian) = (Language::ENGLISH, Language::RUSSIAN);
        assert_eq!(
            [0, 999, 1000, 1_234_567].map(|n| english.number(n)),
            ["0", "999", "1,000", "1,234,567"]
        );
        for language in [russian, Language::CZECH] {
            assert_eq!(language.number(1_234_567), "1\u{a0}234\u{a0}567");
            assert_eq!(language.decimal(4.62), "4,6");
        }
        assert_eq!(english.decimal(4.62), "4.6");
    }

    #[test]
    fn a_count_takes_the_form_of_its_language() {
        assert_eq!(
            [0, 1, 2].map(|count| Language::ENGLISH.form(count)),
            [1, 0, 1]
        );
        for (form, counts) in [
            (0, &[1, 21, 101, 1001][..]),
            (1, &[2, 3, 4, 22, 104]),
            (2, &[0, 5, 11, 12, 14, 20, 111, 112]),
        ] {
            for &count in counts {
                assert_eq!(Language::RUSSIAN.form(count), form, "{count}");
            }
        }
        for (form, counts) in [
            (0, &[1][..]),
            (1, &[2, 3, 4]),
            (2, &[0, 5, 11, 12, 21, 22, 101, 102]),
        ] {
            for &count in counts {
                assert_eq!(Language::CZECH.form(count), form, "{count}");
            }
        }
    }
}
