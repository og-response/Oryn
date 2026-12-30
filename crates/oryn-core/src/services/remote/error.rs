use std::fmt;
use std::path::PathBuf;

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
    /// The server is the right one, but this way to log in did not work. A password can be asked for
    /// when the server takes one at all.
    Login {
        why: LoginFailure,
        takes_password: bool,
        text: String,
    },
    /// The certificate of an FTPS server is not trusted, or is for another name.
    UntrustedCertificate(String),
    Other(anyhow::Error),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::UnknownHost(key) => write!(
                f,
                "The server {} is not known yet. The fingerprint of its {} key is {}.",
                key.host, key.kind, key.fingerprint
            ),
            Self::ChangedKey { key, known } => {
                write!(
                    f,
                    "The key of the server {} is not the one that is known. Someone may be between you and the server, or its key was changed. It showed the {} key {}.",
                    key.host, key.kind, key.fingerprint
                )?;
                match known {
                    Some((file, line)) => {
                        write!(f, " The known key is in line {line} of {}.", file.display())
                    }
                    None => f.write_str(" It is not the key that was accepted for this server."),
                }
            }
            Self::Login { text, .. } | Self::UntrustedCertificate(text) => f.write_str(text),
            Self::Other(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for ConnectError {}

impl From<anyhow::Error> for ConnectError {
    fn from(error: anyhow::Error) -> Self {
        Self::Other(error)
    }
}
