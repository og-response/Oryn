use crate::po::Catalogue;

pub fn written(catalogue: &Catalogue) -> String {
    let mut out = String::from("msgid \"\"\nmsgstr \"\"\n");
    for line in catalogue.head.split_inclusive('\n') {
        out += &format!("{}\n", quoted(line));
    }
    for entry in &catalogue.entries {
        out += &format!("\n#: {}\n", entry.file);
        if !entry.context.is_empty() {
            out += &format!("msgctxt {}\n", quoted(&entry.context));
        }
        out += &format!("msgid {}\n", quoted(&entry.text));
        let Some(many) = &entry.many else {
            let words = entry.words.first().map_or("", String::as_str);
            out += &format!("msgstr {}\n", quoted(words));
            continue;
        };
        out += &format!("msgid_plural {}\n", quoted(many));
        for (form, words) in entry.words.iter().enumerate() {
            out += &format!("msgstr[{form}] {}\n", quoted(words));
        }
    }
    out
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for letter in text.chars() {
        match letter {
            '\n' => out += "\\n",
            '"' | '\\' => out.extend(['\\', letter]),
            _ => out.push(letter),
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::po::Entry;

    #[test]
    fn what_is_written_is_read_the_same() {
        let catalogue = Catalogue {
            head: "Language: xx\nPlural-Forms: nplurals=2;\n".into(),
            entries: vec![
                Entry {
                    file: "a.rs".into(),
                    text: "Such as C:\\Work, \"so\"\n".into(),
                    words: vec!["Так".into()],
                    ..Entry::default()
                },
                Entry {
                    file: "b.rs".into(),
                    context: "menu".into(),
                    text: "{count} item".into(),
                    many: Some("{count} items".into()),
                    words: vec!["a".into(), String::new()],
                },
            ],
        };
        assert_eq!(Catalogue::read(&written(&catalogue)), Ok(catalogue.clone()));
        assert!(catalogue.entries[0].is_done() && !catalogue.entries[1].is_done());
    }
}
