use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use ssh2::{ErrorCode, MethodType, RenameFlags, Session, Sftp};
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use suppaftp::{RustlsConnector, RustlsFtpStream, TlsConnector, TransferStream};

use super::error::{ConnectError, HostKey, LoginFailure};
use super::ftp;
use super::known_hosts::{self, Found, KnownHosts};
use super::profile::{AuthMethod, Protocol, RemoteProfile};
use super::tcp;

/// `LIBSSH2_ERROR_FILE`, which ssh2 gives at the end of a folder.
const NO_MORE_FILES: ErrorCode = ErrorCode::Session(-16);
// More errors of libssh2, which ssh2 has no names for.
const SEND_FAILED: ErrorCode = ErrorCode::Session(-7);
const TIMED_OUT: ErrorCode = ErrorCode::Session(-9);
const CUT_OFF: ErrorCode = ErrorCode::Session(-13);
const REFUSED: ErrorCode = ErrorCode::Session(-18);
const KEY_REFUSED: ErrorCode = ErrorCode::Session(-19);
const RECEIVE_FAILED: ErrorCode = ErrorCode::Session(-43);
const S_IFMT: u32 = 0o170000;
const S_IFLNK: u32 = 0o120000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemoteStat {
    pub is_dir: bool,
    pub link: bool,
    pub size: Option<u64>,
    pub mtime: Option<u64>,
}

impl From<ssh2::FileStat> for RemoteStat {
    fn from(stat: ssh2::FileStat) -> Self {
        Self {
            is_dir: stat.is_dir(),
            link: stat.perm.is_some_and(|perm| perm & S_IFMT == S_IFLNK),
            size: stat.size,
            mtime: stat.mtime,
        }
    }
}

/// What a server lists in a folder.
#[derive(Debug, Default)]
pub struct Listing {
    pub entries: Vec<(PathBuf, RemoteStat)>,
    /// What is not in `entries`: names that no path here can stand for, and whole lines of an FTP
    /// server that Oryn cannot read. Work on a whole folder has to say so, or it would leave files
    /// behind without a word.
    pub left_out: Vec<String>,
}

enum Link {
    Sftp {
        session: Session,
        sftp: Sftp,
    },
    /// One control connection: a call waits on this lock, and fails while a `RemoteFile` of it is open.
    Ftp(Mutex<RustlsFtpStream>),
}

type FtpTransfer = ftp::Paced<TransferStream<<RustlsConnector as TlsConnector>::Stream>>;

/// An FTP file reads the server's transfer reply at end of file, so a transfer the server failed
/// errors before the caller treats the bytes as complete. Finish it before the next session call.
pub enum RemoteFile {
    Sftp(ssh2::File),
    Ftp(Option<FtpTransfer>),
}

impl RemoteFile {
    pub fn finish(mut self) -> Result<()> {
        self.flush()?;
        match self {
            RemoteFile::Sftp(mut file) => Ok(file.close()?),
            RemoteFile::Ftp(slot) => Ok(slot.map_or(Ok(()), |s| s.into_inner().finish())?),
        }
    }
}

impl Read for RemoteFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            RemoteFile::Sftp(file) => file.read(buf),
            RemoteFile::Ftp(slot) => {
                let n = slot.as_mut().map_or(Ok(0), |stream| stream.read(buf))?;
                if n == 0 && !buf.is_empty() {
                    let done = slot.take().map_or(Ok(()), |s| s.into_inner().finish());
                    done.map_err(std::io::Error::other)?;
                }
                Ok(n)
            }
        }
    }
}

impl Write for RemoteFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            RemoteFile::Sftp(file) => file.write(buf),
            RemoteFile::Ftp(slot) => slot.as_mut().map_or(Ok(0), |stream| stream.write(buf)),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            RemoteFile::Sftp(file) => file.flush(),
            RemoteFile::Ftp(slot) => slot.as_mut().map_or(Ok(()), |stream| stream.flush()),
        }
    }
}

pub struct RemoteSession {
    #[allow(dead_code)]
    pub profile: RemoteProfile,
    link: Link,
}

/// To close is several calls, and each of them waits for a server that is gone.
const CLOSE_TIMEOUT_MS: u32 = 500;

impl Drop for RemoteSession {
    fn drop(&mut self) {
        if let Link::Sftp { session, .. } = &self.link {
            session.set_timeout(CLOSE_TIMEOUT_MS);
        }
    }
}

impl RemoteSession {
    /// Blocks, so it has to run on a thread that can be left behind: the connection has time limits,
    /// but the system may look for the name for long, and an SSH agent that does not answer, or that
    /// asks the user, is waited for without a limit.
    pub fn connect(profile: &RemoteProfile) -> Result<Self, ConnectError> {
        let home = dirs::home_dir().context("Failed to find the home folder")?;
        Self::connect_with_known_hosts(profile, &home.join(".ssh").join("known_hosts"))
    }

