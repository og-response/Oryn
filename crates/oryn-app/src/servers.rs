//! Folders on servers for the window, only to look at. What the user says about a server is kept in
//! memory until Oryn quits, and never written anywhere. Only a key that the user trusts goes into
//! known_hosts, as with ssh.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use oryn_core::plain_error::plain_error;
use oryn_core::services::remote::ops::{RemoteEntry, list_entries};
use oryn_core::services::remote::profile::{self, RemoteProfile};
use oryn_core::services::remote::session::{Passphrases, RemoteSession, is_known, is_lost};
use oryn_core::services::remote::{ConnectError, LoginFailure, words};
use oryn_ui::host::Visit;
use oryn_ui::{Call, FarFile, FarFolder, Hurdle, Protocol, Question, Reply, Server};
use oryn_words::tr;

/// How long the links of a folder are looked at, to tell those that lead to a folder. Each takes a
/// round trip. The others are shown as files.
const LINKS: Duration = Duration::from_secs(2);

/// How often a call that waits for another one looks whether somebody still waits for it.
const LOOK: Duration = Duration::from_millis(100);

/// Reads folders on servers. The keys of the user and known_hosts are in the folder `ssh`.
pub fn visit(ssh: PathBuf) -> Visit {
    let servers = Servers {
        ssh,
        known: Mutex::default(),
        tried: Condvar::new(),
    };
    Arc::new(move |call, stop| servers.visit(call, stop))
}

struct Servers {
    ssh: PathBuf,
    known: Mutex<HashMap<Server, Known>>,
    /// Tells that a [`Trial`] is over.
    tried: Condvar,
}

/// A login with a password that has not led in yet. The others at that server wait until this is
/// dropped, so that a wrong one is sent only once: servers lock those out who are wrong too often.
struct Trial<'a> {
    servers: &'a Servers,
    server: &'a Server,
}

impl Drop for Trial<'_> {
    fn drop(&mut self) {
        if let Some(known) = self.servers.known().get_mut(self.server) {
            known.on_trial = false;
        }
        self.servers.tried.notify_all();
    }
}

/// What Oryn knows of a server and the user there.
#[derive(Default)]
struct Known {
    said: Said,
    /// How often someone got in.
    logins: u32,
    /// Whether there is a [`Trial`].
    on_trial: bool,
    /// A connection that nobody uses at this moment.
    idle: Option<RemoteSession>,
}

/// What the user has said.
#[derive(Clone, Default)]
struct Said {
    /// The fingerprint of the key to trust.
    trusts: Option<String>,
    password: Option<String>,
    /// Whether the password has led in.
    proven: bool,
    passphrases: Passphrases,
}

impl Servers {
    fn visit(&self, call: &Call, stop: &AtomicBool) -> Result<FarFolder, Hurdle> {
        if let Some(reply) = &call.reply {
            let mut known = self.known();
            known
                .entry(call.server.clone())
                .or_default()
                .said
                .take(reply);
        }
        let idle = self
            .known()
            .get_mut(&call.server)
            .and_then(|known| known.idle.take());
        let mut was_idle = idle.is_some();
        let mut session = match idle {
            Some(session) => session,
            None => self.session(&call.server, stop)?,
        };
        let folder = loop {
            if stop.load(Ordering::Relaxed) {
                self.keep(&call.server, session);
                return Err(nobody_waits());
            }
            let folder = read(&session, &call.path, stop);
            let lost = folder.as_ref().is_err_and(is_lost);
            if !(was_idle && lost) {
                break folder;
            }
            // Servers hang up when nothing is asked of them for a while.
            was_idle = false;
            session = self.session(&call.server, stop)?;
        };
        if let Err(error) = &folder
            && is_lost(error)
        {
            return Err(Hurdle::Failed(tr!(
                "The connection to {server} was lost. Open the folder again to connect again. {why}",
                server = call.server.host,
                why = plain_error(&words(error)),
            )));
        }
        self.keep(&call.server, session);
        folder.map_err(|error| Hurdle::Failed(plain_error(&words(&error))))
    }

