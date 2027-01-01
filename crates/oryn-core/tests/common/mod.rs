use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use oryn_core::services::remote::profile::{AuthMethod, RemoteProfile};

pub struct Sshd {
    child: Child,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub fn keygen(dir: &Path, name: &str, kind: &str) -> PathBuf {
    let key = dir.join(name);
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", kind, "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(status.success());
    key
}

pub fn fingerprint(key: &Path) -> String {
    let out = Command::new("ssh-keygen")
        .args(["-lf"])
        .arg(key.with_extension("pub"))
        .args(["-E", "sha256"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .find(|t| t.starts_with("SHA256:"))
        .unwrap()
        .to_string()
}

/// The runners of CI have a server, except on Windows, so a test that is skipped there is a mistake.
fn skipped(why: &str) {
    eprintln!("skipped: {why}");
    let must_run = cfg!(unix) && std::env::var_os("CI").is_some();
    assert!(!must_run, "in CI this test must run, but {why}");
}

fn has_sshd() -> bool {
    let found = Path::new("/usr/sbin/sshd").exists()
        && Command::new("ssh-keygen").arg("-V").output().is_ok();
    if !found {
        skipped("sshd or ssh-keygen is not available on this machine");
    }
    found
}

/// Starts a server that shows `host_keys` and lets the key `user` in `dir` log in.
pub fn serve(dir: &Path, port: u16, host_keys: &[&Path]) -> Option<Sshd> {
    serve_with(dir, port, host_keys, "")
}

/// As [`serve`], with lines of its own in the config, which come first and so count more.
pub fn serve_with(dir: &Path, port: u16, host_keys: &[&Path], config: &str) -> Option<Sshd> {
    let own = config;
    let host_keys: String = host_keys
        .iter()
        .map(|key| format!("HostKey {}\n", key.display()))
        .collect();
    let config = dir.join("sshd_config");
    std::fs::write(
        &config,
        format!(
            "{own}\nPort {port}\nListenAddress 127.0.0.1\n{host_keys}PidFile {}\nAuthorizedKeysFile {}\nStrictModes no\nUsePAM no\nPasswordAuthentication no\nChallengeResponseAuthentication no\nSubsystem sftp internal-sftp\n",
            dir.join("pid").display(),
            dir.join("user.pub").display(),
        ),
    )
    .unwrap();
    // Newer servers shut out an address for a while after a few refused logins. Older ones do not know
    // the option.
    let patient = ["-o", "PerSourcePenalties=no"];
    let knows_it = Command::new("/usr/sbin/sshd")
        .arg("-t")
        .arg("-f")
        .arg(&config)
        .args(patient)
        .output()
        .is_ok_and(|out| out.status.success());
    let start = || {
        let child = Command::new("/usr/sbin/sshd")
            .arg("-D")
            .arg("-f")
            .arg(&config)
            .args(patient.iter().filter(|_| knows_it))
            .arg("-E")
            .arg(dir.join("sshd.log"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Sshd { child }
    };
    let mut server = start();
    let started = Instant::now();
    // It writes its number once it listens. A connection could still reach the server that had the
    // port before.
    let listens = |server: &Sshd| {
        let number = std::fs::read_to_string(dir.join("pid")).unwrap_or_default();
        number.trim() == server.child.id().to_string()
    };
    while !listens(&server) {
        if started.elapsed() > Duration::from_secs(5) {
            skipped("sshd did not start within 5 seconds");
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
        // It ends when the port is not free yet.
        if server.child.try_wait().unwrap().is_some() {
            server = start();
        }
    }
    Some(server)
}

/// A server with one Ed25519 key, and a profile that accepts this key.
pub fn start_sshd(dir: &Path) -> Option<(Sshd, RemoteProfile)> {
    if !has_sshd() {
        return None;
    }
    let host = keygen(dir, "host", "ed25519");
    let user = keygen(dir, "user", "ed25519");
    let port = free_port();
    let server = serve(dir, port, &[&host])?;
    let username = String::from_utf8_lossy(&Command::new("id").arg("-un").output().unwrap().stdout)
        .trim()
        .to_string();
    let profile = RemoteProfile {
        id: "itest-server".into(),
        name: "Test server".into(),
        host: "127.0.0.1".into(),
        port,
        username,
        auth_type: AuthMethod::Key,
        key_path: Some(user.to_string_lossy().into_owned()),
        expected_fingerprint: Some(fingerprint(&host)),
        ..RemoteProfile::default()
    };
    Some((server, profile))
}
