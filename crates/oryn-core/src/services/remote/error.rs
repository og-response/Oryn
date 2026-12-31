use super::tcp::GivenUp;
use oryn_words::tr;
use std::fmt;
use std::path::PathBuf;
use suppaftp::FtpError;

/// The key that a server showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostKey {
    /// As known_hosts names it: `host`, or `[host]:port` when the port is not 22.
    pub host: String,
    /// Such as `ssh-ed25519`.
    pub kind: String,
    /// `SHA256:…`, as `ssh` shows it.
    pub fingerprint: String,
}

/// Why a login did not work, as far as a window can ask for something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginFailure {
    PasswordNeeded,
    PasswordRefused,
    PassphraseNeeded,
    PassphraseWrong,
    /// There is no such key file, or it holds no key that can be used here.
    KeyUnreadable,
    /// The server took none of the keys, there is no agent, or the server takes no password.
    NothingLeft,
}

/// Why there is no connection. The cases that a window answers in its own way stand apart. The text
/// of each has all that is known, and never a password.
#[derive(Debug)]
pub enum ConnectError {
    /// Nobody has accepted a key of this server yet. To accept this one, connect again with its
    /// fingerprint in `expected_fingerprint`.
    UnknownHost(HostKey),
    /// Not the key that is known. `known` is the file and the line that has the other one. Without it
    /// known_hosts has no key, and the one that was shown differs from `expected_fingerprint`.
    ChangedKey {
        key: HostKey,
        known: Option<(PathBuf, usize)>,
    },
    /// A key that must not be used any more, as this line of this file says.
    RevokedKey {
        key: HostKey,
        known: (PathBuf, usize),
    },
    /// The server is the right one, but this way to log in did not work. A password can be asked for
    /// when the server takes one at all.
    Login {
        why: LoginFailure,
        takes_password: bool,
        /// The key file that the reason is about.
        key: Option<PathBuf>,
        text: String,
    },
    /// The certificate of an FTPS server is not trusted, or is for another name.
    UntrustedServer(String),
    Other(anyhow::Error),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::UnknownHost(key) => f.write_str(&tr!(
                "The server {server} is not known yet. The fingerprint of its {kind} key is {fingerprint}.",
                server = key.host,
                kind = key.kind,
                fingerprint = key.fingerprint,
            )),
            Self::ChangedKey { key, known } => {
                f.write_str(&tr!(
                    "The key of the server {server} is not the one that is known. Someone may be between you and the server, or its key was changed. It showed the {kind} key {fingerprint}.",
                    server = key.host,
                    kind = key.kind,
                    fingerprint = key.fingerprint,
                ))?;
                f.write_str(" ")?;
                match known {
                    Some((file, line)) => f.write_str(&tr!(
                        "The known key is in line {line} of {file}.",
                        line = line,
                        file = file.display(),
                    )),
                    None => f.write_str(tr!(
                        "It is not the key that was accepted for this server."
                    )),
                }
            }
            Self::RevokedKey {
                key,
                known: (file, line),
            } => f.write_str(&tr!(
                "The key of the server {server} must not be used any more, as line {line} of {file} says. It showed the {kind} key {fingerprint}.",
                server = key.host,
                line = line,
                file = file.display(),
                kind = key.kind,
                fingerprint = key.fingerprint,
            )),
            Self::Login { text, .. } | Self::UntrustedServer(text) => f.write_str(text),
            Self::Other(error) => f.write_str(&words(error)),
        }
    }
}

impl std::error::Error for ConnectError {}

impl ConnectError {
    /// Whether it ended only because nobody waited any more. A password that was given has not been
    /// sent then.
    pub fn is_given_up(&self) -> bool {
        matches!(self, Self::Other(error) if error.is::<GivenUp>())
    }
}

/// What a person reads of an error and its causes. The numbers of libssh2 and of FTP say nothing to
/// most, and the words beside them do.
pub fn words(error: &anyhow::Error) -> String {
    let causes = error.chain().map(|cause| {
        if let Some(error) = cause.downcast_ref::<ssh2::Error>() {
            return error.message().to_string();
        }
        match cause.downcast_ref::<FtpError>() {
            Some(error) => ftp_words(error),
            None => cause.to_string(),
        }
    });
    let mut all: Vec<String> = causes.collect();
    // An error that wraps another one may say the same.
    all.dedup_by(|next, before| before.ends_with(&**next));
    all.join(": ")
}

pub(super) fn ftp_words(error: &FtpError) -> String {
    let FtpError::UnexpectedResponse(reply) = error else {
        return error.to_string();
    };
    let said = reply.as_string().unwrap_or_default();
    let said = said.trim_start_matches(|c: char| c.is_ascii_digit());
    match said.trim_start_matches('-').trim() {
        "" => tr!("The server refused it").into(),
        said => said.into(),
    }
}

impl From<anyhow::Error> for ConnectError {
    fn from(error: anyhow::Error) -> Self {
        Self::Other(error)
    }
}