    /// As [`RemoteSession::connect`], with another file for the keys of SFTP servers.
    pub fn connect_with_known_hosts(
        profile: &RemoteProfile,
        known_hosts: &Path,
    ) -> Result<Self, ConnectError> {
        if profile.protocol != Protocol::Sftp {
            return Ok(Self {
                profile: profile.clone(),
                link: Link::Ftp(Mutex::new(ftp::connect(profile)?)),
            });
        }
        let mut known = KnownHosts::load(known_hosts, &profile.host, profile.port)?;
        let tcp = tcp::connect(&profile.host, profile.port)?;

        let mut session = Session::new().context("Failed to create SSH session")?;
        session.set_timeout(tcp::io_timeout().as_millis() as u32);
        session.set_tcp_stream(tcp);
        ask_for_known_keys(&session, &mut known).context("Failed to choose the key types")?;
        session.handshake().context("SSH handshake failed")?;
        check_host_key(&session, &known, profile.expected_fingerprint.as_deref())?;
        log_in(&session, profile)?;

        let sftp = session
            .sftp()
            .context("Failed to initialize SFTP subsystem")?;

        Ok(Self {
            profile: profile.clone(),
            link: Link::Sftp { session, sftp },
        })
    }

    pub fn read_dir(&self, dir: &Path) -> Result<Vec<(PathBuf, RemoteStat)>> {
        Ok(self.list(dir)?.entries)
    }

    pub fn list(&self, dir: &Path) -> Result<Listing> {
        match &self.link {
            Link::Sftp { sftp, .. } => list_sftp(sftp, dir),
            Link::Ftp(ftp) => ftp::list(&mut ftp.lock(), dir),
        }
    }

    pub fn stat(&self, path: &Path) -> Result<RemoteStat> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(sftp.stat(path)?.into()),
            Link::Ftp(ftp) => ftp::stat(&mut ftp.lock(), path, true),
        }
    }

    pub fn lstat(&self, path: &Path) -> Result<RemoteStat> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(sftp.lstat(path)?.into()),
            Link::Ftp(ftp) => ftp::stat(&mut ftp.lock(), path, false),
        }
    }

    pub fn realpath(&self, path: &Path) -> Result<PathBuf> {
        match &self.link {
            Link::Sftp { sftp, .. } => unpanicked(|| sftp.realpath(path)),
            Link::Ftp(_) => Ok(path.to_path_buf()),
        }
    }

    pub fn readlink(&self, path: &Path) -> Result<PathBuf> {
        match &self.link {
            Link::Sftp { sftp, .. } => unpanicked(|| sftp.readlink(path)),
            Link::Ftp(_) => Err(anyhow!("FTP servers do not report link targets")),
        }
    }

    pub fn open(&self, path: &Path) -> Result<RemoteFile> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(RemoteFile::Sftp(sftp.open(path)?)),
            Link::Ftp(ftp) => Ok(RemoteFile::Ftp(Some(ftp::Paced::new(
                ftp.lock().retr_as_stream(ftp::text(path))?,
            )))),
        }
    }

    pub fn create(&self, path: &Path) -> Result<RemoteFile> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(RemoteFile::Sftp(sftp.create(path)?)),
            Link::Ftp(ftp) => Ok(RemoteFile::Ftp(Some(ftp::Paced::new(
                ftp.lock().put_with_stream(ftp::text(path))?,
            )))),
        }
    }

    pub fn mkdir(&self, path: &Path) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(sftp.mkdir(path, 0o755)?),
            Link::Ftp(ftp) => Ok(ftp.lock().mkdir(ftp::text(path))?),
        }
    }

    pub fn unlink(&self, path: &Path) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(sftp.unlink(path)?),
            Link::Ftp(ftp) => Ok(ftp.lock().rm(ftp::text(path))?),
        }
    }

    pub fn rmdir(&self, path: &Path) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(sftp.rmdir(path)?),
            Link::Ftp(ftp) => Ok(ftp.lock().rmdir(ftp::text(path))?),
        }
    }

    pub fn rename(&self, from: &Path, to: &Path, replace: bool) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => {
                let flags = if replace {
                    RenameFlags::OVERWRITE | RenameFlags::ATOMIC | RenameFlags::NATIVE
                } else {
                    RenameFlags::empty()
                };
                Ok(sftp.rename(from, to, Some(flags))?)
            }
            Link::Ftp(ftp) => ftp::rename(&mut ftp.lock(), from, to, replace),
        }
    }
}

/// An empty field is no secret.
fn given(secret: &Option<String>) -> Option<&str> {
    secret.as_deref().filter(|secret| !secret.is_empty())
}

