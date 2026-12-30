use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_unknown_host: Option<bool>,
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

/// The saved servers. A damaged file is kept beside the new one, as `remote_profiles.json.bad`.
pub fn load_profiles() -> Result<Vec<RemoteProfile>> {
    let path = get_profiles_file_path()?;
    match fs::File::open(&path) {
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        // A list that cannot be read now must not be replaced.
        Err(e) => {
            return Err(e)
                .with_context(|| format!("Failed to read profiles from {}", path.display()))
        }
    }
    let mut profiles: Vec<RemoteProfile> = json_store::load(&path, |_| true).unwrap_or_default();
    if profiles.iter().any(|p| p.id.is_empty()) {
        for profile in profiles.iter_mut().filter(|p| p.id.is_empty()) {
            profile.id = new_id();
        }
        if let Err(e) = save_profiles(&profiles) {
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

pub fn save_profiles(profiles: &[RemoteProfile]) -> Result<()> {
    let path = get_profiles_file_path()?;
    json_store::save_private(&path, profiles)
        .with_context(|| format!("Failed to write profiles to {}", path.display()))
}

pub fn save_profile(mut profile: RemoteProfile) -> Result<Vec<RemoteProfile>> {
    assign_id(&mut profile);
    let mut profiles = load_profiles()?;
    if let Some(pos) = profiles.iter().position(|p| p.id == profile.id) {
        if profile.password.as_deref() == Some(HIDDEN) {
            profile.password = profiles[pos].password.clone();
        }
        if profile.passphrase.as_deref() == Some(HIDDEN) {
            profile.passphrase = profiles[pos].passphrase.clone();
        }
        match profile.expected_fingerprint.as_deref() {
            None => profile.expected_fingerprint = profiles[pos].expected_fingerprint.clone(),
            Some("") => profile.expected_fingerprint = None,
            Some(_) => {}
        }
        profiles[pos] = profile;
    } else {
        profiles.push(profile);
    }
    save_profiles(&profiles)?;
    Ok(profiles)
}

pub fn delete_profile(id: &str) -> Result<Vec<RemoteProfile>> {
    let mut profiles = load_profiles()?;
    profiles.retain(|p| p.id != id);
    save_profiles(&profiles)?;
    Ok(profiles)
}

pub fn pin_fingerprint(id: &str, fingerprint: &str) -> Result<()> {
    if id.is_empty() {
        return Ok(());
    }
    let mut profiles = load_profiles()?;
    let Some(prof) = profiles.iter_mut().find(|p| p.id == id) else {
        return Ok(());
    };
    if prof.expected_fingerprint.is_some() {
        return Ok(());
    }
    prof.expected_fingerprint = Some(format!("SHA256:{}", fingerprint));
    save_profiles(&profiles)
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
