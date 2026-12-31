use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use oryn_words::{later, tr, translated};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use ssh2::{ErrorCode, KeyboardInteractivePrompt, MethodType, Prompt, RenameFlags, Session, Sftp};
use std::cell::{Cell, OnceCell};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use suppaftp::{FtpError, RustlsConnector, RustlsFtpStream, Status, TlsConnector, TransferStream};

use super::error::{ConnectError, HostKey, LoginFailure};
use super::ftp;
use super::known_hosts::{self, Found, KnownHosts};
use super::line::Line;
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
/// `LIBSSH2_ERROR_FILE` again: a private key that does not open.
const KEY_UNOPENED: ErrorCode = NO_MORE_FILES;
const USE_THE_AGENT: &str = later!(
    "Oryn cannot read this key on Windows. Add it to the SSH agent and log in with the agent."
);
const AGENT_TIMEOUT: Duration = Duration::from_secs(120);
// Errors of the SFTP protocol.
const NO_CONNECTION: i32 = 6;
const CONNECTION_LOST: i32 = 7;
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
pub struct RemoteFile {
    line: Line,
    body: Body,
}

enum Body {
    Sftp(ssh2::File),
    Ftp(Option<FtpTransfer>),
}

impl RemoteFile {
    pub fn finish(mut self) -> Result<()> {
        self.flush()?;
        self.close()
    }

    fn close(&mut self) -> Result<()> {
        match &mut self.body {
            Body::Sftp(file) => Ok(self.line.run(|| file.close())?),
            Body::Ftp(slot) => match slot.take() {
                Some(transfer) => Ok(self.line.run(|| transfer.into_inner().finish())?),
                None => Ok(()),
            },
        }
    }
}

impl Drop for RemoteFile {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

impl Read for RemoteFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.line.run(|| match &mut self.body {
            Body::Sftp(file) => file.read(buf),
            Body::Ftp(slot) => slot.as_mut().map_or(Ok(0), |stream| stream.read(buf)),
        })?;
        if n == 0 && !buf.is_empty() && matches!(self.body, Body::Ftp(_)) {
            self.close().map_err(std::io::Error::other)?;
        }
        Ok(n)
    }
}

impl Write for RemoteFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.line.run(|| match &mut self.body {
            Body::Sftp(file) => file.write(buf),
            Body::Ftp(slot) => slot.as_mut().map_or(Ok(0), |stream| stream.write(buf)),
        })
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.line.run(|| match &mut self.body {
            Body::Sftp(file) => file.flush(),
            Body::Ftp(slot) => slot.as_mut().map_or(Ok(()), |stream| stream.flush()),
        })
    }
}

pub struct RemoteSession {
    #[allow(dead_code)]
    pub profile: RemoteProfile,
    link: Link,
    line: Line,
}

