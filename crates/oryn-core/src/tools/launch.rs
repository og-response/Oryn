use oryn_words::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

pub fn split_command(text: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_word = true;
            }
            None if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            None => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err(tr!("Missing closing quote.").into());
    }
    if in_word {
        words.push(word);
    }
    match words.first() {
        Some(first) if !first.is_empty() => Ok(words),
        _ => Err(tr!("Enter a command.").into()),
    }
}

pub fn remember(recent: &mut Vec<String>, app: &str) {
    let app = app.trim();
    if app.is_empty() {
        return;
    }
    recent.retain(|r| r != app);
    recent.insert(0, app.to_string());
    recent.truncate(8);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn current_is_mac_on_a_mac() {
        assert_eq!(Os::current(), Os::Mac);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn current_is_windows_on_windows() {
        assert_eq!(Os::current(), Os::Windows);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn current_is_linux_elsewhere() {
        assert_eq!(Os::current(), Os::Linux);
    }

    #[test]
    fn split_separates_words_on_any_spaces() {
        assert_eq!(split_command("code -w").unwrap(), words(&["code", "-w"]));
        assert_eq!(
            split_command("  vim \t -u  NONE ").unwrap(),
            words(&["vim", "-u", "NONE"])
        );
    }

    #[test]
    fn split_groups_quoted_text_and_drops_the_quotes() {
        assert_eq!(
            split_command(r#""C:\Program Files\Sublime Text\subl.exe" -w"#).unwrap(),
            words(&[r"C:\Program Files\Sublime Text\subl.exe", "-w"])
        );
        assert_eq!(
            split_command("'my app' x").unwrap(),
            words(&["my app", "x"])
        );
    }

    #[test]
    fn split_keeps_backslashes_as_they_are() {
        assert_eq!(
            split_command(r"C:\tools\ed.exe --name a\b").unwrap(),
            words(&[r"C:\tools\ed.exe", "--name", r"a\b"])
        );
    }

    #[test]
    fn split_keeps_an_empty_quoted_argument() {
        assert_eq!(
            split_command(r#"ed "" x"#).unwrap(),
            words(&["ed", "", "x"])
        );
    }

    #[test]
    fn split_rejects_blank_text() {
        assert!(split_command("").is_err());
        assert!(split_command("   ").is_err());
        assert!(split_command(r#""""#).is_err());
    }

    #[test]
    fn split_rejects_an_unclosed_quote() {
        assert_eq!(
            split_command(r#""C:\Program Files\x.exe -w"#).unwrap_err(),
            "Missing closing quote."
        );
        assert!(split_command("'abc").is_err());
    }

    #[test]
    fn remember_puts_the_app_first_without_duplicates() {
        let mut recent = words(&["b", "a"]);
        remember(&mut recent, "a");
        assert_eq!(recent, words(&["a", "b"]));
        remember(&mut recent, "  c  ");
        assert_eq!(recent, words(&["c", "a", "b"]));
    }

    #[test]
    fn remember_ignores_a_blank_app() {
        let mut recent = words(&["a"]);
        remember(&mut recent, "   ");
        assert_eq!(recent, words(&["a"]));
    }

    #[test]
    fn remember_keeps_the_eight_newest_apps() {
        let mut recent = Vec::new();
        for n in 1..=10 {
            remember(&mut recent, &format!("app{n}"));
        }
        assert_eq!(recent.len(), 8);
        assert_eq!(recent.first().map(String::as_str), Some("app10"));
        assert_eq!(recent.last().map(String::as_str), Some("app3"));
    }
}
