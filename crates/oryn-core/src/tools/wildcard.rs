//! A word that a user searches a name for, with `*`, `?` and `[ ]` as in a shell.

/// The regular expression for one word. A plain word is a part of the name. One
/// with `*`, `?` or `[` is a pattern for the whole name, and one with brackets
/// alone may also be a part of it as it is written.
pub fn regex(word: &str) -> String {
    let plain = regex::escape(word);
    let any = word.contains(['*', '?']);
    if !any && !word.contains('[') {
        return plain;
    }
    let whole = format!("^(?s:{})$", pattern(&word.chars().collect::<Vec<char>>()));
    if any {
        whole
    } else {
        format!("{whole}|{plain}")
    }
}

fn pattern(chars: &[char]) -> String {
    let (mut out, mut at) = (String::new(), 0);
    while let Some(&c) = chars.get(at) {
        let rest = &chars[at..];
        let (part, taken) = match c {
            '*' => (".*".into(), 1),
            '?' => (".".into(), 1),
            '[' => set(rest).unwrap_or_else(|| (escape(c), 1)),
            '{' => choice(rest).unwrap_or_else(|| (escape(c), 1)),
            '\\' if rest.len() > 1 => (escape(rest[1]), 2),
            _ => (escape(c), 1),
        };
        out += &part;
        at += taken;
    }
    out
}

fn escape(c: char) -> String {
    regex::escape(c.encode_utf8(&mut [0; 4]))
}

/// One of the letters in brackets, such as "[a-c]", or none of them after "!" or
/// "^". Returns how many characters it takes, or nothing if it is no such set.
fn set(chars: &[char]) -> Option<(String, usize)> {
    let not = matches!(chars.get(1), Some('!' | '^'));
    let start = 1 + usize::from(not);
    // A "]" that comes first is one of the letters.
    let end = (start + 1..chars.len()).find(|&i| chars[i] == ']')?;
    let mut out = String::from(if not { "[^" } else { "[" });
    let mut letters = &chars[start..end];
    while let Some(&first) = letters.first() {
        out += &escape(first);
        let mut taken = 1;
        if let [_, '-', last, ..] = letters {
            if *last < first {
                return None;
            }
            out += "-";
            out += &escape(*last);
            taken = 3;
        }
        letters = &letters[taken..];
    }
    Some((out + "]", end + 1))
}

/// One of the patterns in braces, such as "{jpg,png}".
fn choice(chars: &[char]) -> Option<(String, usize)> {
    let (mut depth, mut start, mut parts) = (0, 1, Vec::new());
    for (i, c) in chars.iter().enumerate() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 || (depth == 1 && *c == ',') {
            parts.push(pattern(&chars[start..i]));
            start = i + 1;
        }
        if depth == 0 {
            return Some((format!("(?:{})", parts.join("|")), i + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_fits_the_names_that_it_would_in_a_shell() {
        for (word, fits, not) in [
            ("a.b", "xa.by", "aXb"),
            ("*.rs", "main.rs", "main.rs2"),
            ("*.{jpg,p?g}", "a.png", "a.gif"),
            ("*{a,{b,c}d}", "xcd", "xc"),
            ("?.txt", "č.txt", "čč.txt"),
            ("[a-c]?", "b1", "d1"),
            ("[!a-c]?", "d1", "b1"),
            ("[^a]?", "b1", "a1"),
            ("*[]]", "a]", "a["),
            ("[a-]?", "-1", "b1"),
            ("*[", "a[", "a"),
            ("*[c-a]", "x[c-a]", "xb"),
            ("*{a", "x{a", "xa"),
            (r"\**", "*a", "ba"),
            ("*.t+t", "a.t+t", "a.ttt"),
            ("a*b", "a\nb", "ab\n"),
            ("[1]", "x[1]y", "x1y"),
            ("[&&~~-]?", "&1", "a1"),
        ] {
            let re = regex::Regex::new(&regex(word)).unwrap();
            assert!(re.is_match(fits), "{word} {fits}: {re}");
            assert!(!re.is_match(not), "{word} {not}: {re}");
        }
    }
}
