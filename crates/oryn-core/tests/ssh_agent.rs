//! Alone in its file, as libssh2 finds the agent through the environment of the process.
#![cfg(unix)]

mod common;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use oryn_core::services::remote::profile::{AuthMethod, RemoteProfile};
use oryn_core::services::remote::session::RemoteSession;
use oryn_core::services::remote::{ConnectError, LoginFailure};

use common::{keygen, start_sshd};

struct Agent(Child);

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_agent(socket: &Path) -> Agent {
    let agent = Command::new("ssh-agent")
        .arg("-D")
        .arg("-a")
        .arg(socket)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Agent(agent)
}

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

    drop(agent);
    let _ = std::fs::remove_file(&socket);
    profile.port = break_when_asked(&socket, profile.port);
    let error = connect(&profile);
    assert!(matches!(error, Some(ConnectError::Other(_))), "{error:?}");
}
