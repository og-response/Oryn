#![cfg(unix)]

use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use oryn_core::services::fs_transfer::sink::ProgressSink;
use oryn_core::services::fs_transfer::OverwritePolicy;
use oryn_core::services::remote::profile::{AuthMethod, RemoteProfile};
use oryn_core::services::remote::session::RemoteSession;
use oryn_core::services::remote::{mount, transfer};
use parking_lot::Mutex;

const LOG: &str = "ORYN_TEST_SFTP_LOG";
const CLOSE_STATUS: &str = "ORYN_TEST_SFTP_CLOSE";
const SERVER_TEST: &str = "plays_the_server_when_sshd_starts_it";

const OK: u32 = 0;
const END: u32 = 1;
const NO_SUCH_FILE: u32 = 2;
const FAILURE: u32 = 4;

const INIT: u8 = 1;
const OPEN: u8 = 3;
const CLOSE: u8 = 4;
const WRITE: u8 = 6;
const LSTAT: u8 = 7;
const OPEN_DIR: u8 = 11;
const READ_DIR: u8 = 12;
const REMOVE: u8 = 13;
const STAT: u8 = 17;
const RENAME: u8 = 18;
const VERSION: u8 = 2;
const STATUS: u8 = 101;
const HANDLE: u8 = 102;

fn text(value: &[u8]) -> Vec<u8> {
    [&(value.len() as u32).to_be_bytes()[..], value].concat()
}

fn answer(kind: u8, body: &[u8], close_status: u32) -> Vec<u8> {
    if kind == INIT {
        return [&[VERSION][..], &3u32.to_be_bytes()].concat();
    }
    let (id, rest) = body.split_at(4);
    let handle = |name: &[u8]| [&[HANDLE][..], id, &text(name)].concat();
    let status = |code: u32| {
        let parts = [
            &[STATUS][..],
            id,
            &code.to_be_bytes(),
            &text(b""),
            &text(b""),
        ];
        parts.concat()
    };
    match kind {
        OPEN => handle(b"file"),
        OPEN_DIR => handle(b"folder"),
        READ_DIR => status(END),
        CLOSE if rest == text(b"file") => status(close_status),
        CLOSE | WRITE | REMOVE | RENAME => status(OK),
        LSTAT | STAT => status(NO_SUCH_FILE),
        _ => status(FAILURE),
    }
}

#[test]
fn plays_the_server_when_sshd_starts_it() {
    let Some(log) = std::env::var_os(LOG) else {
        return;
    };
    let close_status = std::env::var(CLOSE_STATUS).unwrap().parse().unwrap();
    let mut log = File::create(log).unwrap();
    let mut requests = std::io::stdin().lock();
    let mut answers = File::options().write(true).open("/dev/fd/3").unwrap();
    let mut length = [0; 4];
    while requests.read_exact(&mut length).is_ok() {
        let mut packet = vec![0; u32::from_be_bytes(length) as usize];
        requests.read_exact(&mut packet).unwrap();
        writeln!(log, "{}", packet[0]).unwrap();
        let reply = answer(packet[0], &packet[1..], close_status);
        answers.write_all(&text(&reply)).unwrap();
    }
}

struct Sshd(Child);

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Silent;

impl ProgressSink for Silent {
    fn emit(&self, _: serde_json::Value) {}

    fn is_aborted(&self) -> bool {
        false
    }
}

fn output(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap();
    assert!(out.status.success(), "{program} {args:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn keygen(dir: &Path, name: &str) -> PathBuf {
    let key = dir.join(name);
    let path = key.to_str().unwrap();
    output("ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-f", path]);
    key
}

