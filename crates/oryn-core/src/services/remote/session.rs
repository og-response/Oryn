use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use ssh2::{ErrorCode, RenameFlags, Session, Sftp};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use suppaftp::{RustlsConnector, RustlsFtpStream, TlsConnector, TransferStream};

use super::error::{ConnectError, HostKey};
use super::ftp;
use super::profile::{AuthMethod, Protocol, RemoteProfile};
use super::tcp;

/// `LIBSSH2_ERROR_FILE`, which ssh2 gives at the end of a folder.
const NO_MORE_FILES: ErrorCode = ErrorCode::Session(-16);
// More errors of libssh2, which ssh2 has no names for.
const SEND_FAILED: ErrorCode = ErrorCode::Session(-7);
const TIMED_OUT: ErrorCode = ErrorCode::Session(-9);
const CUT_OFF: ErrorCode = ErrorCode::Session(-13);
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
            RemoteFile::Sftp(_) => Ok(()),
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
        let tcp = tcp::connect(&profile.host, profile.port)?;

        let mut session = Session::new().context("Failed to create SSH session")?;
        session.set_timeout(tcp::io_timeout().as_millis() as u32);
        session.set_tcp_stream(tcp);
        session.handshake().context("SSH handshake failed")?;

        verify_ssh_host_key(&mut session, profile, known_hosts)?;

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
        match &self.link {
            Link::Sftp { sftp, .. } => read_sftp_dir(sftp, dir),
            Link::Ftp(ftp) => ftp::read_dir(&mut ftp.lock(), dir),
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
            Link::Sftp { sftp, .. } => Ok(sftp.realpath(path)?),
            Link::Ftp(_) => Ok(path.to_path_buf()),
        }
    }

    pub fn readlink(&self, path: &Path) -> Result<PathBuf> {
        match &self.link {
            Link::Sftp { sftp, .. } => Ok(sftp.readlink(path)?),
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

fn log_in(session: &Session, profile: &RemoteProfile) -> Result<(), ConnectError> {
    let user = &profile.username;
    match profile.auth_type {
        AuthMethod::Password => {
            let password = profile
                .password
                .as_deref()
                .ok_or_else(|| ConnectError::Login("A password is needed".into()))?;
            session
                .userauth_password(user, password)
                .map_err(|e| login_error("SSH password authentication failed".into(), e))?;
        }
        AuthMethod::Key => {
            let path = profile
                .key_path
                .as_deref()
                .ok_or_else(|| ConnectError::Login("Private key path is required".into()))?;
            let key = match (path.strip_prefix("~/"), dirs::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(path),
            };
            let shown = key.display();
            if !key.exists() {
                return Err(ConnectError::Login(format!(
                    "Private key file not found: {shown}"
                )));
            }
            session
                .userauth_pubkey_file(user, None, &key, profile.passphrase.as_deref())
                .map_err(|e| {
                    let what = format!("SSH public key authentication failed for key: {shown}");
                    login_error(what, e)
                })?;
        }
        AuthMethod::Agent => {
            let no_agent = |e| ConnectError::Login(format!("SSH agent connection failed: {e}"));
            let mut agent = session.agent().map_err(no_agent)?;
            agent.connect().map_err(no_agent)?;
            agent.list_identities().map_err(no_agent)?;
            for identity in agent.identities().map_err(no_agent)? {
                match agent.userauth(user, &identity) {
                    Ok(()) => break,
                    // Each other key would wait as long.
                    Err(e) if e.code() == TIMED_OUT => {
                        return Err(login_error("SSH agent authentication failed".into(), e))
                    }
                    Err(_) => {}
                }
            }
        }
    }
    if !session.authenticated() {
        return Err(ConnectError::Login(format!(
            "SSH authentication failed for user {user}"
        )));
    }
    Ok(())
}

/// A connection that broke says nothing about the password or the key.
fn login_error(what: String, error: ssh2::Error) -> ConnectError {
    let text = format!("{what}: {error}");
    match error.code() {
        TIMED_OUT | CUT_OFF | SEND_FAILED | RECEIVE_FAILED => anyhow!(text).into(),
        _ => ConnectError::Login(text),
    }
}

/// The names come from the server, so they are looked at before they are joined to `dir`. A name such
/// as `../x` or `/x` would lead out of it.
fn read_sftp_dir(sftp: &Sftp, dir: &Path) -> Result<Vec<(PathBuf, RemoteStat)>> {
    let mut folder = sftp.opendir(dir)?;
    let mut found = Vec::new();
    loop {
        match folder.readdir() {
            Ok((name, stat)) => {
                let text = name.to_string_lossy();
                if ftp::safe_name(&text) {
                    found.push((dir.join(&name), stat.into()));
                } else if !matches!(&*text, "." | "..") {
                    tracing::warn!("skipped a server entry with an unsafe name: {text:?}");
                }
            }
            Err(e) if e.code() == NO_MORE_FILES => return Ok(found),
            Err(e) => return Err(e.into()),
        }
    }
}

pub fn compute_ssh_key_fingerprint(key: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(key);
    use base64::Engine;
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(hasher.finalize())
}

pub fn verify_ssh_host_key(
    session: &mut Session,
    profile: &RemoteProfile,
    kh_path: &Path,
) -> Result<(), ConnectError> {
    let (key, key_type) = session
        .host_key()
        .ok_or_else(|| anyhow!("Failed to retrieve host key from remote server"))?;

    let fingerprint = compute_ssh_key_fingerprint(key);
    let shown = HostKey {
        host: format!("{}:{}", profile.host, profile.port),
        kind: format!("{key_type:?}"),
        fingerprint: format!("SHA256:{fingerprint}"),
    };
    let changed = |key| ConnectError::ChangedKey { key, known: None };

    let mut known_hosts = session
        .known_hosts()
        .context("Failed to init known_hosts manager")?;

    if kh_path.exists() {
        known_hosts
            .read_file(kh_path, ssh2::KnownHostFileKind::OpenSSH)
            .with_context(|| format!("Failed to read known_hosts file at {:?}", kh_path))?;
    }

    let check_res = known_hosts.check_port(&profile.host, profile.port, key);
    match check_res {
        ssh2::CheckResult::Match => {
            if let Some(ref expected) = profile.expected_fingerprint {
                let clean_expected = expected.trim_start_matches("SHA256:").trim();
                if clean_expected != fingerprint {
                    return Err(changed(shown));
                }
            }
            Ok(())
        }
        ssh2::CheckResult::NotFound => {
            match evaluate_unknown_host(
                profile.expected_fingerprint.as_deref(),
                profile.accept_unknown_host == Some(true),
                &fingerprint,
            ) {
                HostTrust::PinnedMismatch => return Err(changed(shown)),
                HostTrust::Untrusted => return Err(ConnectError::UnknownHost(shown)),
                HostTrust::Trusted => {}
            }

            {
                if let Some(parent) = kh_path.parent() {
                    std::fs::create_dir_all(parent)
                        .context("Failed to create the folder of known_hosts")?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(
                            parent,
                            std::fs::Permissions::from_mode(0o700),
                        );
                    }
                }

                let fmt = match key_type {
                    ssh2::HostKeyType::Rsa => ssh2::KnownHostKeyFormat::SshRsa,
                    ssh2::HostKeyType::Dss => ssh2::KnownHostKeyFormat::SshDss,
                    ssh2::HostKeyType::Ecdsa256 => ssh2::KnownHostKeyFormat::Ecdsa256,
                    ssh2::HostKeyType::Ecdsa384 => ssh2::KnownHostKeyFormat::Ecdsa384,
                    ssh2::HostKeyType::Ecdsa521 => ssh2::KnownHostKeyFormat::Ecdsa521,
                    ssh2::HostKeyType::Ed25519 => ssh2::KnownHostKeyFormat::Ed25519,
                    _ => ssh2::KnownHostKeyFormat::Unknown,
                };

                known_hosts
                    .add(
                        &profile.host,
                        key,
                        &format!("{}:{}", profile.host, profile.port),
                        fmt,
                    )
                    .context("Failed to add host key to known_hosts")?;

                known_hosts
                    .write_file(kh_path, ssh2::KnownHostFileKind::OpenSSH)
                    .with_context(|| {
                        format!("Failed to write known_hosts file at {:?}", kh_path)
                    })?;

                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ =
                        std::fs::set_permissions(kh_path, std::fs::Permissions::from_mode(0o600));
                }
            }

            if profile.expected_fingerprint.is_none() {
                super::profile::pin_fingerprint(&profile.id, &fingerprint).context(
                    "Trusted a new SSH host key but could not persist its fingerprint; refusing to continue so TOFU cannot silently re-accept an unknown key on the next connection",
                )?;
            }
            Ok(())
        }
        ssh2::CheckResult::Mismatch => Err(changed(shown)),
        ssh2::CheckResult::Failure => Err(anyhow!(
            "SSH host key verification failed or host key file was invalid for {}:{}",
            profile.host,
            profile.port
        )
        .into()),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum HostTrust {
    Trusted,
    PinnedMismatch,
    Untrusted,
}

fn evaluate_unknown_host(
    expected_fingerprint: Option<&str>,
    accept_unknown: bool,
    presented: &str,
) -> HostTrust {
    match expected_fingerprint.map(|s| s.trim_start_matches("SHA256:").trim() == presented) {
        Some(true) => HostTrust::Trusted,
        Some(false) => HostTrust::PinnedMismatch,
        None if accept_unknown => HostTrust::Trusted,
        None => HostTrust::Untrusted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_host_trust_decisions() {
        assert_eq!(evaluate_unknown_host(None, true, "abc"), HostTrust::Trusted);
        assert_eq!(
            evaluate_unknown_host(None, false, "abc"),
            HostTrust::Untrusted
        );
        assert_eq!(
            evaluate_unknown_host(Some("abc"), false, "abc"),
            HostTrust::Trusted
        );
        assert_eq!(
            evaluate_unknown_host(Some("SHA256:abc"), false, "abc"),
            HostTrust::Trusted
        );
        assert_eq!(
            evaluate_unknown_host(Some("abc"), true, "def"),
            HostTrust::PinnedMismatch
        );
    }

    #[test]
    fn test_compute_ssh_key_fingerprint() {
        let dummy_key = b"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleKey";
        let fp = compute_ssh_key_fingerprint(dummy_key);
        assert!(!fp.is_empty());
        assert_eq!(fp.len(), 43);
    }
}