fn log_in(session: &Session, profile: &RemoteProfile) -> Result<(), ConnectError> {
    let user = &profile.username;
    let methods = unpanicked(|| session.auth_methods(user).map(str::to_string));
    if session.authenticated() {
        return Ok(()); // The server asks for nothing.
    }
    let methods = methods.context("The server did not say how to log in")?;
    let takes_password = methods.split(',').any(|method| method == "password");
    let failed = |why, text| ConnectError::Login {
        why,
        takes_password,
        text,
    };
    match profile.auth_type {
        AuthMethod::Password if !takes_password => {
            let text = "The server takes no password".into();
            Err(failed(LoginFailure::NothingLeft, text))
        }
        AuthMethod::Password => {
            let Some(password) = given(&profile.password) else {
                let text = "A password is needed".into();
                return Err(failed(LoginFailure::PasswordNeeded, text));
            };
            session.userauth_password(user, password).map_err(|e| {
                let text = format!("SSH password authentication failed: {e}");
                match broken(session, user, &e) {
                    true => anyhow!(text).into(),
                    false => failed(LoginFailure::PasswordRefused, text),
                }
            })
        }
        AuthMethod::Key => {
            let Some(path) = profile.key_path.as_deref() else {
                let text = "Private key path is required".into();
                return Err(failed(LoginFailure::KeyUnreadable, text));
            };
            let key = match (path.strip_prefix("~/"), dirs::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(path),
            };
            let shown = key.display();
            let file = std::fs::read(&key).map_err(|e| {
                let text = format!("Private key file {shown} cannot be read: {e}");
                failed(LoginFailure::KeyUnreadable, text)
            })?;
            let passphrase = given(&profile.passphrase);
            session
                .userauth_pubkey_file(user, None, &key, passphrase)
                .map_err(|e| {
                    let text = format!("SSH public key authentication failed for key {shown}: {e}");
                    let why = match e.code() {
                        _ if broken(session, user, &e) => return anyhow!(text).into(),
                        REFUSED | KEY_REFUSED => LoginFailure::NothingLeft,
                        _ if !is_encrypted(&file) => LoginFailure::KeyUnreadable,
                        _ if passphrase.is_none() => LoginFailure::PassphraseNeeded,
                        _ => LoginFailure::PassphraseWrong,
                    };
                    failed(why, text)
                })
        }
        AuthMethod::Agent => {
            let no_agent = |e| {
                let text = format!("SSH agent connection failed: {e}");
                failed(LoginFailure::NothingLeft, text)
            };
            let mut agent = session.agent().map_err(no_agent)?;
            agent.connect().map_err(no_agent)?;
            agent.list_identities().map_err(no_agent)?;
            for identity in agent.identities().map_err(no_agent)? {
                match agent.userauth(user, &identity) {
                    Ok(()) => return Ok(()),
                    // It says nothing about the other keys, but they cannot be tried any more.
                    Err(e) if broken(session, user, &e) => {
                        return Err(anyhow!("SSH agent authentication failed: {e}").into())
                    }
                    Err(_) => {}
                }
            }
            let text = format!("The server took no key of the SSH agent for user {user}");
            Err(failed(LoginFailure::NothingLeft, text))
        }
    }
}

/// Whether the connection itself broke, which says nothing about the password or the key.
fn broken(session: &Session, user: &str, error: &ssh2::Error) -> bool {
    match error.code() {
        TIMED_OUT | CUT_OFF | SEND_FAILED | RECEIVE_FAILED => true,
        // libssh2 also gives this one when the server hangs up. Then it answers no more.
        KEY_REFUSED => unpanicked(|| session.auth_methods(user).map(drop)).is_err(),
        _ => false,
    }
}

/// Whether a private key asks for a passphrase. The errors of libssh2 do not say so.
fn is_encrypted(file: &[u8]) -> bool {
    let text = String::from_utf8_lossy(file);
    if text.contains("ENCRYPTED") {
        return true;
    }
    let body: String = text.lines().filter(|line| !line.starts_with('-')).collect();
    let key = STANDARD.decode(body.trim()).unwrap_or_default();
    // The format of OpenSSH names the cipher first, as a key names its kind.
    key.strip_prefix(b"openssh-key-v1\0")
        .is_some_and(|rest| known_hosts::kind(rest) != "none")
}

/// ssh2 panics at a list of login methods that is not UTF-8, and on Windows at such a name. That is after libssh2 is done with the call, and
/// the lock of the session is let go on the way, so the session works on.
fn unpanicked<T>(call: impl FnOnce() -> Result<T, ssh2::Error>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(call)) {
        Ok(answer) => Ok(answer?),
        Err(_) => Err(anyhow!("The server sent a text that is not UTF-8")),
    }
}

/// Whether joining it to a folder leads out of that folder, or it is no name at all. On Windows a
/// path also takes `\` and `:` for more than a part of a name.
fn leads_out(name: &str) -> bool {
    matches!(name, "" | "." | "..")
        || name.contains(['/', '\0'])
        || (cfg!(windows) && name.contains(['\\', ':']))
}

