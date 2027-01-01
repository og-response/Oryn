//! Alone in its file, as libssh2 finds the agent through the environment of the process.
#![cfg(unix)]

#[path = "common/agent.rs"]
mod agent;
mod common;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use oryn_core::services::remote::ftp::test_support;
use oryn_core::services::remote::profile::{AuthMethod, RemoteProfile};
use oryn_core::services::remote::session::RemoteSession;
use oryn_core::services::remote::{ConnectError, LoginFailure};

use agent::{hang_up_after, start_agent};
use common::{keygen, start_sshd};

/// A way to the server at `port` that breaks when the agent at `socket` is asked for its keys, of
/// which it names two.
fn break_when_asked(socket: &Path, port: u16) -> u16 {
    let way = TcpListener::bind("127.0.0.1:0").unwrap();
    let agent = UnixListener::bind(socket).unwrap();
    let own = way.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (client, _) = way.accept().unwrap();
        let server = TcpStream::connect(("127.0.0.1", port)).unwrap();
        for (mut from, mut to) in [
            (client.try_clone().unwrap(), server.try_clone().unwrap()),
            (server, client.try_clone().unwrap()),
        ] {
            std::thread::spawn(move || std::io::copy(&mut from, &mut to));
        }
        let (mut asked, _) = agent.accept().unwrap();
        asked.read_exact(&mut [0; 5]).unwrap();
        client.shutdown(Shutdown::Both).unwrap();
        let mut answer = vec![12, 0, 0, 0, 2];
        for key in [7u8, 8] {
            let mut blob = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
            blob.extend([key; 32]);
            answer.extend((blob.len() as u32).to_be_bytes());
            answer.extend(blob);
            answer.extend([0; 4]);
        }
        asked
            .write_all(&(answer.len() as u32).to_be_bytes())
            .unwrap();
        asked.write_all(&answer).unwrap();
        let _ = asked.read(&mut [0]);
    });
    own
}

fn ask_before_signing(socket: &Path, agent: &Path, wait: Duration) {
    const SIGN: u8 = 13;
    let listener = UnixListener::bind(socket).unwrap();
    let mut agent = UnixStream::connect(agent).unwrap();
    std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let message = |from: &mut UnixStream| {
            let mut length = [0; 4];
            from.read_exact(&mut length).ok()?;
            let mut body = vec![0; u32::from_be_bytes(length) as usize];
            from.read_exact(&mut body).ok()?;
            Some([&length[..], &body].concat())
        };
        while let Some(asked) = message(&mut client) {
            if asked[4] == SIGN {
                std::thread::sleep(wait);
            }
            agent.write_all(&asked).unwrap();
            let answer = message(&mut agent).unwrap();
            client.write_all(&answer).unwrap();
        }
    });
}

#[test]
fn the_keys_of_an_agent_are_tried() {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("agent");
    std::env::set_var("SSH_AUTH_SOCK", &socket);
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let mut profile = RemoteProfile {
        auth_type: AuthMethod::Agent,
        ..profile
    };
    let connect = |profile: &RemoteProfile| {
        let file = root.path().join("ssh").join("known_hosts");
        RemoteSession::connect_with_known_hosts(profile, &file).err()
    };
    let nothing_left = |error: Option<ConnectError>| match error {
        Some(ConnectError::Login { why, .. }) => assert_eq!(why, LoginFailure::NothingLeft),
        other => panic!("{other:?}"),
    };
    nothing_left(connect(&profile));

    let agent = start_agent(&socket);
    let add = |key: &Path| {
        let added = Command::new("ssh-add").arg("-q").arg(key).status().unwrap();
        assert!(added.success());
    };
    nothing_left(connect(&profile));
    add(&keygen(root.path(), "stranger", "ed25519"));
    nothing_left(connect(&profile));
    add(&root.path().join("user"));
    assert!(connect(&profile).is_none());

    let slow = root.path().join("slow");
    ask_before_signing(&slow, &socket, Duration::from_secs(2));
    std::env::set_var("SSH_AUTH_SOCK", &slow);
    test_support::set_timeout(Duration::from_secs(1));
    let slowly = connect(&profile);
    assert!(slowly.is_none(), "{slowly:?}");
    test_support::set_timeout(Duration::from_secs(30));
    std::env::set_var("SSH_AUTH_SOCK", &socket);

    let emptied = Command::new("ssh-add").args(["-q", "-D"]).status().unwrap();
    assert!(emptied.success());
    for n in 0..8 {
        add(&keygen(root.path(), &format!("stranger-{n}"), "ed25519"));
    }
    let error = connect(&profile);
    let said = error.as_ref().map(ToString::to_string).unwrap_or_default();
    // Most servers hang up after some of them, but the one of macOS 27 hears them all.
    if !said.contains("may allow no more tries") {
        // What the server says about it may come into the file a little later.
        std::thread::sleep(Duration::from_millis(500));
        let log = std::fs::read_to_string(root.path().join("sshd.log")).unwrap();
        let hung_up = log.contains("Too many authentication failures");
        let heard_all = said.contains("took no key of the SSH agent");
        assert!(heard_all && !hung_up, "{error:?}\n{log}");
    }
    nothing_left(error);
    // One that hangs up on every system.
    let short = RemoteProfile {
        port: hang_up_after(10, profile.port),
        ..profile.clone()
    };
    let error = connect(&short);
    let said = error.as_ref().map(ToString::to_string).unwrap_or_default();
    assert!(said.contains("may allow no more tries"), "{error:?}");
    nothing_left(error);

    drop(agent);
    let _ = std::fs::remove_file(&socket);
    profile.port = break_when_asked(&socket, profile.port);
    let error = connect(&profile);
    assert!(matches!(error, Some(ConnectError::Other(_))), "{error:?}");
}