    /// A new connection.
    fn session(&self, server: &Server, stop: &AtomicBool) -> Result<RemoteSession, Hurdle> {
        let mut again = true;
        loop {
            // Dropped after the lock below, which it takes too.
            let (said, logins, _trial) = self.said(server, stop)?;
            let profile = profile(server, &said);
            let session =
                RemoteSession::connect_as_usual(&profile, &self.ssh, &said.passphrases, stop);
            let is_known = said.trusts.is_some() && is_known(&profile, &self.ssh);
            let mut known = self.known();
            let known = known.entry(server.clone()).or_default();
            if is_known && known.said.trusts == said.trusts {
                known.said.trusts = None;
            }
            let hurdle = match session {
                Ok(session) => {
                    known.logins += 1;
                    known.said.proven |= known.said.password == said.password;
                    return Ok(session);
                }
                // What was said has not been tried, so it stays.
                Err(error) if error.is_given_up() => return Err(nobody_waits()),
                Err(error) => hurdle(&error),
            };
            known.said.forget(&hurdle, &said);
            // Another folder of this server got in meanwhile, so the answer may be known by now.
            let answered = matches!(hurdle, Hurdle::Ask(_)) && known.logins != logins;
            if !(again && answered) {
                return Err(hurdle);
            }
            again = false;
        }
    }

    /// What the user has said about the server and how often someone got in there, once nobody else
    /// tries a password.
    fn said<'a>(
        &'a self,
        server: &'a Server,
        stop: &AtomicBool,
    ) -> Result<(Said, u32, Option<Trial<'a>>), Hurdle> {
        let mut all = self.known();
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(nobody_waits());
            }
            let known = all.entry(server.clone()).or_default();
            if !known.on_trial {
                known.on_trial = known.said.password.is_some() && !known.said.proven;
                let trial = known.on_trial.then(|| Trial {
                    servers: self,
                    server,
                });
                return Ok((known.said.clone(), known.logins, trial));
            }
            let woken = self.tried.wait_timeout(all, LOOK);
            all = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<Server, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps the connection for the next folder.
    fn keep(&self, server: &Server, session: RemoteSession) {
        let mut known = self.known();
        let old = known
            .entry(server.clone())
            .or_default()
            .idle
            .replace(session);
        drop(known);
        // To close one may take a while.
        drop(old);
    }
}

/// What the window asks or says about it.
fn hurdle(error: &ConnectError) -> Hurdle {
    match error {
        ConnectError::UnknownHost(key) => Hurdle::Ask(Question::NewKey {
            kind: key.kind.clone(),
            fingerprint: key.fingerprint.clone(),
        }),
        ConnectError::ChangedKey { .. } | ConnectError::RevokedKey { .. } => {
            Hurdle::Ask(Question::BadKey(error.to_string()))
        }
        ConnectError::Login {
            why,
            key,
            takes_password,
            ..
        } => match (why, key) {
            (LoginFailure::PasswordNeeded, _) if *takes_password => {
                Hurdle::Ask(Question::Password { wrong: false })
            }
            (LoginFailure::PasswordRefused, _) if *takes_password => {
                Hurdle::Ask(Question::Password { wrong: true })
            }
            (LoginFailure::PassphraseNeeded, Some(key)) => Hurdle::Ask(Question::Passphrase {
                key: key.clone(),
                wrong: false,
            }),
            (LoginFailure::PassphraseWrong, Some(key)) => Hurdle::Ask(Question::Passphrase {
                key: key.clone(),
                wrong: true,
            }),
            _ => failed(error),
        },
        ConnectError::UntrustedServer(_) | ConnectError::Other(_) => failed(error),
    }
}

fn profile(server: &Server, said: &Said) -> RemoteProfile {
    RemoteProfile {
        protocol: match server.protocol {
            Protocol::Sftp => profile::Protocol::Sftp,
            Protocol::Ftps => profile::Protocol::Ftps,
            Protocol::Ftp => profile::Protocol::Ftp,
        },
        host: server.host.clone(),
        port: server.port,
        username: server.user.clone(),
        password: said.password.clone(),
        expected_fingerprint: said.trusts.clone(),
        ..RemoteProfile::default()
    }
}

