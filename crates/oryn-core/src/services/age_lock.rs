use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, ErrorKind, IntoInnerError, Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use age::armor::ArmoredReader;
use age::secrecy::{ExposeSecret, SecretString};
use age::{DecryptError, Decryptor, Encryptor};
use oryn_words::tr;
use walkdir::WalkDir;
use zeroize::Zeroizing;

use super::exactly::Exactly;

const KEY_FILE_LIMIT: u64 = 1024 * 1024;
const CHUNK: usize = 64 * 1024;
const MOST_WORK: u8 = 22;
const MOST_NAMES: u32 = 1000;

#[cfg(not(any(test, feature = "test-support")))]
const WORK: u8 = 18;
#[cfg(any(test, feature = "test-support"))]
const WORK: u8 = 10;

pub enum Lock {
    Passphrase(Zeroizing<String>),
    Keys { text: String, folder: PathBuf },
}

pub enum Key {
    Passphrase(Zeroizing<String>),
    File(PathBuf),
}

pub struct Sealer {
    keys: Vec<Box<dyn age::Recipient + Send>>,
    kind: Strength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    QuantumSafe,
    Older,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewKey {
    pub private: PathBuf,
    pub public: PathBuf,
}

struct PublicKey {
    key: Box<dyn age::Recipient + Send>,
    kind: Strength,
}

pub struct Unsealer(Vec<Box<dyn age::Identity + Send + Sync>>);

pub type Step<'a> = dyn FnMut(u64) -> bool + 'a;

#[derive(Debug)]
pub enum Refusal {
    WrongKey,
    Damaged,
    NotSealed,
    TooMuchWork,
    BadKey(String),
    Disk(io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::WrongKey => f.write_str(tr!("this key does not open it")),
            Refusal::Damaged => f.write_str(tr!("it is damaged or was changed")),
            Refusal::NotSealed => f.write_str(tr!("it is not encrypted with age")),
            Refusal::TooMuchWork => f.write_str(tr!(
                "its passphrase takes more work to check than Oryn allows"
            )),
            Refusal::BadKey(why) => f.write_str(why),
            Refusal::Disk(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Refusal {
        Refusal::Disk(error)
    }
}

impl From<DecryptError> for Refusal {
    fn from(error: DecryptError) -> Refusal {
        match error {
            DecryptError::NoMatchingKeys
            | DecryptError::DecryptionFailed
            | DecryptError::KeyDecryptionFailed => Refusal::WrongKey,
            DecryptError::ExcessiveWork { .. } => Refusal::TooMuchWork,
            DecryptError::InvalidMac => Refusal::Damaged,
            DecryptError::Io(error) if !is_damage(&error) => Refusal::Disk(error),
            _ => Refusal::NotSealed,
        }
    }
}

fn is_damage(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::InvalidData | ErrorKind::UnexpectedEof
    )
}

pub fn asks_passphrase(sealed: &Path) -> Result<bool, Refusal> {
    Ok(decryptor(open_sealed(sealed)?)?.is_scrypt())
}

fn decryptor<R: Read>(sealed: R) -> Result<Decryptor<impl io::BufRead>, Refusal> {
    Ok(Decryptor::new_buffered(ArmoredReader::new(sealed))?)
}

pub fn sealer(lock: &Lock) -> Result<Sealer, Refusal> {
    match lock {
        Lock::Passphrase(passphrase) => {
            let mut recipient = age::scrypt::Recipient::new(secret(passphrase));
            recipient.set_work_factor(WORK);
            Ok(Sealer {
                keys: vec![Box::new(recipient)],
                kind: Strength::QuantumSafe,
            })
        }
        Lock::Keys { text, folder } => {
            let mut keys = Vec::new();
            for line in text.lines() {
                let mut rest = line;
                while !rest.is_empty() {
                    let (item, left) = first_item(rest, folder);
                    if !item.is_empty() {
                        add_recipients(item, folder, &mut keys)?;
                    }
                    rest = left;
                }
            }
            if keys.is_empty() {
                return Err(bad(tr!("It needs a public key.")));
            }
            let kind = keys[0].kind;
            if keys.iter().any(|key| key.kind != kind) {
                return Err(bad(tr!(
                    "Keys that start with age1pq cannot be used together with other keys. Encrypt once for each sort."
                )));
            }
            let keys = keys.into_iter().map(|key| key.key).collect();
            Ok(Sealer { keys, kind })
        }
    }
}

fn first_item<'a>(list: &'a str, folder: &Path) -> (&'a str, &'a str) {
    let (first, left) = list.split_once(',').unwrap_or((list, ""));
    let first = first.trim();
    if first.is_empty() || recipient(first).is_some() {
        return (first, left);
    }
    let commas = list.rmatch_indices(',').map(|(at, _)| at);
    std::iter::once(list.len())
        .chain(commas)
        .map(|end| (list[..end].trim(), list.get(end + 1..).unwrap_or("")))
        .find(|(item, _)| place(item, folder).is_file())
        .unwrap_or((first, left))
}

fn add_recipients(item: &str, folder: &Path, keys: &mut Vec<PublicKey>) -> Result<(), Refusal> {
    if let Some(key) = recipient(item) {
        keys.push(key);
        return Ok(());
    }
    let path = place(item, folder);
    if !path.is_file() {
        return Err(bad(tr!(
            "“{text}” is neither a public key nor a file of keys.",
            text = short(item)
        )));
    }
    let name = name_of(&path);
    let bytes = key_file(&path)?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| bad(tr!("“{file}” is not a file of keys.", file = name)))?;
    for (number, line) in text.lines().map(str::trim).enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let key = recipient(line).ok_or_else(|| {
            bad(tr!(
                "Line {number} of “{file}” is not a public key.",
                number = number + 1,
                file = name
            ))
        })?;
        keys.push(key);
    }
    Ok(())
}

