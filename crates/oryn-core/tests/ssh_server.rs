mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use oryn_core::services::remote::ftp::test_support;
use oryn_core::services::remote::profile::{AuthMethod, RemoteProfile};
use oryn_core::services::remote::session::RemoteSession;
use oryn_core::services::remote::ConnectError;
#[cfg(unix)]
use oryn_core::services::remote::{mount, transfer};
#[cfg(unix)]
use oryn_core::vfs::VfsRouter;

use common::{fingerprint, keygen, serve, start_sshd};

/// With a known_hosts of its own in `dir`, never that of the user.
fn connect(profile: &RemoteProfile, dir: &Path) -> Result<RemoteSession, ConnectError> {
    RemoteSession::connect_with_known_hosts(profile, &dir.join("ssh").join("known_hosts"))
}

#[test]
fn a_known_hosts_that_cannot_be_read_is_told_first() {
    let root = tempfile::tempdir().unwrap();
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let profile = RemoteProfile {
        host: "127.0.0.1".into(),
        port: silent.local_addr().unwrap().port(),
        ..RemoteProfile::default()
    };
    std::fs::create_dir_all(root.path().join("ssh").join("known_hosts")).unwrap();
    let error = connect(&profile, root.path()).err().unwrap().to_string();
    assert!(error.contains("known_hosts"), "{error}");
    silent.set_nonblocking(true).unwrap();
    assert!(silent.accept().is_err(), "the server was not called");
}

#[test]
fn a_silent_server_is_given_up() {
    let root = tempfile::tempdir().unwrap();
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let profile = RemoteProfile {
        host: "127.0.0.1".into(),
        port: silent.local_addr().unwrap().port(),
        ..RemoteProfile::default()
    };
    test_support::set_timeout(Duration::from_millis(200));
    let started = Instant::now();
    let error = connect(&profile, root.path()).err().unwrap();
    assert!(matches!(error, ConnectError::Other(_)), "{error:?}");
    assert!(error.to_string().contains("SSH handshake failed"));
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
    let Some((_sshd, mut profile)) = start_sshd(root.path()) else {
        return;
    };
    let (port, silent) = relay(profile.port);
    profile.port = port;
    test_support::set_timeout(Duration::from_secs(2));
    let session = connect(&profile, root.path()).unwrap();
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
fn odd_names_are_listed_copied_aloud_and_deleted() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let served = root.path().join("served");
    std::fs::create_dir_all(served.join("inner")).unwrap();
    let names = [".hidden", "a\nb", "a\\b.txt", "good.txt", "inner"];
    for name in &names[..4] {
        std::fs::write(served.join(name), "bytes").unwrap();
        std::fs::write(served.join("inner").join(name), "bytes").unwrap();
    }
    let session = connect(&profile, root.path()).unwrap();
    let mut listing = session.list(&served).unwrap();
    listing.entries.sort_by(|a, b| a.0.cmp(&b.0));
    let paths: Vec<_> = listing.entries.into_iter().map(|(path, _)| path).collect();
    assert_eq!(paths, names.map(|name| served.join(name)));
    assert!(listing.left_out.is_empty());

    let id = "odd-names";
    let served_text = served.to_str().unwrap();
    mount::mount(id, "odd", Arc::new(parking_lot::Mutex::new(session)));
    let from = mount::remote_path(id, served_text);
    let out = root.path().join("out");
    let copied = VfsRouter::new().copy_dir_out(from.to_str().unwrap(), &out, false, &|| false);
    let error = copied.unwrap_err().to_string();
    assert!(error.contains("a\\b.txt"), "{error}");
    assert!(out.join("good.txt").is_file());

    let failed = transfer::remove(id, &[served_text.into()]);
    mount::unmount(id);
    assert!(failed.is_empty(), "{failed:?}");
    assert!(!served.exists());
}

#[test]
fn a_listing_without_end_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let served = root.path().join("served");
    std::fs::create_dir(&served).unwrap();
    for n in 0..8 {
        std::fs::write(served.join(n.to_string()), "").unwrap();
    }
    let session = connect(&profile, root.path()).unwrap();
    test_support::set_list_limits(5, 1 << 20);
    let error = session.read_dir(&served).unwrap_err().to_string();
    assert!(error.contains("over 5 lines"), "{error}");
    test_support::set_list_limits(20, 1 << 20);
    assert_eq!(session.read_dir(&served).unwrap().len(), 8);
}

#[test]
fn a_refused_login_is_told_apart() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let stranger = keygen(root.path(), "stranger", "ed25519");
    let with_key = |key: &Path| RemoteProfile {
        key_path: Some(key.to_string_lossy().into_owned()),
        ..profile.clone()
    };
    let with_password = |password: Option<&str>| RemoteProfile {
        auth_type: AuthMethod::Password,
        password: password.map(str::to_string),
        ..profile.clone()
    };
    for wrong in [
        with_key(&stranger),
        with_key(&root.path().join("missing")),
        with_password(Some("hunter2")),
        with_password(None),
    ] {
        let error = connect(&wrong, root.path()).err().unwrap();
        assert!(matches!(error, ConnectError::Login(_)), "{error:?}");
        assert!(!format!("{error} {error:?}").contains("hunter2"));
    }
}