/// The passphrases of key files. A key with None is left out.
pub type Passphrases = HashMap<PathBuf, Option<String>>;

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
        let home = dirs::home_dir().context(tr!("Failed to find the home folder"))?;
        Self::connect_with_known_hosts(profile, &home.join(".ssh").join("known_hosts"))
    }

    /// As [`RemoteSession::connect`], with another file for the keys of SFTP servers.
    pub fn connect_with_known_hosts(
        profile: &RemoteProfile,
        known_hosts: &Path,
    ) -> Result<Self, ConnectError> {
        let stop = AtomicBool::new(false);
        Self::connect_with(profile, known_hosts, &stop, |session| {
            log_in(session, profile, &stop)
        })
    }

    /// As `ssh` does without options: with the keys of the SSH agent, then with the usual ones in the
    /// folder `ssh`, which is `~/.ssh`, and then with the password. `known_hosts` is in that folder too.
    /// `auth_type` and `key_path` of the profile have no effect. FTP and FTPS have only the password.
    ///
    /// `stop` ends it before its next step, and no login begins after it. A step that waits already
    /// goes on. An SSH agent has two minutes for each key.
    pub fn connect_as_usual(
        profile: &RemoteProfile,
        ssh: &Path,
        passphrases: &Passphrases,
        stop: &AtomicBool,
    ) -> Result<Self, ConnectError> {
        Self::connect_with(
            profile,
            &ssh.join("known_hosts"),
            stop,
            |session| match Login::begin(session, &profile.username, stop)? {
                Some(login) => login.as_usual(ssh, given(&profile.password), passphrases),
                None => Ok(()),
            },
        )
    }

    fn connect_with(
        profile: &RemoteProfile,
        known_hosts: &Path,
        stop: &AtomicBool,
        log_in: impl FnOnce(&Session) -> Result<(), ConnectError>,
    ) -> Result<Self, ConnectError> {
        if profile.protocol != Protocol::Sftp {
            let (stream, line) = ftp::connect(profile, stop)?;
            return Ok(Self {
                profile: profile.clone(),
                link: Link::Ftp(Mutex::new(stream)),
                line,
            });
        }
        let mut known = KnownHosts::load(known_hosts, &profile.host, profile.port)?;
        let tcp = tcp::connect(&profile.host, profile.port)?;
        tcp::go_on(stop)?;
        let line = Line::new(&tcp).context(tr!("Failed to keep the connection"))?;

        let mut session = Session::new().context(tr!("Failed to create SSH session"))?;
        session.set_timeout(tcp::io_timeout().as_millis() as u32);
        session.set_tcp_stream(tcp);
        ask_for_known_keys(&session, &mut known).context(tr!("Failed to choose the key types"))?;
        session.handshake().context(tr!("SSH handshake failed"))?;
        tcp::go_on(stop)?;
        check_host_key(&session, &known, profile.expected_fingerprint.as_deref())?;
        log_in(&session)?;

        let sftp = session
            .sftp()
            .context(tr!("Failed to initialize SFTP subsystem"))?;

        Ok(Self {
            profile: profile.clone(),
            link: Link::Sftp { session, sftp },
            line,
        })
    }

    pub fn read_dir(&self, dir: &Path) -> Result<Vec<(PathBuf, RemoteStat)>> {
        Ok(self.list(dir)?.entries)
    }

    pub fn list(&self, dir: &Path) -> Result<Listing> {
        match &self.link {
            Link::Sftp { sftp, .. } => list_sftp(&self.line, sftp, dir),
            Link::Ftp(ftp) => self.line.run(|| ftp::list(&mut ftp.lock(), dir)),
        }
    }

    /// The folder that a user is in after the login.
    pub fn start_folder(&self) -> Result<PathBuf> {
        match &self.link {
            Link::Sftp { sftp, .. } => {
                unpanicked(|| self.line.run(|| sftp.realpath(Path::new("."))))
            }
            Link::Ftp(ftp) => Ok(self.line.run(|| ftp.lock().pwd())?.into()),
        }
    }

    pub fn stat(&self, path: &Path) -> Result<RemoteStat> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(self.line.run(|| sftp.stat(path))?.into()),
            Link::Ftp(ftp) => self.line.run(|| ftp::stat(&mut ftp.lock(), path, true)),
        }
    }

    pub fn lstat(&self, path: &Path) -> Result<RemoteStat> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(self.line.run(|| sftp.lstat(path))?.into()),
            Link::Ftp(ftp) => self.line.run(|| ftp::stat(&mut ftp.lock(), path, false)),
        }
    }

    pub fn realpath(&self, path: &Path) -> Result<PathBuf> {
        match &self.link {
            Link::Sftp { sftp, .. } => unpanicked(|| self.line.run(|| sftp.realpath(path))),
            Link::Ftp(_) => Ok(path.to_path_buf()),
        }
    }

    pub fn readlink(&self, path: &Path) -> Result<PathBuf> {
        match &self.link {
            Link::Sftp { sftp, .. } => unpanicked(|| self.line.run(|| sftp.readlink(path))),
            Link::Ftp(_) => Err(anyhow!("FTP servers do not report link targets")),
        }
    }

    fn file(&self, body: Body) -> RemoteFile {
        RemoteFile {
            line: self.line.clone(),
            body,
        }
    }

    pub fn open(&self, path: &Path) -> Result<RemoteFile> {
        let body = match &self.link {
            Link::Sftp { sftp, .. } => Body::Sftp(self.line.run(|| sftp.open(path))?),
            Link::Ftp(ftp) => {
                let stream = self
                    .line
                    .run(|| ftp.lock().retr_as_stream(ftp::text(path)))?;
                Body::Ftp(Some(ftp::Paced::new(stream)))
            }
        };
        Ok(self.file(body))
    }

    pub fn create(&self, path: &Path) -> Result<RemoteFile> {
        let body = match &self.link {
            Link::Sftp { sftp, .. } => Body::Sftp(self.line.run(|| sftp.create(path))?),
            Link::Ftp(ftp) => {
                let stream = self
                    .line
                    .run(|| ftp.lock().put_with_stream(ftp::text(path)))?;
                Body::Ftp(Some(ftp::Paced::new(stream)))
            }
        };
        Ok(self.file(body))
    }

    pub fn mkdir(&self, path: &Path) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(self.line.run(|| sftp.mkdir(path, 0o755))?),
            Link::Ftp(ftp) => Ok(self.line.run(|| ftp.lock().mkdir(ftp::text(path)))?),
        }
    }

    pub fn unlink(&self, path: &Path) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(self.line.run(|| sftp.unlink(path))?),
            Link::Ftp(ftp) => Ok(self.line.run(|| ftp.lock().rm(ftp::text(path)))?),
        }
    }

    pub fn rmdir(&self, path: &Path) -> Result<()> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(self.line.run(|| sftp.rmdir(path))?),
            Link::Ftp(ftp) => Ok(self.line.run(|| ftp.lock().rmdir(ftp::text(path)))?),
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
                Ok(self.line.run(|| sftp.rename(from, to, Some(flags)))?)
            }
            Link::Ftp(ftp) => self
                .line
                .run(|| ftp::rename(&mut ftp.lock(), from, to, replace)),
        }
    }
}