#[allow(deprecated)]
fn recipient(text: &str) -> Option<PublicKey> {
    if let Ok(key) = age::pq::Recipient::from_str(text) {
        return Some(PublicKey {
            key: Box::new(key),
            kind: Strength::QuantumSafe,
        });
    }
    let key: Box<dyn age::Recipient + Send> = match age::x25519::Recipient::from_str(text) {
        Ok(key) => Box::new(key),
        Err(_) => Box::new(age::ssh::Recipient::from_str(text).ok()?),
    };
    Some(PublicKey {
        key,
        kind: Strength::Older,
    })
}

pub fn make_key(folder: &Path) -> Result<NewKey, Refusal> {
    let identity = age::pq::Identity::generate();
    let public = identity.to_public().to_string();
    let secret = identity.to_string();
    for number in 1..=MOST_NAMES {
        let stem = match number {
            1 => "age-key".to_string(),
            number => format!("age-key {number}"),
        };
        let key = NewKey {
            private: folder.join(format!("{stem}.txt")),
            public: folder.join(format!("{stem}.pub")),
        };
        if key.private.symlink_metadata().is_ok() {
            continue;
        }
        match write_new(&key.public, |out| Ok(writeln!(out, "{public}")?)) {
            Err(Refusal::Disk(error)) if error.kind() == ErrorKind::AlreadyExists => continue,
            done => done?,
        }
        return write_private(&key, &public, &secret).map(|()| key);
    }
    Err(Refusal::Disk(ErrorKind::AlreadyExists.into()))
}

fn write_private(key: &NewKey, public: &str, secret: &SecretString) -> Result<(), Refusal> {
    let written = write_new(&key.private, |out| {
        writeln!(out, "# public key: {public}")?;
        Ok(writeln!(out, "{}", secret.expose_secret())?)
    });
    written.inspect_err(|_| {
        let _ = fs::remove_file(&key.public);
    })
}

