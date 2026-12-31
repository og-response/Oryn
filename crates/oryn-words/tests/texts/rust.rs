use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Text(String),
    Sign(char),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub context: String,
    pub text: String,
    pub many: Option<String>,
    pub names: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub struct Found {
    pub texts: Vec<Text>,
    pub loose: Vec<String>,
}

const NOT_SHOWN: &[&str] = &[
    "assert",
    "assert_eq",
    "assert_ne",
    "cfg",
    "debug_assert",
    "env",
    "expect",
    "include_bytes",
    "include_str",
    "note",
    "panic",
    "unreachable",
];

pub fn texts(source: &str) -> Found {
    let tokens = shipped(tokens(source));
    let mut found = Found::default();
    let mut calls: Vec<String> = Vec::new();
    let mut taken = BTreeSet::new();
    for at in 0..tokens.len() {
        match &tokens[at] {
            Token::Sign('(' | '[' | '{') => {
                let before = tokens[..at].iter().rev().find(|t| **t != Token::Sign('!'));
                calls.push(match before {
                    Some(Token::Name(name)) => name.clone(),
                    _ => String::new(),
                });
                let call = calls.last().map_or("", String::as_str);
                let macros = at > 1 && tokens[at - 1] == Token::Sign('!');
                if macros && (call == "tr" || call == "later") {
                    found.texts.extend(translated(&tokens, at + 1, &mut taken));
                }
            }
            Token::Sign(')' | ']' | '}') => {
                calls.pop();
            }
            Token::Text(text)
                if !taken.contains(&at)
                    && is_prose(text)
                    && !calls.iter().any(|call| NOT_SHOWN.contains(&&call[..])) =>
            {
                found.loose.push(text.clone());
            }
            _ => {}
        }
    }
    found
}

fn translated(tokens: &[Token], start: usize, taken: &mut BTreeSet<usize>) -> Option<Text> {
    let text_at = |at: usize| match tokens.get(at) {
        Some(Token::Text(text)) => Some(text.clone()),
        _ => None,
    };
    let text = text_at(start)?;
    taken.insert(start);
    let many = text_at(start + 2);
    taken.extend(many.is_some().then_some(start + 2));
    let mut found = Text {
        context: String::new(),
        text,
        many,
        names: BTreeSet::new(),
    };
    let mut depth = 0;
    for at in start..tokens.len() {
        match &tokens[at] {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') if depth == 0 => break,
            Token::Sign(')' | ']' | '}') => depth -= 1,
            Token::Name(name)
                if depth == 0
                    && tokens[at - 1] == Token::Sign(',')
                    && tokens.get(at + 1) == Some(&Token::Sign('=')) =>
            {
                if name == "context" {
                    found.context = text_at(at + 2)?;
                    taken.insert(at + 2);
                } else {
                    found.names.insert(name.clone());
                }
            }
            _ => {}
        }
    }
    Some(found)
}

fn is_prose(text: &str) -> bool {
    let (mut plain, mut depth) = (String::new(), 0);
    for letter in text.chars() {
        match letter {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ if depth == 0 => plain.push(letter),
            _ => {}
        }
    }
    let words = plain.split_whitespace();
    let words = words.filter(|word| {
        let word = word.trim_matches(|c: char| c.is_ascii_punctuation());
        word.chars().count() > 1 && word.chars().all(|c| c.is_alphabetic() || c == '\'')
    });
    let mut letters = plain.chars();
    let capital = letters.next().is_some_and(char::is_uppercase)
        && letters.next().is_some_and(char::is_lowercase);
    capital || words.count() > 1 || text.starts_with(' ') && plain.trim().len() > 1
}

fn shipped(tokens: Vec<Token>) -> Vec<Token> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        let is_attribute = tokens[at] == Token::Sign('#')
            && matches!(tokens.get(at + 1), Some(Token::Sign('[' | '!')));
        if !is_attribute {
            out.push(tokens[at].clone());
            at += 1;
            continue;
        }
        let end = after_group(&tokens, at);
        let test = [
            Token::Name("cfg".into()),
            Token::Sign('('),
            Token::Name("test".into()),
        ];
        let is_test = tokens[at..end].windows(3).any(|three| three == test);
        at = end;
        while is_test && at < tokens.len() {
            match tokens[at] {
                Token::Sign(';') => {
                    at += 1;
                    break;
                }
                Token::Sign('{') => {
                    at = after_group(&tokens, at);
                    break;
                }
                _ => at += 1,
            }
        }
    }
    out
}

