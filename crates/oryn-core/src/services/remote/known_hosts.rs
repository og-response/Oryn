//! The keys of servers in known_hosts, read as OpenSSH reads them.

use anyhow::{Context, Result};
use aws_lc_rs::hmac;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use oryn_words::tr;
use std::fs::{DirBuilder, OpenOptions};
use std::io::{Error, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const SSH_PORT: u16 = 22;

struct Known {
    line: usize,
    key: Vec<u8>,
}

/// What the file says about one server.
pub struct KnownHosts {
    path: PathBuf,
    host: String,
    keys: Vec<Known>,
    /// Keys under the name without the port. They count only when they match, and only while there
    /// are none for the port.
    portless: Vec<Known>,
    revoked: Vec<Known>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Same,
    Nothing,
    /// The line has another key.
    Other(usize),
    /// The line says that this key must not be used any more.
    Revoked(usize),
}

impl KnownHosts {
    pub fn load(path: &Path, host: &str, port: u16) -> Result<Self> {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => {
                return Err(error)
                    .with_context(|| tr!("Failed to read {file}", file = path.display()))
            }
        };
        let bare = host.trim_matches(['[', ']']).to_ascii_lowercase();
        let mut found = Self {
            path: path.to_path_buf(),
            host: match port {
                SSH_PORT => bare.clone(),
                _ => format!("[{bare}]:{port}"),
            },
            keys: Vec::new(),
            portless: Vec::new(),
            revoked: Vec::new(),
        };
        for (index, line) in text.lines().enumerate() {
            let Some((marker, names, key)) = parts(line) else {
                continue;
            };
            let exact = names_match(names, &found.host);
            if !exact && !names_match(names, &bare) {
                continue;
            }
            let list = match marker {
                Some("@revoked") => &mut found.revoked,
                Some(_) => continue,
                None if exact => &mut found.keys,
                None => &mut found.portless,
            };
            list.push(Known {
                line: index + 1,
                key,
            });
        }
        Ok(found)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Forgets the keys whose kind is not in `kinds`: a server cannot be asked for them, so the key it
    /// shows instead is no sign of a change.
    pub fn keep_kinds(&mut self, kinds: &[&str]) {
        self.keys.retain(|known| kinds.contains(&kind(&known.key)));
    }

    pub fn has_keys(&self) -> bool {
        !self.keys.is_empty()
    }

    pub fn has_kind(&self, name: &str) -> bool {
        let keys = if self.keys.is_empty() {
            &self.portless
        } else {
            &self.keys
        };
        keys.iter().any(|known| kind(&known.key) == name)
    }

    pub fn find(&self, key: &[u8]) -> Found {
        let line_of = |list: &[Known]| list.iter().find(|k| k.key == key).map(|k| k.line);
        if let Some(line) = line_of(&self.revoked) {
            return Found::Revoked(line);
        }
        if line_of(&self.keys).is_some() {
            return Found::Same;
        }
        let same_kind = self.keys.iter().find(|k| kind(&k.key) == kind(key));
        match same_kind.or(self.keys.first()) {
            Some(other) => Found::Other(other.line),
            None if line_of(&self.portless).is_some() => Found::Same,
            None => Found::Nothing,
        }
    }

    /// Adds one line at the end and leaves all others as they are.
    pub fn add(&self, key: &[u8]) -> std::io::Result<()> {
        // These would make more of the line than one name. No real host has them.
        let odd = |c: char| c.is_whitespace() || c.is_control() || ",*?!|#@".contains(c);
        if self.host.contains(odd) {
            return Err(Error::new(ErrorKind::InvalidInput, "Not a host name"));
        }
        if let Some(folder) = self.path.parent() {
            let mut builder = DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(folder)?;
        }
        let mut options = OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&self.path)?;
        let mut old = Vec::new();
        file.read_to_end(&mut old)?;
        let start = match old.last() {
            None | Some(b'\n') => "",
            Some(_) => "\n",
        };
        let line = format!(
            "{start}{} {} {}\n",
            self.host,
            kind(key),
            STANDARD.encode(key)
        );
        file.write_all(line.as_bytes())
    }
}

/// The kind that a key itself names at its start, after the length of the name.
pub fn kind(key: &[u8]) -> &str {
    key.split_first_chunk::<4>()
        .and_then(|(length, rest)| rest.get(..u32::from_be_bytes(*length) as usize))
        .and_then(|name| std::str::from_utf8(name).ok())
        .unwrap_or_default()
}