pub fn unsealer(key: &Key, folder: &Path) -> Result<Unsealer, Refusal> {
    match key {
        Key::Passphrase(passphrase) => {
            let mut identity = age::scrypt::Identity::new(secret(passphrase));
            identity.set_max_work_factor(MOST_WORK);
            Ok(Unsealer(vec![Box::new(identity)]))
        }
        Key::File(path) => {
            let typed = path.to_string_lossy();
            let exact = place(&typed, folder);
            let path = match exact.is_file() {
                true => exact,
                false => place(typed.trim(), folder),
            };
            identities(&key_file(&path)?, &name_of(&path))
        }
    }
}

fn identities(bytes: &[u8], name: &str) -> Result<Unsealer, Refusal> {
    let native = age::IdentityFile::from_buffer(bytes)
        .ok()
        .and_then(|file| file.into_identities().ok())
        .filter(|found| !found.is_empty());
    if let Some(found) = native {
        return Ok(Unsealer(found));
    }
    match age::ssh::Identity::from_buffer(bytes, None) {
        Ok(key @ age::ssh::Identity::Unencrypted(_)) => Ok(Unsealer(vec![Box::new(key)])),
        Ok(_) => Err(bad(tr!(
            "Oryn cannot use the key in “{file}”. It takes age keys, and SSH keys without a passphrase.",
            file = name
        ))),
        Err(_) => Err(bad(tr!(
            "“{file}” is no private key of age or SSH.",
            file = name
        ))),
    }
}

fn key_file(path: &Path) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    let mut bytes = Zeroizing::new(Vec::new());
    File::open(path)
        .and_then(|file| file.take(KEY_FILE_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|_| bad(tr!("“{file}” cannot be read.", file = name_of(path))))?;
    if bytes.len() as u64 > KEY_FILE_LIMIT {
        return Err(bad(tr!(
            "“{file}” is too large for a file of keys.",
            file = name_of(path)
        )));
    }
    Ok(bytes)
}

fn place(typed: &str, folder: &Path) -> PathBuf {
    let in_home = typed.strip_prefix("~/").or(typed.strip_prefix("~\\"));
    match in_home.zip(dirs::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => folder.join(typed),
    }
}

pub fn opens(sealed: &Path, unsealer: &Unsealer) -> Result<(), Refusal> {
    let sealed = decryptor(open_sealed(sealed)?)?;
    sealed.decrypt(unsealer.identities())?;
    Ok(())
}

impl Sealer {
    pub fn strength(&self) -> Strength {
        self.kind
    }
}

impl Unsealer {
    fn identities(&self) -> impl Iterator<Item = &dyn age::Identity> {
        self.0.iter().map(|key| key.as_ref() as &dyn age::Identity)
    }
}

pub fn seal(source: &Path, to: &Path, sealer: &Sealer, step: &mut Step) -> Result<(), Refusal> {
    let facts = fs::metadata(source)?;
    if !facts.is_dir() && !facts.is_file() {
        return Err(bad(tr!("it is neither a file nor a folder")));
    }
    let keys = sealer
        .keys
        .iter()
        .map(|key| key.as_ref() as &dyn age::Recipient);
    let encryptor = Encryptor::with_recipients(keys).map_err(|error| bad(error.to_string()))?;
    write_new(to, |out| {
        let mut sealed = Metered {
            inner: encryptor.wrap_output(out)?,
            step,
        };
        if facts.is_dir() {
            let mut tar = tar::Builder::new(&mut sealed);
            tar.follow_symlinks(false);
            pack(source, &mut tar)?;
            tar.finish()?;
        } else {
            pour(&mut File::open(source)?, &mut sealed, Refusal::Disk)?;
        }
        sealed.inner.finish()?;
        Ok(())
    })
}

