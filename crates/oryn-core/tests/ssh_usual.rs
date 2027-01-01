//! Alone in its file, as libssh2 finds the agent through the environment of the process.
#![cfg(unix)]

#[path = "common/agent.rs"]
mod agent;
mod common;

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use oryn_core::services::remote::profile::RemoteProfile;
use oryn_core::services::remote::session::{Passphrases, RemoteSession};
use oryn_core::services::remote::{ConnectError, LoginFailure};

use agent::{hang_up_after, start_agent};
use common::{keygen, serve_with, start_sshd};

/// What a program says to an agent to get the list of its keys.
const ASKS_FOR_KEYS: u8 = 11;

fn lock(key: &Path) {
    let done = Command::new("ssh-keygen")
        .args(["-q", "-p", "-P", "", "-N", "open sesame", "-f"])
        .arg(key)
        .output()
        .unwrap();
    assert!(done.status.success());
}

fn copy(from: &Path, to: &Path) {
    for end in ["", "pub"] {
        std::fs::copy(from.with_extension(end), to.with_extension(end)).unwrap();
    }
}

/// An agent with the key `public`, which nobody waits for any more once it has shown it. Returns
/// the kinds of the messages that it got.
fn slow_agent(socket: &Path, public: &Path, stop: Arc<AtomicBool>) -> Receiver<u8> {
    use base64::Engine;
    let line = std::fs::read_to_string(public).unwrap();
    let key = line.split(' ').nth(1).unwrap();
    let key = base64::engine::general_purpose::STANDARD
        .decode(key)
        .unwrap();
    let listener = UnixListener::bind(socket).unwrap();
    let (send, heard) = channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut size = [0; 4];
        while stream.read_exact(&mut size).is_ok() {
            let mut message = vec![0; u32::from_be_bytes(size) as usize];
            stream.read_exact(&mut message).unwrap();
            send.send(message[0]).unwrap();
            let mut answer = vec![5]; // It failed.
            if message[0] == ASKS_FOR_KEYS {
                stop.store(true, Ordering::Relaxed);
                answer = vec![12, 0, 0, 0, 1];
                answer.extend((key.len() as u32).to_be_bytes());
                answer.extend(&key);
                answer.extend([0; 4]);
            }
            let size = (answer.len() as u32).to_be_bytes();
            stream.write_all(&[&size[..], &answer].concat()).unwrap();
        }
    });
    heard
}

#[test]
fn the_agent_comes_first_then_the_usual_keys_and_then_the_password() {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("agent");
    std::env::set_var("SSH_AUTH_SOCK", &socket);
    let Some((sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let ssh = root.path().join("ssh");
    std::fs::create_dir(&ssh).unwrap();
    let go_on = AtomicBool::new(false);
    let connect = |profile: &RemoteProfile, passphrases: &Passphrases| {
        let error = RemoteSession::connect_as_usual(profile, &ssh, passphrases, &go_on).err()?;
        assert!(!format!("{error} {error:?}").contains("sesame"));
        match error {
            ConnectError::Login {
                why,
                takes_password,
                key,
                ..
            } => Some((why, takes_password, key)),
            other => panic!("{other:?}"),
        }
    };
    let none = Passphrases::new();
    let nothing_left = Some((LoginFailure::NothingLeft, false, None));
    assert_eq!(connect(&profile, &none), nothing_left);
    assert!(ssh.join("known_hosts").is_file());

    // The server does not take this one, so nobody is asked for its passphrase.
    let stranger = keygen(root.path(), "stranger", "ed25519");
    lock(&stranger);
    copy(&stranger, &ssh.join("id_ed25519"));
    let unread = ssh.join("id_ecdsa");
    std::fs::write(&unread, "no key").unwrap();
    assert_eq!(connect(&profile, &none), nothing_left);
    // The one that cannot be read is told, as it may be the right one.
    let error = RemoteSession::connect_as_usual(&profile, &ssh, &none, &go_on).err();
    let said = error.unwrap().to_string();
    assert!(said.contains("takes no password. "), "{said}");
    assert!(said.contains(&*unread.to_string_lossy()), "{said}");

    let user = root.path().join("user");
    let usual = ssh.join("id_rsa");
    copy(&user, &usual);
    assert_eq!(connect(&profile, &none), None);

    lock(&usual);
    for public in [true, false] {
        if !public {
            std::fs::remove_file(usual.with_extension("pub")).unwrap();
            std::fs::remove_file(ssh.join("id_ed25519")).unwrap();
        }
        let with = |passphrase: Option<&str>| {
            let passphrase = passphrase.map(str::to_string);
            connect(&profile, &Passphrases::from([(usual.clone(), passphrase)]))
        };
        let asks = |why| Some((why, false, Some(usual.clone())));
        let needed = asks(LoginFailure::PassphraseNeeded);
        assert_eq!(connect(&profile, &none), needed, "{public}");
        assert_eq!(with(Some("")), needed, "{public}");
        assert_eq!(with(Some("sesame")), asks(LoginFailure::PassphraseWrong));
        assert_eq!(with(Some("open sesame")), None, "{public}");
        assert_eq!(with(None), nothing_left, "it is left out");
    }

    let stop = Arc::new(AtomicBool::new(false));
    let heard = slow_agent(&socket, &user.with_extension("pub"), stop.clone());
    let ended = RemoteSession::connect_as_usual(&profile, &ssh, &none, &stop);
    let error = ended.err().unwrap();
    assert!(error.to_string().contains("Nobody waits"), "{error}");
    assert_eq!(heard.iter().collect::<Vec<_>>(), [ASKS_FOR_KEYS]);
    std::fs::remove_file(&socket).unwrap();

    let agent = start_agent(&socket);
    let added = Command::new("ssh-add").arg("-q").arg(&user).status();
    assert!(added.unwrap().success());
    assert_eq!(connect(&profile, &none), None, "no file is opened");
    drop((agent, sshd));

    let host = root.path().join("host");
    let config = "PasswordAuthentication yes";
    let Some(_sshd) = serve_with(root.path(), profile.port, &[&host], config) else {
        return;
    };
    // Nobody on this machine, so that no real account sees a wrong password.
    let mut nobody = RemoteProfile {
        username: "oryn-test-nobody".into(),
        ..profile
    };
    std::fs::remove_file(&usual).unwrap();
    let needed = Some((LoginFailure::PasswordNeeded, true, None));
    assert_eq!(connect(&nobody, &none), needed);
    // When the server hangs up after some of many keys, no other key is tried. A password is left.
    let _ = std::fs::remove_file(&socket);
    let _agent = start_agent(&socket);
    for n in 0..8 {
        let key = keygen(root.path(), &format!("stranger-{n}"), "ed25519");
        let added = Command::new("ssh-add").arg("-q").arg(key).status();
        assert!(added.unwrap().success());
    }
    let short = RemoteProfile {
        port: hang_up_after(10, nobody.port),
        ..nobody.clone()
    };
    assert_eq!(connect(&short, &none), needed);
    nobody.password = Some("sesame".into());
    let refused = Some((LoginFailure::PasswordRefused, true, None));
    assert_eq!(connect(&nobody, &none), refused);
}