fn nobody_waits() -> Hurdle {
    Hurdle::Failed(tr!("Nobody waits for the connection any more").into())
}

fn failed(error: &ConnectError) -> Hurdle {
    Hurdle::Failed(plain_error(&error.to_string()))
}

impl Said {
    fn take(&mut self, reply: &Reply) {
        match reply {
            Reply::Trust(fingerprint) => self.trusts = Some(fingerprint.clone()),
            Reply::Password(password) => {
                self.password = Some(password.text().into());
                self.proven = false;
            }
            Reply::Passphrase { key, passphrase } => {
                let passphrase = passphrase.as_ref().map(|secret| secret.text().into());
                self.passphrases.insert(key.clone(), passphrase);
            }
        }
    }

    /// Forgets what did not work of `tried`, so that it is not sent again. The user may have said
    /// something newer meanwhile, which stays. A password that never led in goes at any failure, as
    /// some servers hang up at a wrong one. A key that was left out comes back when no other way led
    /// in.
    fn forget(&mut self, hurdle: &Hurdle, tried: &Said) {
        let refused = match hurdle {
            Hurdle::Ask(Question::Password { wrong }) => *wrong,
            Hurdle::Ask(_) => false,
            Hurdle::Failed(_) => !self.proven,
        };
        if refused && self.password == tried.password {
            self.password = None;
        }
        self.passphrases.retain(|key, passphrase| {
            let failed = match hurdle {
                Hurdle::Ask(Question::Passphrase { key: asked, .. }) => key == asked,
                Hurdle::Ask(_) => false,
                Hurdle::Failed(_) => passphrase.is_none(),
            };
            !failed || tried.passphrases.get(key) != Some(passphrase)
        });
    }
}

/// Reads the folder at `path`. The one that the user starts in is an empty path, and `~/` is below
/// it.
fn read(session: &RemoteSession, path: &str, stop: &AtomicBool) -> anyhow::Result<FarFolder> {
    let path = match path.strip_prefix("~/") {
        None if !path.is_empty() => path.to_string(),
        below => {
            let start = session.start_folder()?.to_string_lossy().into_owned();
            match below {
                Some(below) => format!("{}/{below}", start.trim_end_matches('/')),
                None => start,
            }
        }
    };
    // An FTP server says it only through the folder around it, which it may not list, or without the
    // names that are hidden.
    let is_file = || match session.stat(Path::new(&path)) {
        Ok(stat) => Ok(!stat.is_dir),
        Err(error) if is_lost(&error) => Err(error),
        Err(_) => Ok(false),
    };
    let found = match list_entries(session, &path) {
        Err(error) if !is_lost(&error) && is_file()? => {
            anyhow::bail!(tr!("This is a file, not a folder."))
        }
        found => found?,
    };
    // Some FTP servers list nothing for a file, and others the file itself, by its name or by its
    // whole path.
    let itself = match (&found.entries[..], &found.left_out[..]) {
        ([], []) => true,
        ([one], []) => Path::new(&path).file_name() == one.path.file_name(),
        ([], [one]) => *one == path,
        _ => false,
    };
    if itself && path != "/" && is_file()? {
        anyhow::bail!(tr!("This is a file, not a folder."));
    }
    let until = Instant::now() + LINKS;
    let leads_to_folder = |entry: &RemoteEntry| {
        let looks = !stop.load(Ordering::Relaxed) && Instant::now() < until;
        // A link may lead nowhere.
        looks && session.stat(&entry.path).is_ok_and(|stat| stat.is_dir)
    };
    let files = found.entries.into_iter().map(|entry| FarFile {
        folder: entry.item.is_dir || (entry.link && leads_to_folder(&entry)),
        link: entry.link,
        size: entry.item.size.unwrap_or(0),
        modified: entry.modified.unwrap_or(0) as i64,
        name: entry.item.base,
    });
    Ok(FarFolder {
        files: files.collect(),
        path,
        left_out: found.left_out.len(),
    })
}

#[cfg(test)]
#[path = "servers_tests.rs"]
mod tests;