/// The names come from the server, so they are looked at before they are joined to `dir`.
fn list_sftp(sftp: &Sftp, dir: &Path) -> Result<Listing> {
    let (max_lines, _) = ftp::list_limits();
    let mut folder = sftp.opendir(dir)?;
    let mut listing = Listing::default();
    for _ in 0..=max_lines {
        match catch_unwind(AssertUnwindSafe(|| folder.readdir())) {
            Ok(Ok((name, stat))) => {
                let text = name.to_string_lossy();
                if !leads_out(&text) {
                    listing.entries.push((dir.join(&name), stat.into()));
                } else if !matches!(&*text, "." | "..") {
                    listing.left_out.push(text.into_owned());
                }
            }
            Ok(Err(e)) if e.code() == NO_MORE_FILES => return Ok(listing),
            Ok(Err(e)) => return Err(e.into()),
            // As in `unpanicked`. The next call gives the next name.
            Err(_) => listing.left_out.push("a name that is not UTF-8".into()),
        }
    }
    Err(ftp::too_long(dir, max_lines))
}

/// A server has keys of several kinds and shows one that the client asks for. The kinds that are
/// known come first, or a server that also has another key would look changed. Certificates are not
/// asked for: known_hosts has the authority of these, not the key.
fn ask_for_known_keys(session: &Session, known: &mut KnownHosts) -> Result<(), ssh2::Error> {
    // RSA keys have one kind and several ways to sign.
    let kind = |method: &'static str| match method {
        "rsa-sha2-256" | "rsa-sha2-512" => "ssh-rsa",
        other => other,
    };
    let mut methods = session.supported_algs(MethodType::HostKey)?;
    methods.retain(|method| !method.contains("-cert-"));
    let kinds: Vec<_> = methods.iter().map(|method| kind(method)).collect();
    known.keep_kinds(&kinds);
    methods.sort_by_key(|method| !known.has_kind(kind(method)));
    session.method_pref(MethodType::HostKey, &methods.join(","))
}

fn check_host_key(
    session: &Session,
    known: &KnownHosts,
    expected: Option<&str>,
) -> Result<(), ConnectError> {
    let (key, _) = session
        .host_key()
        .context("Failed to retrieve host key from remote server")?;
    let shown = HostKey {
        host: known.host().into(),
        kind: known_hosts::kind(key).into(),
        fingerprint: fingerprint(key),
    };
    match known.find(key) {
        // Whoever fixed known_hosts has said more than an older `expected`.
        Found::Same => return Ok(()),
        Found::Nothing => {}
        Found::Other(line) => {
            return Err(ConnectError::ChangedKey {
                key: shown,
                known: Some((known.path().into(), line)),
            })
        }
        Found::Revoked(line) => {
            return Err(anyhow!(
                "The key of the server {} must not be used any more, as line {line} of {} says",
                shown.host,
                known.path().display()
            )
            .into())
        }
    }
    let bare = |text: &str| text.trim().trim_start_matches("SHA256:").to_string();
    match expected.map(bare).filter(|text| !text.is_empty()) {
        None => Err(ConnectError::UnknownHost(shown)),
        Some(expected) if expected != bare(&shown.fingerprint) => Err(ConnectError::ChangedKey {
            key: shown,
            known: None,
        }),
        Some(_) => {
            // Without the line the next connection asks again, as with ssh.
            if let Err(e) = known.add(key) {
                tracing::warn!("could not add a key to {}: {e}", known.path().display());
            }
            Ok(())
        }
    }
}

/// As `ssh` shows it.
fn fingerprint(key: &[u8]) -> String {
    let hash = Sha256::digest(key);
    format!("SHA256:{}", STANDARD_NO_PAD.encode(hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_lead_out_of_a_folder_are_known() {
        for bad in ["", ".", "..", "/x", "../x", "a/b", "nul\0name"] {
            assert!(leads_out(bad), "{bad:?}");
        }
        for good in ["a", "..a", "a b", "a\nb", "ünï"] {
            assert!(!leads_out(good), "{good:?}");
        }
        for odd in ["a\\b", "C:x"] {
            assert_eq!(leads_out(odd), cfg!(windows), "{odd:?}");
        }
    }

    #[test]
    fn a_panic_of_ssh2_is_an_error() {
        let answer = unpanicked::<()>(|| panic!("only a test"));
        assert!(answer.unwrap_err().to_string().contains("UTF-8"));
        assert_eq!(unpanicked(|| Ok(1)).unwrap(), 1);
    }

    #[test]
    fn a_fingerprint_is_written_as_ssh_writes_it() {
        assert_eq!(
            fingerprint(b""),
            "SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU"
        );
    }
}
