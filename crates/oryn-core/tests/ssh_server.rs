mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use oryn_core::services::remote::ftp::test_support;
use oryn_core::services::remote::profile::RemoteProfile;
use oryn_core::services::remote::session::RemoteSession;

use common::start_sshd;

#[test]
fn a_silent_server_is_given_up() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let profile = RemoteProfile {
        host: "127.0.0.1".into(),
        port: silent.local_addr().unwrap().port(),
        ..RemoteProfile::default()
    };
    test_support::set_timeout(Duration::from_millis(200));
    let started = Instant::now();
    let error = RemoteSession::connect(&profile).err().unwrap();
    assert!(format!("{error:#}").contains("SSH handshake failed"));
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// Passes everything on to the server at `port` until it is told to go silent.
fn relay(port: u16) -> (u16, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let own = listener.local_addr().unwrap().port();
    let silent = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&silent);
    std::thread::spawn(move || {
        let (client, _) = listener.accept().unwrap();
        let server = TcpStream::connect(("127.0.0.1", port)).unwrap();
        for (mut from, mut to) in [
            (client.try_clone().unwrap(), server.try_clone().unwrap()),
            (server, client),
        ] {
            let silent = Arc::clone(&seen);
            std::thread::spawn(move || {
                let mut buf = [0; 4096];
                while let Ok(n @ 1..) = from.read(&mut buf) {
                    if !silent.load(Ordering::SeqCst) && to.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            });
        }
    });
    (own, silent)
}

#[test]
fn a_server_that_goes_silent_later_is_given_up() {
    let root = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", root.path());
    let Some((_sshd, mut profile)) = start_sshd(root.path()) else {
        return;
    };
    let (port, silent) = relay(profile.port);
    profile.port = port;
    test_support::set_timeout(Duration::from_secs(2));
    let session = RemoteSession::connect(&profile).unwrap();
    session.read_dir(Path::new("/")).unwrap();
    silent.store(true, Ordering::SeqCst);
    let started = Instant::now();
    assert!(session.read_dir(Path::new("/")).is_err());
    let gave_up = started.elapsed();
    drop(session);
    assert!(gave_up < Duration::from_secs(20), "{gave_up:?}");
    let closed = started.elapsed() - gave_up;
    assert!(closed < Duration::from_secs(3), "{closed:?}");
}

#[cfg(unix)]
#[test]
fn unsafe_names_from_a_server_are_not_listed() {
    let root = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", root.path());
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let served = root.path().join("served");
    std::fs::create_dir(&served).unwrap();
    for name in ["good.txt", "..\\up", "a\nDELE b", ".hidden"] {
        std::fs::write(served.join(name), "").unwrap();
    }
    let session = RemoteSession::connect(&profile).unwrap();
    let mut listed = session.read_dir(&served).unwrap();
    listed.sort_by(|a, b| a.0.cmp(&b.0));
    let paths: Vec<_> = listed.into_iter().map(|(path, _)| path).collect();
    assert_eq!(paths, [served.join(".hidden"), served.join("good.txt")]);
}
