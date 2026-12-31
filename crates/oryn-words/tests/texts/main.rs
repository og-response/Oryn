#[path = "../../src/po.rs"]
mod po;
mod rust;
mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use oryn_words::Language;
use po::{Catalogue, Entry};
use rust::Text;

const SOURCES: &[&str] = &[
    "crates/oryn-app/src",
    "crates/oryn-core/src",
    "crates/oryn-ui/src",
];
const FULLY: &[&str] = &["crates/oryn-app/src", "crates/oryn-ui/src"];
const NOT_WORDS: &str = include_str!("not_words.txt");
const UPDATE: &str = "ORYN_UPDATE_WORDS";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources() -> Vec<(String, String)> {
    let mut open: Vec<PathBuf> = SOURCES.iter().map(|source| root().join(source)).collect();
    let mut files = Vec::new();
    while let Some(path) = open.pop() {
        if path.is_dir() {
            let inside = fs::read_dir(&path).expect("a folder");
            open.extend(inside.map(|file| file.expect("a file").path()));
            continue;
        }
        let file = path.strip_prefix(root()).expect("a file of Oryn");
        let file = file.to_string_lossy().replace('\\', "/");
        let test = file.ends_with("tests.rs")
            || file.ends_with("/shed.rs")
            || file.contains("/test")
            || file.contains("/bin/");
        if file.ends_with(".rs") && !test {
            let source = fs::read_to_string(&path).expect("a source");
            files.push((file, source.replace("\r\n", "\n")));
        }
    }
    files.sort();
    files
}

fn texts() -> Vec<(String, Text)> {
    let mut texts: Vec<(String, Text)> = Vec::new();
    let mut known: BTreeMap<(String, String), Text> = BTreeMap::new();
    for (file, source) in sources() {
        for text in rust::texts(&source).texts {
            let key = (text.text.clone(), text.context.clone());
            match known.get(&key) {
                Some(before) => assert_eq!(*before, text, "{file} has this text in another way"),
                None => {
                    known.insert(key, text.clone());
                    texts.push((file.clone(), text));
                }
            }
        }
    }
    texts
}

fn catalogues() -> impl Iterator<Item = (Language, PathBuf, Catalogue)> {
    let others = Language::all().filter(|language| *language != Language::ENGLISH);
    others.map(|language| {
        let path = root().join(format!("crates/oryn-words/po/{}.po", language.code()));
        let source = fs::read_to_string(&path).expect("a catalogue");
        let catalogue = Catalogue::read(&source).expect("a catalogue that can be read");
        (language, path, catalogue)
    })
}

fn forms(catalogue: &Catalogue) -> usize {
    let after = catalogue.head.split_once("nplurals=").expect("the forms").1;
    let digits = after.split(';').next().unwrap_or_default();
    digits.trim().parse().expect("how many forms there are")
}

fn holes(text: &str) -> BTreeSet<String> {
    let after = text.split('{').skip(1);
    let names = after.filter_map(|after| after.split_once('}'));
    names.map(|(name, _)| name.into()).collect()
}

fn brought_up_to_date(catalogue: &Catalogue, texts: &[(String, Text)]) -> Catalogue {
    let entries = texts.iter().map(|(file, text)| {
        let same = |entry: &&Entry| {
            (&entry.text, &entry.context, &entry.many) == (&text.text, &text.context, &text.many)
        };
        let known = catalogue.entries.iter().find(same);
        let forms = if text.many.is_some() {
            forms(catalogue)
        } else {
            1
        };
        Entry {
            file: file.clone(),
            context: text.context.clone(),
            text: text.text.clone(),
            many: text.many.clone(),
            words: known.map_or(vec![String::new(); forms], |entry| entry.words.clone()),
        }
    });
    Catalogue {
        head: catalogue.head.clone(),
        entries: entries.collect(),
    }
}

#[test]
fn every_text_of_the_window_can_be_translated() {
    let known: BTreeSet<&str> = NOT_WORDS.lines().collect();
    let mut loose = Vec::new();
    for (file, source) in sources() {
        if FULLY.iter().any(|fully| file.starts_with(fully)) {
            let words = rust::texts(&source).loose.into_iter();
            let words = words.filter(|words| !known.contains(&words.replace('\n', "\\n")[..]));
            loose.extend(words.map(|words| format!("{file}: {words}")));
        }
    }
    assert!(
        loose.is_empty(),
        "Put these texts in tr!(...), or in crates/oryn-words/tests/texts/not_words.txt when \
         nobody sees them:\n{}",
        loose.join("\n")
    );
}

#[test]
fn every_hole_in_a_text_has_a_value() {
    for (file, text) in texts() {
        let one = holes(&text.text);
        let all: BTreeSet<_> = one
            .iter()
            .cloned()
            .chain(text.many.iter().flat_map(|m| holes(m)))
            .collect();
        assert_eq!(all, text.names, "{file}: {}", text.text);
        assert!(text.many.is_none_or(|many| holes(&many) == text.names));
    }
}

#[test]
fn the_catalogues_have_the_texts_that_oryn_has() {
    let texts = texts();
    for (language, path, catalogue) in catalogues() {
        let right = brought_up_to_date(&catalogue, &texts);
        if std::env::var_os(UPDATE).is_some() {
            fs::write(&path, write::written(&right)).expect("the catalogue is written");
            continue;
        }
        let key = |entry: &Entry| {
            (
                entry.text.clone(),
                entry.context.clone(),
                entry.many.clone(),
            )
        };
        let (there, wanted): (BTreeSet<_>, BTreeSet<_>) = (
            catalogue.entries.iter().map(key).collect(),
            right.entries.iter().map(key).collect(),
        );
        let (new, gone): (Vec<_>, Vec<_>) = (
            wanted.difference(&there).collect(),
            there.difference(&wanted).collect(),
        );
        assert!(
            new.is_empty() && gone.is_empty(),
            "Run {UPDATE}=1 cargo test -p oryn-words, and translate what is new if you can.\n\
             New for {}: {new:#?}\nGone: {gone:#?}",
            language.name(),
        );
    }
}

#[test]
fn a_translation_has_the_holes_of_its_text_and_all_forms() {
    for (language, _, catalogue) in catalogues() {
        for entry in &catalogue.entries {
            let text = &entry.text;
            let wanted = if entry.many.is_some() {
                forms(&catalogue)
            } else {
                1
            };
            assert_eq!(entry.words.len(), wanted, "{text}");
            let empty = entry.words.iter().filter(|words| words.is_empty()).count();
            assert!(
                empty == 0 || empty == wanted,
                "{text} has only some of its forms"
            );
            let holes_there = holes(entry.many.as_ref().unwrap_or(text));
            for words in entry.words.iter().filter(|words| !words.is_empty()) {
                let own = holes(words);
                let missing: Vec<_> = holes_there.difference(&own).collect();
                assert!(own.is_subset(&holes_there), "{}: {words}", language.name());
                assert!(
                    missing.iter().all(|name| *name == "trash"),
                    "{}: {words}",
                    language.name()
                );
                let ends = |text: &str| text.chars().next_back().filter(|c| ".:…".contains(*c));
                assert_eq!(ends(words), ends(text), "{}: {words}", language.name());
            }
        }
    }
}