/// Whether known_hosts in the folder `ssh` has a key of this server, so that the file says from now
/// on which key is right, and not an older `expected_fingerprint`.
pub fn is_known(profile: &RemoteProfile, ssh: &Path) -> bool {
    KnownHosts::load(&ssh.join("known_hosts"), &profile.host, profile.port)
        .is_ok_and(|known| known.has_keys())
}

/// An empty field is no secret.
fn given(secret: &Option<String>) -> Option<&str> {
    secret.as_deref().filter(|secret| !secret.is_empty())
}

/// The usual names of private keys in `~/.ssh`, in the order in which they are tried.
const USUAL_KEYS: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

// The names of ways to log in.
const PASSWORD: &str = "password";
const QUESTIONS: &str = "keyboard-interactive";

/// Answers a server that asks for the password in words of its own, as many do with PAM. Only one
/// question, whose answer does not show, can be the one for the password.
struct Answer<'a> {
    password: &'a str,
    given: bool,
    /// Whether the server asked for something else.
    odd: bool,
}

impl KeyboardInteractivePrompt for Answer<'_> {
    fn prompt<'a>(&mut self, _: &str, _: &str, prompts: &[Prompt<'a>]) -> Vec<String> {
        match prompts {
            // It only says something.
            [] => Vec::new(),
            [one] if !one.echo && !self.given && !self.odd => {
                self.given = true;
                vec![self.password.into()]
            }
            _ => {
                self.odd = true;
                vec![String::new(); prompts.len()]
            }
        }
    }
}

