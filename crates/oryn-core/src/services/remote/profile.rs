use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::value::{to_raw_value, RawValue};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::json_store;

/// Stands for a saved password, which is never shown.
const HIDDEN: &str = "••••••••";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AuthMethod {
    Password,
    Key,
    Agent,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Protocol {
    #[default]
    Sftp,
    Ftps,
    Ftp,
}

impl Protocol {
    pub fn default_port(self) -> u16 {
        match self {
            Protocol::Sftp => 22,
            Protocol::Ftps | Protocol::Ftp => 21,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Sftp => "SFTP",
            Protocol::Ftps => "FTPS",
            Protocol::Ftp => "FTP",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RemoteProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth_type: AuthMethod,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_path: Option<String>,
    /// Without effect: use `expected_fingerprint` to accept a key. This took any key of a new server
    /// without a question. It stays in the file for older versions of Oryn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_unknown_host: Option<bool>,
    /// The key to accept, as `SHA256:…`, when known_hosts has none for the server. What known_hosts
    /// says about the server counts more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_fingerprint: Option<String>,
}

/// Without the password and the passphrase, so that no log and no error text can have them.
impl fmt::Debug for RemoteProfile {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let hidden = |secret: &Option<String>| secret.as_ref().map(|_| HIDDEN);
        f.debug_struct("RemoteProfile")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("protocol", &self.protocol)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("auth_type", &self.auth_type)
            .field("password", &hidden(&self.password))
            .field("key_path", &self.key_path)
            .field("passphrase", &hidden(&self.passphrase))
            .field("initial_path", &self.initial_path)
            .field("accept_unknown_host", &self.accept_unknown_host)
            .field("expected_fingerprint", &self.expected_fingerprint)
            .finish()
    }
}

impl Default for RemoteProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "New Connection".into(),
            protocol: Protocol::Sftp,
            host: "localhost".into(),
            port: 22,
            username: "root".into(),
            auth_type: AuthMethod::Password,
            password: None,
            key_path: None,
            passphrase: None,
            initial_path: Some("/".into()),
            accept_unknown_host: None,
            expected_fingerprint: None,
        }
    }
}

