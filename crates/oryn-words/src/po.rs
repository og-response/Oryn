#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub file: String,
    pub context: String,
    pub text: String,
    pub many: Option<String>,
    pub words: Vec<String>,
}

impl Entry {
    pub fn is_done(&self) -> bool {
        !self.words.is_empty() && self.words.iter().all(|words| !words.is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    pub head: String,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Copy)]
enum Field {
    Context,
    Text,
    Many,
    Words,
}

impl Catalogue {
    pub fn read(source: &str) -> Result<Catalogue, String> {
        let mut entries = Vec::new();
        let (mut entry, mut field) = (Entry::default(), None);
        for (index, line) in source.lines().chain([""]).enumerate() {
            let wrong = |why: &str| format!("line {}: {why}", index + 1);
            let line = line.trim();
            if line.is_empty() {
                if field.take().is_some() {
                    entries.push(std::mem::take(&mut entry));
                }
                continue;
            }
            if let Some(note) = line.strip_prefix('#') {
                if let Some(file) = note.strip_prefix(':') {
                    entry.file = file.trim().into();
                }
                continue;
            }
            let start = line.find('"').ok_or_else(|| wrong("no text in quotes"))?;
            let (word, quoted) = line.split_at(start);
            let next = match word.trim() {
                "" => field.ok_or_else(|| wrong("a text of nothing"))?,
                "msgctxt" => Field::Context,
                "msgid" => Field::Text,
                "msgid_plural" => Field::Many,
                "msgstr" => Field::Words,
                form if form == format!("msgstr[{}]", entry.words.len()) => Field::Words,
                other => return Err(wrong(&format!("{other} is not known here"))),
            };
            let text = unquoted(quoted).ok_or_else(|| wrong("the quotes do not match"))?;
            if !word.trim().is_empty() {
                match next {
                    Field::Many => entry.many = Some(String::new()),
                    Field::Words => entry.words.push(String::new()),
                    Field::Context | Field::Text => {}
                }
            }
            field = Some(next);
            let into = match next {
                Field::Context => Some(&mut entry.context),
                Field::Text => Some(&mut entry.text),
                Field::Many => entry.many.as_mut(),
                Field::Words => entry.words.last_mut(),
            };
            into.into_iter().for_each(|into| into.push_str(&text));
        }
        let head = match entries.first_mut() {
            Some(first) if first.text.is_empty() => entries.remove(0).words.concat(),
            _ => return Err("it does not start with its head".into()),
        };
        Ok(Catalogue { head, entries })
    }
}

fn unquoted(text: &str) -> Option<String> {
    let mut letters = text.strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut out = String::new();
    while let Some(letter) = letters.next() {
        out.push(match letter {
            '"' => return None,
            '\\' => match letters.next()? {
                'n' => '\n',
                other @ ('"' | '\\') => other,
                _ => return None,
            },
            _ => letter,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "msgid \"\"\nmsgstr \"\"\n\"Language: xx\\n\"\n";

    fn read(body: &str) -> Result<Vec<Entry>, String> {
        Catalogue::read(&format!("{HEAD}{body}")).map(|found| found.entries)
    }

    #[test]
    fn a_text_may_go_on_in_the_next_line_and_notes_are_left_out() {
        let found = read("\n# by hand\n#, fuzzy\nmsgid \"One \"\n\"two\"\nmsgstr \"\"\n\"три\"\n");
        let entry = &found.expect("a catalogue")[0];
        assert_eq!(
            (&entry.text[..], &entry.words[..]),
            ("One two", &["три".to_string()][..])
        );
    }

    #[test]
    fn a_broken_file_says_which_line_is_wrong() {
        for (body, why) in [
            ("\nmsgid One", "line 5: no text in quotes"),
            ("\n\"One\"", "line 5: a text of nothing"),
            ("\nmsgid \"One", "line 5: the quotes do not match"),
            ("\nmsgid \"a\"b\"", "line 5: the quotes do not match"),
            ("\nmsgid \"\\x\"", "line 5: the quotes do not match"),
            ("\nmsgstr[1] \"a\"", "line 5: msgstr[1] is not known here"),
        ] {
            assert_eq!(read(body), Err(why.to_string()), "{body}");
        }
        let headless = Catalogue::read("msgid \"a\"\nmsgstr \"b\"\n");
        assert_eq!(headless, Err("it does not start with its head".into()));
        assert!(Catalogue::read("").is_err());
    }
}