/// A server that has shown the right key and waits for a login.
struct Login<'a> {
    session: &'a Session,
    user: &'a str,
    takes_password: bool,
    /// Whether a password only goes in as the answer to a question of the server.
    asks: bool,
    stop: &'a AtomicBool,
    /// How many keys the server took none of.
    refused: Cell<u32>,
    /// Whether it hung up after them.
    hung_up: Cell<bool>,
    /// Why the first of the usual keys could not be read, and what to do about it.
    unread: OnceCell<String>,
}

impl<'a> Login<'a> {
    /// None when the server asks for nothing, and the user is in already.
    fn begin(
        session: &'a Session,
        user: &'a str,
        stop: &'a AtomicBool,
    ) -> Result<Option<Self>, ConnectError> {
        let methods = unpanicked(|| session.auth_methods(user).map(str::to_string));
        if session.authenticated() {
            return Ok(None);
        }
        let methods = methods.context(tr!("The server did not say how to log in"))?;
        let has = |name| methods.split(',').any(|method| method == name);
        let asks = !has(PASSWORD) && has(QUESTIONS);
        Ok(Some(Self {
            session,
            user,
            takes_password: has(PASSWORD) || asks,
            asks,
            stop,
            refused: Cell::new(0),
            hung_up: Cell::new(false),
            unread: OnceCell::new(),
        }))
    }

    /// When there is no way in. A key that could not be read may have been one.
    fn nothing_left(&self, text: String) -> ConnectError {
        let text = match self.unread.get() {
            Some(unread) => format!("{text}. {unread}"),
            None => text,
        };
        self.failed(LoginFailure::NothingLeft, text)
    }

    fn failed(&self, why: LoginFailure, text: String) -> ConnectError {
        ConnectError::Login {
            why,
            takes_password: self.takes_password,
            key: None,
            text,
        }
    }

    fn password(&self, password: Option<&str>) -> Result<(), ConnectError> {
        if !self.takes_password {
            let text = tr!("The server takes no password").into();
            return Err(self.failed(LoginFailure::NothingLeft, text));
        }
        let Some(password) = password else {
            let text = tr!("A password is needed").into();
            return Err(self.failed(LoginFailure::PasswordNeeded, text));
        };
        tcp::go_on(self.stop)?;
        let mut answer = Answer {
            password,
            given: false,
            odd: false,
        };
        let done = match self.asks {
            true => (self.session).userauth_keyboard_interactive(self.user, &mut answer),
            false => self.session.userauth_password(self.user, password),
        };
        done.map_err(|e| {
            let text = tr!(
                "SSH password authentication failed: {why}",
                why = e.message(),
            );
            if broken(self.session, self.user, &e) {
                return anyhow!(text).into();
            }
            if self.asks && !answer.given && !answer.odd {
                let text = tr!("The server asked for no password and let nobody in").into();
                return self.failed(LoginFailure::NothingLeft, text);
            }
            if answer.odd || self.wants_more() {
                let text = tr!("The server asks for something else than a password, such as a code, in a way that Oryn does not know yet").into();
                return self.failed(LoginFailure::NothingLeft, text);
            }
            self.failed(LoginFailure::PasswordRefused, text)
        })
    }

    /// Whether the server took the password, but wants something else too. It does not offer the
    /// password again then.
    fn wants_more(&self) -> bool {
        let left = unpanicked(|| self.session.auth_methods(self.user).map(str::to_string));
        let used = if self.asks { QUESTIONS } else { PASSWORD };
        left.is_ok_and(|left| !left.is_empty() && !left.split(',').any(|method| method == used))
    }

    /// What to say when the connection broke during a try, which says nothing about this key. A
    /// server that has refused some keys before that may allow no more tries.
    fn broke(&self, error: &ssh2::Error, text: String) -> ConnectError {
        let refused = self.refused.get();
        if refused == 0 || error.code() == TIMED_OUT {
            return anyhow!(text).into();
        }
        self.hung_up.set(true);
        let text = tr!(
            "The server hung up after it took none of {count} keys. It may allow no more tries. {why}",
            count = refused,
            why = text,
        );
        self.nothing_left(text)
    }

