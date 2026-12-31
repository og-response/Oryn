use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use zeroize::Zeroizing;

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Arc<Zeroizing<String>>);

impl Secret {
    pub fn new(text: &str) -> Secret {
        Secret(Arc::new(Zeroizing::new(text.into())))
    }

    pub fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seal {
    Passphrase(Secret),
    Keys { text: String, folder: PathBuf },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unseal {
    Passphrase(Secret),
    KeyFile { path: String, folder: PathBuf },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Passphrase,
    KeyFile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked {
    pub archive: PathBuf,
    pub entry: Option<String>,
}

pub(crate) fn is_sealed(name: &str) -> bool {
    opened(name).is_some()
}

pub(crate) fn opened(name: &str) -> Option<&str> {
    let (stem, ending) = name.split_at_checked(name.len().checked_sub(4)?)?;
    let is = ending.eq_ignore_ascii_case(".age") && !stem.is_empty();
    is.then_some(stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_ending_tells_an_encrypted_file() {
        for (name, right) in [
            ("a.txt.age", Some("a.txt")),
            ("a.AGE", Some("a")),
            ("é.age", Some("é")),
            (".age", None),
            ("a.page", None),
            ("ééé", None),
            ("age", None),
        ] {
            assert_eq!(opened(name), right, "{name}");
            assert_eq!(is_sealed(name), right.is_some());
        }
    }

    #[test]
    fn a_secret_is_never_written_out() {
        let with = Seal::Passphrase(Secret::new("open sesame"));
        assert_eq!(format!("{with:?}"), "Passphrase(Secret)");
    }
}
