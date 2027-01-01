#![forbid(unsafe_code)]

mod language;
mod table;

use std::fmt::{Display, Write};

pub use language::Language;

#[macro_export]
macro_rules! tr {
    ($text:literal $(, context = $context:literal)? $(,)?) => {
        $crate::other($text, concat!($($context)?)).unwrap_or($text)
    };
    ($text:literal, context = $context:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::tr!(@fill $text, $context, $($name = $value),+)
    };
    ($one:literal, $many:literal, context = $context:literal, count = $count:expr
        $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::counted([$one, $many], $context, $count, &[$((stringify!($name), &$value)),*])
    };
    ($one:literal, $many:literal, count = $count:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::counted([$one, $many], "", $count, &[$((stringify!($name), &$value)),*])
    };
    ($text:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::tr!(@fill $text, "", $($name = $value),+)
    };
    (@fill $text:literal, $context:literal, $($name:ident = $value:expr),+) => {
        match $crate::other($text, $context) {
            None => format!($text, $($name = $value),+),
            Some(words) => $crate::filled(words, &[$((stringify!($name), &$value)),+]),
        }
    };
}

#[macro_export]
macro_rules! later {
    ($text:literal) => {
        $text
    };
}

pub fn number(number: usize) -> String {
    Language::spoken().number(number)
}

pub fn decimal(value: f64) -> String {
    Language::spoken().decimal(value)
}

pub fn translated(text: &'static str) -> &'static str {
    other(text, "").unwrap_or(text)
}

#[doc(hidden)]
pub fn other(text: &str, context: &str) -> Option<&'static str> {
    one_of(Language::spoken(), text, context)
}

fn one_of(language: Language, text: &str, context: &str) -> Option<&'static str> {
    language.find(text, context)?.first().copied()
}

type Values<'a> = &'a [(&'a str, &'a dyn Display)];

#[doc(hidden)]
pub fn counted(texts: [&str; 2], context: &str, count: usize, values: Values) -> String {
    counted_in(Language::spoken(), texts, context, count, values)
}

fn counted_in(
    language: Language,
    texts: [&str; 2],
    context: &str,
    count: usize,
    values: Values,
) -> String {
    let forms = language.find(texts[0], context);
    let words = forms.and_then(|forms| forms.get(language.form(count)));
    let words = words.copied().unwrap_or(texts[usize::from(count != 1)]);
    let number = language.number(count);
    let mut all: Vec<(&str, &dyn Display)> = vec![("count", &number)];
    all.extend(values);
    filled(words, &all)
}

#[doc(hidden)]
pub fn filled(words: &str, values: Values) -> String {
    let (mut out, mut rest) = (String::with_capacity(words.len() + 32), words);
    while let Some((before, after)) = rest.split_once('{') {
        out += before;
        let Some((name, after)) = after.split_once('}') else {
            rest = after;
            continue;
        };
        if let Some((_, value)) = values.iter().find(|(known, _)| *known == name) {
            let _ = write!(out, "{value}");
        }
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_written_as_it_is_in_the_code() {
        let name = "a.txt";
        assert_eq!(tr!("Cancel"), "Cancel");
        assert_eq!(tr!("Open", context = "nowhere"), "Open");
        assert_eq!(tr!("Cannot open {name}", name = name), "Cannot open a.txt");
        assert_eq!(tr!("Is {name}", context = "test", name = name), "Is a.txt");
        let counted = |count| tr!("{count} thing", "{count} things", count = count);
        assert_eq!(
            [0, 1, 1000].map(counted),
            ["0 things", "1 thing", "1,000 things"]
        );
        let there = |n| {
            tr!(
                "One in {a}",
                "{count} in {a}",
                context = "test",
                count = n,
                a = name
            )
        };
        assert_eq!([1, 2].map(there), ["One in a.txt", "2 in a.txt"]);
        assert_eq!(
            (number(1000), decimal(1.25)),
            ("1,000".into(), "1.2".into())
        );
        assert_eq!(translated(later!("Cancel")), "Cancel");
    }

    #[test]
    fn a_text_is_found_in_its_language_and_context() {
        let russian = |text, context| one_of(Language::RUSSIAN, text, context);
        assert_eq!(russian("Cancel", ""), Some("Отмена"));
        assert_eq!(russian("Cancel", "nowhere"), None);
        assert_eq!(one_of(Language::ENGLISH, "Cancel", ""), None);
    }

    #[test]
    fn a_count_takes_its_form_and_an_unknown_text_stays_english() {
        let items = |language, count| {
            counted_in(language, ["{count} item", "{count} items"], "", count, &[])
        };
        assert_eq!(
            [1, 2, 5, 21].map(|count| items(Language::RUSSIAN, count)),
            ["1 объект", "2 объекта", "5 объектов", "21 объект"]
        );
        assert_eq!(
            [1, 2, 5, 21].map(|count| items(Language::CZECH, count)),
            [
                "1\u{a0}položka",
                "2\u{a0}položky",
                "5\u{a0}položek",
                "21\u{a0}položek"
            ]
        );
        let unknown = ["{count} thing", "{count} things"];
        let unknown = |count| counted_in(Language::RUSSIAN, unknown, "", count, &[]);
        assert_eq!([1, 2000].map(unknown), ["1 thing", "2\u{a0}000 things"]);
    }

    #[test]
    fn values_go_where_their_names_are_and_are_not_filled_themselves() {
        let values: Values = &[("a", &"{b}"), ("b", &2)];
        assert_eq!(filled("{b} and {a}", values), "2 and {b}");
        assert_eq!(filled("no {other} here", values), "no  here");
        assert_eq!(filled("open {a", values), "open a");
    }
}