    /// With the `public` key the server says first whether it takes the key, so that nobody is asked
    /// for the passphrase of one that is of no use.
    fn key(
        &self,
        key: &Path,
        public: Option<&Path>,
        passphrase: Option<&str>,
    ) -> Result<(), ConnectError> {
        let shown = key.display();
        let failed = |why, text| ConnectError::Login {
            why,
            takes_password: self.takes_password,
            key: Some(key.into()),
            text,
        };
        let file = std::fs::read(key).map_err(|e| {
            let text = tr!(
                "Private key file {file} cannot be read: {why}",
                file = shown,
                why = e,
            );
            failed(LoginFailure::KeyUnreadable, text)
        })?;
        tcp::go_on(self.stop)?;
        let done = self
            .session
            .userauth_pubkey_file(self.user, public, key, passphrase);
        done.map_err(|e| {
            let text = tr!(
                "SSH public key authentication failed for key {file}: {why}",
                file = shown,
                why = e.message(),
            );
            if broken(self.session, self.user, &e) {
                return self.broke(&e, text);
            }
            let locked = is_encrypted(&file).then_some(passphrase);
            let code = match e.code() {
                // The server would take the public key, but the private one does not open.
                KEY_REFUSED if public.is_some() && locked.is_some() => KEY_UNOPENED,
                code => code,
            };
            match key_failure(code, locked, cfg!(windows)) {
                LoginFailure::KeyUnreadable if cfg!(windows) => {
                    let text = format!("{text}. {}", translated(USE_THE_AGENT));
                    failed(LoginFailure::KeyUnreadable, text)
                }
                why => {
                    let refused = u32::from(why == LoginFailure::NothingLeft);
                    self.refused.set(self.refused.get() + refused);
                    failed(why, text)
                }
            }
        })
    }

    fn agent(&self) -> Result<(), ConnectError> {
        let (session, user) = (self.session, self.user);
        let no_agent = |e: ssh2::Error| {
            let text = tr!("SSH agent connection failed: {why}", why = e.message());
            self.failed(LoginFailure::NothingLeft, text)
        };
        let mut agent = session.agent().map_err(no_agent)?;
        agent.connect().map_err(no_agent)?;
        agent.list_identities().map_err(no_agent)?;
        for identity in agent.identities().map_err(no_agent)? {
            tcp::go_on(self.stop)?;
            session.set_timeout(AGENT_TIMEOUT.as_millis() as u32);
            let answer = agent.userauth(user, &identity);
            session.set_timeout(tcp::io_timeout().as_millis() as u32);
            match answer {
                Ok(()) => return Ok(()),
                // It says nothing about the other keys, but they cannot be tried any more.
                Err(e) if broken(session, user, &e) => {
                    let text = tr!("SSH agent authentication failed: {why}", why = e.message());
                    return Err(self.broke(&e, text));
                }
                Err(_) => self.refused.set(self.refused.get() + 1),
            }
        }
        let text = tr!(
            "The server took no key of the SSH agent for user {user}",
            user = user
        );
        Err(self.failed(LoginFailure::NothingLeft, text))
    }