fn after_group(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0;
    for (at, token) in tokens.iter().enumerate().skip(start) {
        match token {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

fn tokens(source: &str) -> Vec<Token> {
    let letters: Vec<char> = source.chars().collect();
    let (mut out, mut at) = (Vec::new(), 0);
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    while let Some(&letter) = letters.get(at) {
        let next = letters.get(at + 1).copied().unwrap_or_default();
        match letter {
            '/' if next == '/' => at = to(&letters, at, "\n"),
            '/' if next == '*' => at = to(&letters, at + 2, "*/"),
            '"' => {
                let (text, end) = quoted(&letters, at + 1);
                out.push(Token::Text(text));
                at = end;
            }
            'r' | 'b' if raw_hashes(&letters, at).is_some() => {
                let (start, hashes) = raw_hashes(&letters, at).unwrap_or_default();
                let end = to(&letters, start, &format!("\"{}", "#".repeat(hashes)));
                let text = &letters[start..end - hashes - 1];
                out.push(Token::Text(text.iter().collect()));
                at = end;
            }
            '\'' if next == '\\' => at = to(&letters, at + 3, "'"),
            '\'' if letters.get(at + 2) == Some(&'\'') => at += 3,
            c if is_name(c) => {
                let end = letters[at..].iter().position(|&c| !is_name(c));
                let end = end.map_or(letters.len(), |end| at + end);
                out.push(Token::Name(letters[at..end].iter().collect()));
                at = end;
            }
            c => {
                if !c.is_whitespace() {
                    out.push(Token::Sign(c));
                }
                at += 1;
            }
        }
    }
    out
}

fn raw_hashes(letters: &[char], at: usize) -> Option<(usize, usize)> {
    let rest = &letters[at..];
    let rest = rest
        .strip_prefix(&['b'])
        .unwrap_or(rest)
        .strip_prefix(&['r'])?;
    let hashes = rest.iter().take_while(|&&c| c == '#').count();
    let start = letters.len() - rest.len() + hashes;
    (letters.get(start) == Some(&'"')).then_some((start + 1, hashes))
}

fn to(letters: &[char], start: usize, end: &str) -> usize {
    let end: Vec<char> = end.chars().collect();
    let mut places = start..letters.len();
    let found = places.find(|&at| letters[at..].starts_with(&end));
    found.map_or(letters.len(), |at| at + end.len())
}

fn quoted(letters: &[char], mut at: usize) -> (String, usize) {
    let mut text = String::new();
    while let Some(&letter) = letters.get(at) {
        at += 1;
        match letter {
            '"' => break,
            '\\' => {
                let escaped = letters.get(at).copied().unwrap_or_default();
                at += 1;
                match escaped {
                    'n' => text.push('\n'),
                    '\n' => {
                        while letters.get(at).is_some_and(|c| c.is_whitespace()) {
                            at += 1;
                        }
                    }
                    'u' => {
                        let end = to(letters, at, "}");
                        let code: String = letters[at + 1..end - 1].iter().collect();
                        let code = u32::from_str_radix(&code, 16).ok();
                        text.extend(code.and_then(char::from_u32));
                        at = end;
                    }
                    other => text.push(other),
                }
            }
            _ => text.push(letter),
        }
    }
    (text, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_of_a_file_are_found_with_all_that_goes_with_them() {
        let source = r##"
            fn show<'a>(c: char) {
                // tr!("in a note")
                tr!("Cancel");
                tr!("Made {name}", context = "folder", name = f("a", tr!("inner")));
                tr!(
                    "One {a}",
                    "{count} {a}", count = 3, a = '"',
                );
                later!("On \
                    two lines \u{201c}so\u{201d}");
            }
            #[cfg(test)]
            mod tests { fn a() { tr!("only in a test"); "Loose words" } }
            fn after() { tr!(r#"a "raw" one"#) }
        "##;
        let found = texts(source);
        let shown: Vec<_> = found
            .texts
            .iter()
            .map(|t| (&t.text[..], &t.context[..]))
            .collect();
        assert_eq!(
            shown,
            [
                ("Cancel", ""),
                ("Made {name}", "folder"),
                ("inner", ""),
                ("One {a}", ""),
                ("On two lines “so”", ""),
                (r#"a "raw" one"#, ""),
            ]
        );
        assert_eq!(found.texts[3].many.as_deref(), Some("{count} {a}"));
        let names: Vec<_> = found.texts[3].names.iter().collect();
        assert_eq!(names, ["a", "count"]);
        assert!(found.loose.is_empty(), "{:?}", found.loose);
    }

    #[test]
    fn words_that_nobody_can_translate_are_found() {
        let source = r#"
            #[doc = "Not these words"]
            fn a() {
                say("Two words");
                say("Word");
                say(format!("{name} is here"));
                say(" to it");
                say("cmd-shift-n"); say(".tar.gz"); say("mode={}\n"); say("{a} {b}");
                x.expect("it is there");
                note(format_args!("for the log only"));
            }
        "#;
        assert_eq!(
            texts(source).loose,
            ["Two words", "Word", "{name} is here", " to it"]
        );
    }
}