fn pack<W: Write>(folder: &Path, tar: &mut tar::Builder<W>) -> Result<(), Refusal> {
    let root = PathBuf::from(folder.file_name().unwrap_or(folder.as_os_str()));
    for entry in WalkDir::new(folder) {
        let entry = entry.map_err(io::Error::from)?;
        let path = entry.path();
        let name = match path.strip_prefix(folder) {
            Ok(inside) if !inside.as_os_str().is_empty() => root.join(inside),
            _ => root.clone(),
        };
        let kind = entry.file_type();
        if kind.is_symlink() && entry.depth() > 0 {
            tar.append_path_with_name(path, name)?;
        } else if kind.is_file() {
            let open = || {
                let file = File::open(path)?;
                let facts = file.metadata()?;
                Ok((file, facts))
            };
            let (file, facts) = open().map_err(|error: io::Error| {
                bad(tr!(
                    "Cannot read {file}: {why}",
                    file = path.display(),
                    why = error
                ))
            })?;
            let mut header = tar::Header::new_gnu();
            header.set_metadata_in_mode(&facts, tar::HeaderMode::Complete);
            let file = Exactly::new(file, facts.len());
            tar.append_data(&mut header, name, file)?;
        } else if kind.is_dir() || entry.depth() == 0 {
            tar.append_dir(name, path)?;
        }
    }
    Ok(())
}

fn open_sealed(path: &Path) -> Result<File, Refusal> {
    match fs::metadata(path)?.is_file() {
        true => Ok(File::open(path)?),
        false => Err(Refusal::NotSealed),
    }
}

pub fn unseal(
    sealed: &Path,
    to: &Path,
    unsealer: &Unsealer,
    step: &mut Step,
) -> Result<(), Refusal> {
    let sealed = Metered {
        inner: open_sealed(sealed)?,
        step,
    };
    let mut plain = decryptor(sealed)?.decrypt(unsealer.identities())?;
    write_new(to, |out| {
        pour(&mut plain, out, |error| match is_damage(&error) {
            true => Refusal::Damaged,
            false => Refusal::Disk(error),
        })
    })
}

fn pour(
    from: &mut impl Read,
    to: &mut impl Write,
    unread: impl Fn(io::Error) -> Refusal,
) -> Result<(), Refusal> {
    let mut chunk = Zeroizing::new(vec![0; CHUNK]);
    loop {
        match from.read(&mut chunk) {
            Ok(0) => return Ok(()),
            Ok(count) => to.write_all(&chunk[..count])?,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(unread(error)),
        }
    }
}

fn write_new(
    to: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let mut options = OpenOptions::new();
    let file = private(options.write(true).create_new(true)).open(to)?;
    let mut out = BufWriter::with_capacity(CHUNK, file);
    let written = write(&mut out).and_then(|()| {
        let file = out.into_inner().map_err(IntoInnerError::into_error)?;
        Ok(file.sync_all()?)
    });
    written.inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

#[cfg(unix)]
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600)
}

#[cfg(not(unix))]
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    options
}

struct Metered<'a, 'b, T> {
    inner: T,
    step: &'a mut Step<'b>,
}

impl<T> Metered<'_, '_, T> {
    fn went(&mut self, count: usize) -> io::Result<usize> {
        match (self.step)(count as u64) {
            true => Ok(count),
            false => Err(io::Error::other(tr!("it was stopped"))),
        }
    }
}

impl<T: Write> Write for Metered<'_, '_, T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.inner.write(bytes)?;
        self.went(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<T: Read> Read for Metered<'_, '_, T> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(bytes)?;
        self.went(count)
    }
}

fn bad(why: impl AsRef<str>) -> Refusal {
    Refusal::BadKey(why.as_ref().into())
}

fn secret(passphrase: &str) -> SecretString {
    SecretString::from(passphrase.to_owned())
}

fn short(text: &str) -> String {
    match text.char_indices().nth(40) {
        Some((cut, _)) => format!("{}\u{2026}", &text[..cut]),
        None => text.to_string(),
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "age_lock_tests.rs"]
mod tests;