    /// The keys of the agent and then the usual ones in the folder `ssh`. A password that is given
    /// goes instead of them, as it was asked for when they were of no use.
    fn as_usual(
        &self,
        ssh: &Path,
        password: Option<&str>,
        passphrases: &Passphrases,
    ) -> Result<(), ConnectError> {
        if password.is_some() {
            return self.password(password);
        }
        // Once the server hung up, only a password on a new connection is left.
        let useless = |result: Result<(), ConnectError>| match result {
            Err(_) if self.hung_up.get() && self.takes_password => Some(self.password(None)),
            Err(ConnectError::Login {
                why: LoginFailure::KeyUnreadable,
                text,
                ..
            }) => {
                let _ = self.unread.set(text);
                None
            }
            Err(ConnectError::Login {
                why: LoginFailure::NothingLeft,
                ..
            }) if !self.hung_up.get() => None,
            other => Some(other),
        };
        if let Some(done) = useless(self.agent()) {
            return done;
        }
        for name in USUAL_KEYS {
            let key = ssh.join(name);
            let passphrase = passphrases.get(&key);
            if !key.is_file() || matches!(passphrase, Some(None)) {
                continue;
            }
            let public = ssh.join(format!("{name}.pub"));
            let public = Some(&*public).filter(|public| public.is_file());
            let passphrase = passphrase.and_then(given);
            if let Some(done) = useless(self.key(&key, public, passphrase)) {
                return done;
            }
        }
        if self.takes_password {
            return self.password(None);
        }
        let text = tr!(
            "The server took no key of the SSH agent and none in {folder} for user {user}, and it takes no password",
            folder = ssh.display(),
            user = self.user,
        );
        Err(self.nothing_left(text))
    }
}

fn log_in(
    session: &Session,
    profile: &RemoteProfile,
    stop: &AtomicBool,
) -> Result<(), ConnectError> {
    let Some(login) = Login::begin(session, &profile.username, stop)? else {
        return Ok(());
    };
    match profile.auth_type {
        AuthMethod::Password => login.password(given(&profile.password)),
        AuthMethod::Key => {
            let Some(path) = profile.key_path.as_deref() else {
                let text = tr!("Private key path is required").into();
                return Err(login.failed(LoginFailure::KeyUnreadable, text));
            };
            let key = match (path.strip_prefix("~/"), dirs::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(path),
            };
            login.key(&key, None, given(&profile.passphrase))
        }
        AuthMethod::Agent => login.agent(),
    }
}

fn key_failure(code: ErrorCode, locked: Option<Option<&str>>, windows: bool) -> LoginFailure {
    match (code, locked) {
        (REFUSED | KEY_REFUSED, _) => LoginFailure::NothingLeft,
        _ if windows => LoginFailure::KeyUnreadable,
        (_, None) => LoginFailure::KeyUnreadable,
        (_, Some(None)) => LoginFailure::PassphraseNeeded,
        (_, Some(Some(_))) => LoginFailure::PassphraseWrong,
    }
}

/// Whether the connection is gone, so that every other call would fail as this one did.
pub fn is_lost(error: &anyhow::Error) -> bool {
    error.chain().any(|error| {
        if let Some(error) = error.downcast_ref::<ssh2::Error>() {
            return match error.code() {
                ErrorCode::Session(_) => true,
                ErrorCode::SFTP(code) => matches!(code, NO_CONNECTION | CONNECTION_LOST),
            };
        }
        match error.downcast_ref::<FtpError>() {
            Some(FtpError::UnexpectedResponse(reply)) => reply.status == Status::NotAvailable,
            // `Line` closes the connection at the second one.
            Some(FtpError::ConnectionError(_) | FtpError::BadResponse) => true,
            Some(_) => false,
            // A refusal in the middle of a transfer comes as an error of the kind Other.
            None => error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() != std::io::ErrorKind::Other),
        }
    })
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
        Err(_) => Err(anyhow!(tr!("The server sent a text that is not UTF-8"))),
    }
}