/// The marker, the names and the key of a line. Comments and lines that cannot be read give none.
fn parts(line: &str) -> Option<(Option<&str>, &str, Vec<u8>)> {
    let mut words = line
        .split([' ', '\t', '\r'])
        .filter(|word| !word.is_empty())
        .peekable();
    let marker = words.next_if(|word| word.starts_with('@'));
    let names = words.next().filter(|names| !names.starts_with('#'))?;
    let kind_word = words.next()?;
    let key = STANDARD.decode(words.next()?).ok()?;
    // A key that is marked as revoked stays so, whatever the word before it says.
    (marker.is_some() || kind_word == kind(&key)).then_some((marker, names, key))
}

fn names_match(names: &str, host: &str) -> bool {
    if let Some(hashed) = names.strip_prefix("|1|") {
        return hash_matches(hashed, host).unwrap_or(false);
    }
    let mut matched = false;
    for name in names.split(',') {
        let name = name.to_ascii_lowercase();
        match name.strip_prefix('!') {
            Some(not) if pattern_matches(not.as_bytes(), host.as_bytes()) => return false,
            Some(_) => {}
            None => matched |= pattern_matches(name.as_bytes(), host.as_bytes()),
        }
    }
    matched
}

/// `salt|hash`, which `ssh-keygen -H` and `HashKnownHosts` write in place of a name.
fn hash_matches(hashed: &str, host: &str) -> Option<bool> {
    let (salt, hash) = hashed.split_once('|')?;
    let salt = STANDARD.decode(salt).ok()?;
    let hash = STANDARD.decode(hash).ok()?;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &salt);
    Some(hmac::verify(&key, host.as_bytes(), &hash).is_ok())
}