#[test]
fn only_the_key_that_was_shown_is_accepted() {
    let root = tempfile::tempdir().unwrap();
    let Some((sshd, accepted)) = start_sshd(root.path()) else {
        return;
    };
    let file = root.path().join("ssh").join("known_hosts");
    let new = RemoteProfile {
        accept_unknown_host: Some(true),
        expected_fingerprint: None,
        ..accepted.clone()
    };
    let shown = match connect(&new, root.path()).err().unwrap() {
        ConnectError::UnknownHost(key) => key.fingerprint,
        other => panic!("{other:?}"),
    };
    assert_eq!(Some(&shown), accepted.expected_fingerprint.as_ref());
    assert!(!file.exists(), "nothing is saved before a yes");

    drop(sshd);
    let swapped = keygen(root.path(), "swapped", "ed25519");
    let Some(sshd) = serve(root.path(), accepted.port, &[&swapped]) else {
        return;
    };
    match connect(&accepted, root.path()).err().unwrap() {
        ConnectError::ChangedKey { key, known: None } => {
            assert_eq!(key.fingerprint, fingerprint(&swapped));
        }
        other => panic!("{other:?}"),
    }
    assert!(!file.exists());

    drop(sshd);
    let host = root.path().join("host");
    let Some(_sshd) = serve(root.path(), accepted.port, &[&host]) else {
        return;
    };
    connect(&accepted, root.path()).unwrap();
    connect(&new, root.path()).expect("the server is known now");
    let outdated = RemoteProfile {
        expected_fingerprint: Some(fingerprint(&swapped)),
        ..accepted
    };
    connect(&outdated, root.path()).expect("known_hosts counts more");
}

fn public(key: &Path) -> String {
    let text = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let mut words = text.split_whitespace();
    format!("{} {}", words.next().unwrap(), words.next().unwrap())
}

#[test]
fn a_known_key_of_another_kind_is_asked_for() {
    let root = tempfile::tempdir().unwrap();
    let Some((sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    drop(sshd);
    let host = root.path().join("host");
    let folder = root.path().join("ssh");
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("known_hosts");
    let unpinned = RemoteProfile {
        expected_fingerprint: None,
        ..profile.clone()
    };
    for kind in ["ecdsa", "rsa"] {
        let known = keygen(root.path(), kind, kind);
        let Some(_sshd) = serve(root.path(), profile.port, &[&host, &known]) else {
            return;
        };
        let name = format!("[127.0.0.1]:{}", profile.port);
        std::fs::write(&file, format!("{name} {}\n", public(&known))).unwrap();
        let hashed = std::process::Command::new("ssh-keygen")
            .args(["-q", "-H", "-f"])
            .arg(&file)
            .output()
            .unwrap();
        assert!(hashed.status.success());
        let line = std::fs::read_to_string(&file).unwrap();
        assert!(line.starts_with("|1|"), "{line}");
        let text = format!("# my servers\n{line}# the end");
        std::fs::write(&file, &text).unwrap();
        connect(&unpinned, root.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[test]
fn a_changed_key_is_never_accepted() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let old = keygen(root.path(), "old", "ed25519");
    let folder = root.path().join("ssh");
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("known_hosts");
    let name = format!("[127.0.0.1]:{}", profile.port);
    let text = format!("# my servers\n{name} {}\n", public(&old));
    std::fs::write(&file, &text).unwrap();
    let willing = RemoteProfile {
        accept_unknown_host: Some(true),
        ..profile.clone()
    };
    match connect(&willing, root.path()).err().unwrap() {
        ConnectError::ChangedKey { key, known } => {
            assert_eq!(known, Some((file.clone(), 2)));
            assert_eq!(key.host, name);
            assert_eq!(key.kind, "ssh-ed25519");
            assert_eq!(Some(key.fingerprint), profile.expected_fingerprint);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn two_ports_of_a_host_have_keys_of_their_own() {
    let root = tempfile::tempdir().unwrap();
    let (one, two) = (root.path().join("one"), root.path().join("two"));
    std::fs::create_dir(&one).unwrap();
    std::fs::create_dir(&two).unwrap();
    let Some((_first, first)) = start_sshd(&one) else {
        return;
    };
    let Some((_second, second)) = start_sshd(&two) else {
        return;
    };
    let file = root.path().join("ssh").join("known_hosts");
    for profile in [&first, &second, &first, &second] {
        connect(profile, root.path()).unwrap();
    }
    let line = |profile: &RemoteProfile, dir: &Path| {
        format!(
            "[127.0.0.1]:{} {}\n",
            profile.port,
            public(&dir.join("host"))
        )
    };
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        line(&first, &one) + &line(&second, &two)
    );
}