/// Whether joining it to a folder leads out of that folder, or it is no name at all. On Windows a
/// path also takes `\` for more than a part of a name, and a letter with `:` at its start for a drive.
pub(super) fn leads_out(name: &str, windows: bool) -> bool {
    let drive = matches!(name.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
    matches!(name, "" | "." | "..")
        || name.contains(['/', '\0'])
        || (windows && (drive || name.contains('\\')))
}

/// The names come from the server, so they are looked at before they are joined to `dir`.
fn list_sftp(line: &Line, sftp: &Sftp, dir: &Path) -> Result<Listing> {
    let (max_lines, _) = ftp::list_limits();
    let mut folder = line.run(|| sftp.opendir(dir))?;
    let mut listing = Listing::default();
    for _ in 0..=max_lines {
        match catch_unwind(AssertUnwindSafe(|| line.run(|| folder.readdir()))) {
            Ok(Ok((name, stat))) => {
                let text = name.to_string_lossy();
                if !leads_out(&text, cfg!(windows)) {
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
        .context(tr!("Failed to retrieve host key from remote server"))?;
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
            return Err(ConnectError::RevokedKey {
                key: shown,
                known: (known.path().into(), line),
            })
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
        for windows in [false, true] {
            for bad in ["", ".", "..", "/x", "../x", "a/b", "nul\0name"] {
                assert!(leads_out(bad, windows), "{bad:?}");
            }
            for good in [
                "a",
                "..a",
                "a b",
                "a\nb",
                "ünï",
                "12:30.log",
                "ab:c",
                "1:x",
                ":x",
            ] {
                assert!(!leads_out(good, windows), "{good:?}");
            }
            for odd in ["a\\b", "C:x", "c:", "z:\\x"] {
                assert_eq!(leads_out(odd, windows), windows, "{odd:?}");
            }
        }
    }

    #[test]
    fn a_key_that_fails_says_what_can_help() {
        use LoginFailure::*;
        let other = ErrorCode::Session(-1);
        for windows in [false, true] {
            for locked in [None, Some(None), Some(Some("pw"))] {
                assert_eq!(key_failure(REFUSED, locked, windows), NothingLeft);
                assert_eq!(key_failure(KEY_REFUSED, locked, windows), NothingLeft);
            }
        }
        assert_eq!(key_failure(other, None, false), KeyUnreadable);
        assert_eq!(key_failure(other, Some(None), false), PassphraseNeeded);
        assert_eq!(key_failure(other, Some(Some("pw")), false), PassphraseWrong);
        for locked in [None, Some(None), Some(Some("pw"))] {
            assert_eq!(key_failure(other, locked, true), KeyUnreadable);
        }
    }

    #[test]
    fn a_panic_of_ssh2_is_an_error() {
        let answer = unpanicked::<()>(|| panic!("only a test"));
        assert!(answer.unwrap_err().to_string().contains("UTF-8"));
        assert_eq!(unpanicked(|| Ok(1)).unwrap(), 1);
    }

    #[test]
    fn only_the_one_hidden_question_gets_the_password() {
        let ask = |answer: &mut Answer, echoes: &[bool]| {
            let prompt = |&echo: &bool| Prompt {
                text: "Password:".into(),
                echo,
            };
            let prompts: Vec<_> = echoes.iter().map(prompt).collect();
            answer.prompt("me", "", &prompts)
        };
        let answer = || Answer {
            password: "hunter2",
            given: false,
            odd: false,
        };
        let mut plain = answer();
        assert!(ask(&mut plain, &[]).is_empty());
        assert_eq!(ask(&mut plain, &[false]), ["hunter2"]);
        assert!(ask(&mut plain, &[]).is_empty() && !plain.odd);
        assert_eq!(ask(&mut plain, &[false]), [""], "it was for a code");
        assert!(plain.odd);
        for echoes in [&[true][..], &[false, false]] {
            let mut other = answer();
            assert!(ask(&mut other, echoes).iter().all(String::is_empty));
            assert!(ask(&mut other, &[false]).iter().all(String::is_empty));
            assert!(other.odd && !other.given);
        }
    }

    #[test]
    fn a_fingerprint_is_written_as_ssh_writes_it() {
        assert_eq!(
            fingerprint(b""),
            "SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU"
        );
    }
}