pub fn get_profiles_file_path() -> Result<PathBuf> {
    let mut config_dir = match std::env::var_os("ORYN_DATA_DIR") {
        Some(custom) => PathBuf::from(custom),
        None => {
            let mut d = dirs::config_dir().context("Failed to find system config directory")?;
            d.push("Oryn");
            d
        }
    };
    if !config_dir.exists() {
        fs::create_dir_all(&config_dir).context("Failed to create Oryn config directory")?;
    }
    config_dir.push("remote_profiles.json");
    Ok(config_dir)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!(
        "{nanos:x}-{:x}-{:x}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// The entries of the file as they are written there. One that this Oryn does not understand, such as
/// a server with a protocol of a newer one, stays in the file as it is.
type Entries = Vec<Box<RawValue>>;

fn understood(entry: &RawValue) -> Option<RemoteProfile> {
    serde_json::from_str(entry.get()).ok()
}

/// `profile` as an entry. What the `old` one has besides the values that Oryn knows stays as it is
/// written.
fn entry(
    profile: &RemoteProfile,
    old: Option<(&RawValue, &RemoteProfile)>,
) -> Result<Box<RawValue>> {
    let new = to_raw_value(profile)?;
    let Some((raw, old)) = old else {
        return Ok(new);
    };
    let object = |raw: &RawValue| serde_json::from_str::<json_store::Object>(raw.get());
    let mut all = object(raw)?;
    all.update(&object(&to_raw_value(old)?)?, object(&new)?);
    Ok(to_raw_value(&all)?)
}

/// Where the list really is. A link to a file that is away is an error: that file has the servers.
fn real_path(path: &Path) -> std::io::Result<Option<PathBuf>> {
    match fs::canonicalize(path) {
        Ok(real) => Ok(Some(real)),
        Err(e) if e.kind() == ErrorKind::NotFound && fs::symlink_metadata(path).is_err() => {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Fails for a list that is damaged or cannot be read now, so that nothing is saved over it.
fn read_entries() -> Result<Entries> {
    let path = get_profiles_file_path()?;
    let read = || -> Result<Entries> {
        match real_path(&path)? {
            Some(real) => Ok(serde_json::from_slice(&fs::read(real)?)?),
            None => Ok(Vec::new()),
        }
    };
    read().with_context(|| format!("Failed to read the saved servers in {}", path.display()))
}

/// Writes through a link, and leaves the link in place.
fn write_entries(entries: &Entries) -> Result<()> {
    let path = get_profiles_file_path()?;
    real_path(&path)
        .and_then(|real| json_store::save_private(real.as_deref().unwrap_or(&path), entries))
        .with_context(|| format!("Failed to save the servers in {}", path.display()))
}

/// The saved servers that this Oryn understands. A list that is damaged is an error and stays as it is.
pub fn load_profiles() -> Result<Vec<RemoteProfile>> {
    let mut entries = read_entries()?;
    let mut profiles = Vec::new();
    let mut new_ids = false;
    for raw in &mut entries {
        let Some(mut profile) = understood(raw) else {
            tracing::warn!("a saved server is not understood, and stays in the file");
            continue;
        };
        if profile.id.is_empty() {
            assign_id(&mut profile);
            *raw = entry(&profile, Some((raw, &profile)))?;
            new_ids = true;
        }
        profiles.push(profile);
    }
    if new_ids {
        if let Err(e) = write_entries(&entries) {
            tracing::warn!("could not save the backfilled server ids: {e:#}");
        }
    }
    Ok(profiles)
}

pub fn assign_id(profile: &mut RemoteProfile) {
    if profile.id.is_empty() {
        profile.id = new_id();
    }
}

impl RemoteProfile {
    pub fn sanitized(&self) -> Self {
        let mut copy = self.clone();
        if copy.password.is_some() {
            copy.password = Some(HIDDEN.into());
        }
        if copy.passphrase.is_some() {
            copy.passphrase = Some(HIDDEN.into());
        }
        copy
    }
}

pub fn save_profile(mut profile: RemoteProfile) -> Result<Vec<RemoteProfile>> {
    assign_id(&mut profile);
    let mut entries = read_entries()?;
    let found = entries.iter_mut().find_map(|raw| {
        let old = understood(raw).filter(|old| old.id == profile.id)?;
        Some((raw, old))
    });
    match found {
        Some((raw, old)) => {
            fill_in(&mut profile, Some(&old));
            *raw = entry(&profile, Some((raw, &old)))?;
        }
        None => {
            fill_in(&mut profile, None);
            entries.push(entry(&profile, None)?);
        }
    }
    write_entries(&entries)?;
    load_profiles()
}

/// Fills in what the caller did not see or left out, from the saved server.
///
/// With another protocol, host or port it is another server, and gets neither the password nor the
/// key of the old one. A password that equals the saved one goes then as well: it may be typed again
/// or only sent back as it was loaded, and nothing here tells which. The passphrase stays with its
/// key file, as it never leaves this computer.
fn fill_in(profile: &mut RemoteProfile, old: Option<&RemoteProfile>) {
    let address = |p: &RemoteProfile| (p.protocol, p.host.clone(), p.port);
    let same = old.filter(|old| address(old) == address(profile));
    let hidden = |secret: &Option<String>| secret.as_deref() == Some(HIDDEN);
    let sent_back = old.is_some_and(|old| old.password == profile.password);
    if hidden(&profile.password) || (sent_back && same.is_none()) {
        profile.password = same.and_then(|old| old.password.clone());
    }
    if hidden(&profile.passphrase) {
        let same_key = old.filter(|old| old.key_path == profile.key_path);
        profile.passphrase = same_key.and_then(|old| old.passphrase.clone());
    }
    let pin = &mut profile.expected_fingerprint;
    match (same, old) {
        (Some(old), _) if pin.is_none() => pin.clone_from(&old.expected_fingerprint),
        (None, Some(old)) if *pin == old.expected_fingerprint => *pin = None,
        _ if pin.as_deref() == Some("") => *pin = None,
        _ => {}
    }
    let in_file =
        |secret: fn(&RemoteProfile) -> &Option<String>| old.and_then(|p| secret(p).as_ref());
    if profile.password.as_ref() != in_file(|p| &p.password) {
        profile.password = None;
    }
    if profile.passphrase.as_ref() != in_file(|p| &p.passphrase) {
        profile.passphrase = None;
    }
}

pub fn delete_profile(id: &str) -> Result<Vec<RemoteProfile>> {
    let mut entries = read_entries()?;
    entries.retain(|raw| understood(raw).is_none_or(|profile| profile.id != id));
    write_entries(&entries)?;
    load_profiles()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_id_gives_an_empty_id_a_value_and_keeps_it() {
        let mut p = RemoteProfile::default();
        assign_id(&mut p);
        let first = p.id.clone();
        assert!(!first.is_empty());
        assert!(!first.contains('/'));
        assign_id(&mut p);
        assert_eq!(p.id, first);
        let mut q = RemoteProfile::default();
        assign_id(&mut q);
        assert_ne!(q.id, first);
    }

    #[test]
    fn test_profile_serialization() {
        let p = RemoteProfile {
            id: "srv1".into(),
            name: "Server 1".into(),
            protocol: Protocol::Ftps,
            host: "192.168.1.100".into(),
            port: 22,
            username: "admin".into(),
            auth_type: AuthMethod::Password,
            password: Some("secret".into()),
            key_path: None,
            passphrase: None,
            initial_path: Some("/home/admin".into()),
            accept_unknown_host: Some(true),
            expected_fingerprint: Some("SHA256:abc123xyz".into()),
        };
        let json = serde_json::to_string(&p).unwrap();
        let parsed: RemoteProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "srv1");
        assert_eq!(parsed.accept_unknown_host, Some(true));
        assert_eq!(parsed.host, "192.168.1.100");
        assert_eq!(parsed.protocol, Protocol::Ftps);
    }

    #[test]
    fn a_profile_saved_before_ftp_loads_as_sftp() {
        let old =
            r#"{"id":"a","name":"Box","host":"h","port":2222,"username":"u","auth_type":"Key"}"#;
        let parsed: RemoteProfile = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.protocol, Protocol::Sftp);
        assert_eq!(parsed.port, 2222);
        assert_eq!(parsed.auth_type, AuthMethod::Key);
    }

    #[test]
    fn each_protocol_has_its_port_and_label() {
        assert_eq!(Protocol::Sftp.default_port(), 22);
        assert_eq!(Protocol::Ftps.default_port(), 21);
        assert_eq!(Protocol::Ftp.default_port(), 21);
        assert_eq!(
            [Protocol::Sftp, Protocol::Ftps, Protocol::Ftp].map(Protocol::label),
            ["SFTP", "FTPS", "FTP"]
        );
    }

    fn all_hidden() -> RemoteProfile {
        RemoteProfile {
            password: Some(HIDDEN.into()),
            passphrase: Some(HIDDEN.into()),
            ..RemoteProfile::default()
        }
    }

    #[test]
    fn another_server_gets_no_secret_of_the_old_one() {
        let old = RemoteProfile {
            host: "one.example".into(),
            password: Some("pw".into()),
            passphrase: Some("pp".into()),
            expected_fingerprint: Some("SHA256:abc".into()),
            ..RemoteProfile::default()
        };
        let saved = |change: fn(&mut RemoteProfile), old: Option<&RemoteProfile>| {
            let mut new = old.unwrap_or(&RemoteProfile::default()).clone();
            change(&mut new);
            fill_in(&mut new, old);
            (new.password, new.passphrase, new.expected_fingerprint)
        };
        let all = (
            old.password.clone(),
            old.passphrase.clone(),
            old.expected_fingerprint.clone(),
        );
        let old = Some(&old);
        assert_eq!(saved(|p| *p = p.sanitized(), old), all);
        assert_eq!(saved(|p| p.expected_fingerprint = None, old), all);
        let cleared = saved(|p| p.expected_fingerprint = Some(String::new()), old);
        assert_eq!(cleared.2, None);

        let nothing = (None, None, None);
        let passphrase = (None, Some("pp".into()), None);
        assert_eq!(saved(|p| p.host = "two".into(), old), passphrase);
        assert_eq!(saved(|p| p.port = 2222, old), passphrase);
        assert_eq!(saved(|p| p.protocol = Protocol::Ftp, old), passphrase);
        let hidden = |p: &mut RemoteProfile| {
            *p = p.sanitized();
            p.host = "two".into();
        };
        assert_eq!(saved(hidden, old), passphrase);
        let other_key = |p: &mut RemoteProfile| {
            *p = p.sanitized();
            p.host = "two".into();
            p.key_path = Some("other".into());
        };
        assert_eq!(saved(other_key, old), nothing);
        assert_eq!(saved(|p| *p = all_hidden(), None), nothing);

        let new = |p: &mut RemoteProfile| {
            p.host = "two".into();
            p.password = Some("new".into());
            p.expected_fingerprint = Some("SHA256:new".into());
        };
        let expected = (None, Some("pp".into()), Some("SHA256:new".into()));
        assert_eq!(saved(new, old), expected);

        let typed = |p: &mut RemoteProfile| {
            p.password = Some("typed".into());
            p.passphrase = Some("typed".into());
        };
        assert_eq!(saved(typed, old), (None, None, all.2.clone()));
        assert_eq!(saved(typed, None), nothing);
    }

    #[test]
    fn debug_hides_the_secrets() {
        let p = RemoteProfile {
            host: "box.example".into(),
            password: Some("hunter2".into()),
            passphrase: Some("open sesame".into()),
            ..RemoteProfile::default()
        };
        let shown = format!("{p:?} {p:#?}");
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(!shown.contains("open sesame"), "{shown}");
        assert!(shown.contains("box.example"), "{shown}");
        assert!(format!("{:?}", RemoteProfile::default()).contains("password: None"));
    }

    #[test]
    fn a_sanitized_ftp_profile_hides_its_password() {
        let p = RemoteProfile {
            protocol: Protocol::Ftp,
            password: Some("secret".into()),
            ..RemoteProfile::default()
        };
        let shown = format!("{:?}", p.sanitized());
        assert!(!shown.contains("secret"), "{shown}");
        assert!(shown.contains("Ftp"), "{shown}");
    }
}