/// `*` and `?` as in a shell. Only the last `*` is tried again, so that a line with many of them does
/// not take for ever.
fn pattern_matches(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star = None;
    while t < text.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(c) if *c == b'?' || *c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => {
                let Some((at, skipped)) = star else {
                    return false;
                };
                star = Some((at, skipped + 1));
                p = at + 1;
                t = skipped + 1;
            }
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    const ED25519: &str = "AAAAC3NzaC1lZDI1NTE5AAAAICcovRbOqbHEg8V6s1UVEc9iKTAScRjg+UWxpdlE0+j6";
    const OTHER_ED25519: &str =
        "AAAAC3NzaC1lZDI1NTE5AAAAIJMe3OKEmNpfV1pXk/M0PxaPmeo4cld2xZmn0U15NFjc";
    const ECDSA: &str = "AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBCgQooy9vrvhyCWNFrgdrbSMkbytO9MeK+KSR3pawLIjCK2WOMCQljDeBYq74TXxYnPAizkh5e5RYzeVRADdZAY=";
    /// `[files.example]:2222`, as `ssh-keygen -H` writes it.
    const HASHED: &str = "|1|ev8gx3MgrAOE1KSe6SQp+t2GS7c=|PE1I3N79Vg3UXe7ILhlKQs8kS0M=";

    fn raw(key: &str) -> Vec<u8> {
        STANDARD.decode(key).unwrap()
    }

    fn find(text: &str, host: &str, port: u16, key: &str) -> Found {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("known_hosts");
        std::fs::write(&file, text).unwrap();
        KnownHosts::load(&file, host, port).unwrap().find(&raw(key))
    }

    #[test]
    fn names_match_as_in_openssh() {
        for (names, host, port, found) in [
            ("files.example", "files.example", 22, true),
            ("files.example", "FILES.example", 22, true),
            ("a.example,files.example", "files.example", 22, true),
            ("*.example", "files.example", 22, true),
            ("file?.example", "files.example", 22, true),
            ("*.example,!files.example", "files.example", 22, false),
            ("files.example", "files.example.org", 22, false),
            ("[files.example]:2222", "files.example", 2222, true),
            ("[files.example]:2222", "files.example", 22, false),
            ("[files.example]:2222", "files.example", 2223, false),
            ("files.example", "files.example", 2222, true),
            ("[::1]:2222", "::1", 2222, true),
            ("[::1]:2222", "[::1]", 2222, true),
            (HASHED, "files.example", 2222, true),
            (HASHED, "files.example", 22, false),
            ("|1|broken", "files.example", 22, false),
        ] {
            let text = format!("{names} ssh-ed25519 {ED25519} a comment\r\n");
            let expected = if found { Found::Same } else { Found::Nothing };
            let got = find(&text, host, port, ED25519);
            assert_eq!(got, expected, "{names} for {host} at {port}");
        }
    }

    #[test]
    fn patterns_match_as_in_a_shell() {
        for (pattern, text, matches) in [
            ("", "", true),
            ("*", "", true),
            ("a*", "a", true),
            ("*a*b", "xaxbxb", true),
            ("*a*b", "xaxbx", false),
            ("a*b?d", "axxbbcd", true),
            ("?", "", false),
            ("a", "ab", false),
        ] {
            let got = pattern_matches(pattern.as_bytes(), text.as_bytes());
            assert_eq!(got, matches, "{pattern:?} {text:?}");
        }
        let many = "*a".repeat(60) + "b";
        assert!(!pattern_matches(
            many.as_bytes(),
            "a".repeat(250).as_bytes()
        ));
    }

    #[test]
    fn a_line_is_read_word_by_word_as_in_openssh() {
        let line = |text: String| find(&text, "h", 22, ED25519);
        assert_eq!(
            line(format!(" \th\tssh-ed25519  {ED25519}\tx")),
            Found::Same
        );
        assert_eq!(line(format!("h ssh-ed25519 {ED25519}\r")), Found::Same);
        assert_eq!(line(format!("h ssh-rsa {ED25519}")), Found::Nothing);
        assert_eq!(
            line(format!("h\u{a0}x ssh-ed25519 {ED25519}")),
            Found::Nothing
        );
        assert_eq!(
            line(format!("h\u{a0}ssh-ed25519 {ED25519} {ED25519}")),
            Found::Nothing
        );
        let revoked = format!("@revoked h ssh-rsa {ED25519}");
        assert_eq!(line(revoked), Found::Revoked(1));
    }

    #[test]
    fn another_key_is_a_change_with_its_line() {
        let text = format!(
            "# mine\n\nh ecdsa-sha2-nistp256 {ECDSA}\nh ssh-ed25519 {OTHER_ED25519}\nbroken\n"
        );
        assert_eq!(find(&text, "h", 22, ED25519), Found::Other(4));
        assert_eq!(find(&text, "h", 22, ECDSA), Found::Same);
        let hashed = format!("{HASHED} ssh-ed25519 {OTHER_ED25519}\n");
        let found = find(&hashed, "files.example", 2222, ED25519);
        assert_eq!(found, Found::Other(1));
    }

    #[test]
    fn a_name_without_the_port_never_makes_a_change() {
        let text = format!("h ssh-ed25519 {OTHER_ED25519}\n");
        assert_eq!(find(&text, "h", 2222, ED25519), Found::Nothing);
        assert_eq!(find(&text, "h", 2222, OTHER_ED25519), Found::Same);
        let both = format!("{text}[h]:2222 ssh-ed25519 {ED25519}\n");
        assert_eq!(find(&both, "h", 2222, OTHER_ED25519), Found::Other(2));
    }

    #[test]
    fn a_revoked_key_is_refused_and_a_key_of_an_authority_is_no_key_of_the_server() {
        let text = format!("h ssh-ed25519 {ED25519}\n@revoked * ssh-ed25519 {ED25519}\n");
        assert_eq!(find(&text, "h", 22, ED25519), Found::Revoked(2));
        assert_eq!(find(&text, "h", 2222, ED25519), Found::Revoked(2));
        let text = format!("@cert-authority h ssh-ed25519 {OTHER_ED25519}\n");
        assert_eq!(find(&text, "h", 22, ED25519), Found::Nothing);
    }

    #[test]
    fn a_kind_that_cannot_be_asked_for_is_no_change() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("known_hosts");
        std::fs::write(&file, format!("h ssh-ed25519 {ED25519}\n")).unwrap();
        let mut known = KnownHosts::load(&file, "h", 22).unwrap();
        assert!(known.has_kind("ssh-ed25519") && !known.has_kind("ssh-rsa"));
        assert_eq!(known.find(&raw(ECDSA)), Found::Other(1));
        known.keep_kinds(&["ecdsa-sha2-nistp256"]);
        assert_eq!(known.find(&raw(ECDSA)), Found::Nothing);
    }

    #[test]
    fn a_new_key_is_one_more_line() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("ssh").join("known_hosts");
        let add = |host: &str, port, key: &str| {
            let known = KnownHosts::load(&file, host, port).unwrap();
            known.add(&raw(key))
        };
        add("h", 22, ED25519).unwrap();
        let first = format!("h ssh-ed25519 {ED25519}\n");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&file), 0o600);
            assert_eq!(mode(file.parent().unwrap()), 0o700);
        }

        let mine = b"# caf\xe9\nnot a line that Oryn knows\n@revoked x y z\nlast ssh-rsa AAAA";
        std::fs::write(&file, mine).unwrap();
        add("H", 2222, ECDSA).unwrap();
        let mut expected = mine.to_vec();
        expected.extend(format!("\n[h]:2222 ecdsa-sha2-nistp256 {ECDSA}\n").as_bytes());
        assert_eq!(std::fs::read(&file).unwrap(), expected);

        for odd in ["a b", "a\nb", "*", "a,b", "|1|a"] {
            assert!(add(odd, 22, ED25519).is_err(), "{odd:?}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), expected);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(KnownHosts::load(tmp.path(), "h", 22).is_err());
    }
}