fn start_server(dir: &Path, close_status: u32) -> Option<(Sshd, RemoteProfile)> {
    if !Path::new("/usr/sbin/sshd").exists() {
        let must_run = std::env::var_os("CI").is_some();
        assert!(!must_run, "in CI this test must run, but there is no sshd");
        eprintln!("skipped: sshd is not available on this machine");
        return None;
    }
    let host = keygen(dir, "host");
    let user = keygen(dir, "user");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let config = dir.join("sshd_config");
    let pid = dir.join("pid");
    let command = format!(
        "{LOG}='{}' {CLOSE_STATUS}={close_status} exec '{}' --exact {SERVER_TEST} --nocapture 3>&1 >/dev/null",
        dir.join("requests").display(),
        std::env::current_exe().unwrap().display(),
    );
    let lines = [
        format!("Port {port}"),
        "ListenAddress 127.0.0.1".into(),
        format!("HostKey {}", host.display()),
        format!("PidFile {}", pid.display()),
        format!("AuthorizedKeysFile {}", dir.join("user.pub").display()),
        "StrictModes no".into(),
        "UsePAM no".into(),
        "PasswordAuthentication no".into(),
        "Subsystem sftp internal-sftp".into(),
        format!("ForceCommand {command}"),
    ];
    std::fs::write(&config, lines.join("\n") + "\n").unwrap();
    let child = Command::new("/usr/sbin/sshd")
        .arg("-D")
        .arg("-f")
        .arg(&config)
        .arg("-E")
        .arg(dir.join("sshd.log"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let server = Sshd(child);
    let started = Instant::now();
    while !pid.exists() {
        let log = || std::fs::read_to_string(dir.join("sshd.log"));
        let waited = started.elapsed();
        assert!(waited < Duration::from_secs(10), "no sshd: {:?}", log());
        std::thread::sleep(Duration::from_millis(20));
    }
    let shown = output(
        "ssh-keygen",
        &["-lf", host.to_str().unwrap(), "-E", "sha256"],
    );
    let profile = RemoteProfile {
        host: "127.0.0.1".into(),
        port,
        username: output("id", &["-un"]),
        auth_type: AuthMethod::Key,
        key_path: Some(user.to_string_lossy().into_owned()),
        expected_fingerprint: shown.split_whitespace().nth(1).map(str::to_string),
        ..RemoteProfile::default()
    };
    Some((server, profile))
}

fn upload(close_status: u32) -> Option<(transfer::UploadOutcome, Vec<u8>)> {
    let root = tempfile::tempdir().unwrap();
    let (_server, profile) = start_server(root.path(), close_status)?;
    std::env::set_var("HOME", root.path());
    let source = root.path().join("only-copy.txt");
    std::fs::write(&source, "the only copy").unwrap();
    let session = RemoteSession::connect(&profile).unwrap();
    let id = format!("close-{close_status}");
    mount::mount(&id, "Test", Arc::new(Mutex::new(session)));
    let policy = OverwritePolicy::Skip;
    let outcome = transfer::upload(&id, &[source], "/", policy, &[], &Silent);
    mount::unmount(&id);
    let requests = std::fs::read_to_string(root.path().join("requests")).unwrap();
    let kinds = requests.lines().map(|line| line.parse().unwrap());
    Some((outcome, kinds.collect()))
}

#[test]
fn a_file_counts_as_sent_only_when_the_server_could_close_it() {
    let Some((sent, requests)) = upload(OK) else {
        return;
    };
    assert_eq!(sent.report.failed, []);
    assert_eq!(sent.sent.len(), 1);
    assert!(requests.contains(&RENAME));
    assert!(!requests.contains(&REMOVE));

    let (refused, requests) = upload(FAILURE).unwrap();
    assert_eq!(refused.report.failed.len(), 1);
    assert_eq!(refused.report.done, 0);
    assert_eq!(refused.sent, []);
    assert_eq!(refused.landed, Vec::<PathBuf>::new());
    assert!(
        !requests.contains(&RENAME),
        "the unfinished file took the name"
    );
    assert!(
        requests.contains(&REMOVE),
        "the unfinished file was left behind"
    );
}
