mod common;
#[path = "common/relay.rs"]
mod relay;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use oryn_core::services::remote::ftp::test_support;
use oryn_core::services::remote::profile::{AuthMethod, RemoteProfile};
use oryn_core::services::remote::session::{is_lost, Passphrases, RemoteSession};
#[cfg(unix)]
use oryn_core::services::remote::{mount, transfer};
use oryn_core::services::remote::{ConnectError, LoginFailure};
#[cfg(unix)]
use oryn_core::vfs::VfsRouter;

use common::{fingerprint, keygen, serve, serve_with, start_sshd};
use relay::Relay;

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
    let missing = session.read_dir(&root.path().join("missing"));
    assert!(!is_lost(&missing.unwrap_err()));
    silent.store(true, Ordering::SeqCst);
    let started = Instant::now();
    for _ in ["it is late", "it is closed"] {
        assert!(is_lost(&session.read_dir(Path::new("/")).unwrap_err()));
    }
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

fn why(error: &ConnectError) -> (LoginFailure, bool) {
    match error {
        ConnectError::Login {
            why,
            takes_password,
            ..
        } => (*why, *takes_password),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_key_that_does_not_work_says_why() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let failure = |key: &Path, passphrase: Option<&str>| {
        let error = connect(
            &RemoteProfile {
                key_path: Some(key.to_string_lossy().into_owned()),
                passphrase: passphrase.map(str::to_string),
                ..profile.clone()
            },
            root.path(),
        )
        .err()?;
        assert!(!format!("{error} {error:?}").contains("sesame"));
        Some(why(&error).0)
    };
    let stranger = keygen(root.path(), "stranger", "ed25519");
    assert_eq!(failure(&stranger, None), Some(LoginFailure::NothingLeft));
    let missing = root.path().join("missing");
    assert_eq!(failure(&missing, None), Some(LoginFailure::KeyUnreadable));
    for no_key in [&b"no key"[..], &[0xff, 0xfe]] {
        std::fs::write(&missing, no_key).unwrap();
        assert_eq!(failure(&missing, None), Some(LoginFailure::KeyUnreadable));
    }

    for (name, kind, format) in [
        ("locked", "ed25519", "RFC4716"),
        ("locked-pem", "rsa", "PEM"),
        ("locked-pkcs8", "rsa", "PKCS8"),
    ] {
        let locked = keygen(root.path(), name, kind);
        let done = std::process::Command::new("ssh-keygen")
            .args([
                "-q",
                "-p",
                "-m",
                format,
                "-P",
                "",
                "-N",
                "open sesame",
                "-f",
            ])
            .arg(&locked)
            .output()
            .unwrap();
        assert!(done.status.success());
        let public = std::fs::read_to_string(locked.with_extension("pub")).unwrap();
        std::fs::write(root.path().join("user.pub"), public).unwrap();
        let needed = failure(&locked, None);
        assert_eq!(needed, Some(LoginFailure::PassphraseNeeded), "{name}");
        assert_eq!(failure(&locked, Some("")), needed, "{name}");
        let wrong = failure(&locked, Some("sesame"));
        assert_eq!(wrong, Some(LoginFailure::PassphraseWrong), "{name}");
        assert_eq!(failure(&locked, Some("open sesame")), None, "{name}");
    }
}

#[test]
fn a_password_is_asked_for_only_where_one_is_taken() {
    let root = tempfile::tempdir().unwrap();
    let Some((sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let failure = |password: Option<&str>| {
        // Nobody on this machine, so that no real account sees a wrong password.
        let error = connect(
            &RemoteProfile {
                username: "oryn-test-nobody".into(),
                auth_type: AuthMethod::Password,
                password: password.map(str::to_string),
                ..profile.clone()
            },
            root.path(),
        )
        .err()
        .unwrap();
        assert!(!format!("{error} {error:?}").contains("hunter2"));
        why(&error)
    };
    assert_eq!(failure(None), (LoginFailure::NothingLeft, false));
    assert_eq!(failure(Some("hunter2")), (LoginFailure::NothingLeft, false));
    drop(sshd);
    let host = root.path().join("host");
    // It offers to ask, but without PAM it has no question.
    let config = "ChallengeResponseAuthentication yes";
    let Some(sshd) = serve_with(root.path(), profile.port, &[&host], config) else {
        return;
    };
    assert_eq!(failure(None), (LoginFailure::PasswordNeeded, true));
    assert_eq!(failure(Some("hunter2")), (LoginFailure::NothingLeft, true));
    drop(sshd);
    let config = "PasswordAuthentication yes";
    let Some(_sshd) = serve_with(root.path(), profile.port, &[&host], config) else {
        return;
    };
    assert_eq!(failure(None), (LoginFailure::PasswordNeeded, true));
    assert_eq!(failure(Some("")), (LoginFailure::PasswordNeeded, true));
    let refused = failure(Some("hunter2"));
    assert_eq!(refused, (LoginFailure::PasswordRefused, true));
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

    let own = public(&root.path().join("host"));
    std::fs::write(&file, format!("# my servers\n@revoked {name} {own}\n")).unwrap();
    match connect(&willing, root.path()).err().unwrap() {
        ConnectError::RevokedKey { key, known } => {
            assert_eq!(known, (file.clone(), 2));
            assert_eq!(Some(key.fingerprint), profile.expected_fingerprint);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_session_starts_in_the_folder_of_the_user() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let session = connect(&profile, root.path()).unwrap();
    let start = session.start_folder().unwrap();
    assert!(start.is_absolute(), "{start:?}");
    session.read_dir(&start).unwrap();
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

#[test]
fn a_late_answer_is_never_taken_for_the_next_one() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    let served = root.path().join("served");
    for name in ["a", "b"] {
        std::fs::create_dir_all(served.join(name)).unwrap();
        std::fs::write(served.join(name).join(name), name).unwrap();
        std::fs::write(served.join(format!("{name}.txt")), name).unwrap();
    }
    test_support::set_timeout(Duration::from_millis(500));
    let late = |call: &dyn Fn(&RemoteSession, &str) -> anyhow::Result<String>| {
        let relay = Relay::to(profile.port);
        let profile = RemoteProfile {
            port: relay.port,
            ..profile.clone()
        };
        let session = connect(&profile, root.path()).unwrap();
        let error = relay.answer_late(|| call(&session, "a")).unwrap_err();
        assert!(!error.to_string().contains("closed the connection"));
        for _ in 0..2 {
            let started = Instant::now();
            let next = call(&session, "b").unwrap_err().to_string();
            assert!(next.contains("closed the connection"), "{next}");
            assert!(started.elapsed() < Duration::from_millis(400));
        }
    };
    let read = |session: &RemoteSession, name: &str| {
        let mut text = String::new();
        let mut file = session.open(&served.join(format!("{name}.txt")))?;
        file.read_to_string(&mut text)?;
        Ok(text)
    };
    late(&read);
    late(&|session, name| {
        let entries = session.read_dir(&served.join(name))?;
        Ok(format!("{entries:?}"))
    });
    late(&|session, name| {
        session.unlink(&served.join(format!("{name}.txt")))?;
        Ok(String::new())
    });
    assert!(served.join("b.txt").exists());
}

#[test]
fn a_transfer_whose_answer_is_late_fails_and_so_does_all_after_it() {
    let root = tempfile::tempdir().unwrap();
    let Some((_sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    test_support::set_timeout(Duration::from_millis(500));
    for finish in [false, true] {
        let relay = Relay::to(profile.port);
        let profile = RemoteProfile {
            port: relay.port,
            ..profile.clone()
        };
        let session = connect(&profile, root.path()).unwrap();
        let mut file = session.create(&root.path().join("sent")).unwrap();
        file.write_all(b"first").unwrap();
        relay.answer_late(|| match finish {
            true => assert!(file.finish().is_err()),
            false => drop(file),
        });
        let next = session.stat(root.path()).unwrap_err().to_string();
        assert!(next.contains("closed the connection"), "{next}");
    }
}

const HYBRID: &str = "mlkem768x25519-sha256";

fn offered_key_exchanges(as_usual: bool) -> Vec<String> {
    let root = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let profile = RemoteProfile {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        ..RemoteProfile::default()
    };
    let server = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        client.write_all(b"SSH-2.0-test\r\n").unwrap();
        let mut byte = [0];
        while byte != *b"\n" {
            client.read_exact(&mut byte).unwrap();
        }
        let mut head = [0; 26];
        client.read_exact(&mut head).unwrap();
        assert_eq!(head[5], 20, "the first message lists the algorithms");
        let length = u32::from_be_bytes(head[22..].try_into().unwrap());
        let mut names = vec![0; length as usize];
        client.read_exact(&mut names).unwrap();
        String::from_utf8(names).unwrap()
    });
    let (ssh, stop) = (root.path().join("ssh"), AtomicBool::new(false));
    let session = match as_usual {
        true => RemoteSession::connect_as_usual(&profile, &ssh, &Passphrases::new(), &stop),
        false => connect(&profile, root.path()),
    };
    assert!(session.is_err());
    let names = server.join().unwrap();
    names.split(',').map(str::to_string).collect()
}

#[test]
fn the_hybrid_key_exchange_is_asked_for_first() {
    for as_usual in [false, true] {
        let offered = offered_key_exchanges(as_usual);
        assert_eq!(offered[0], HYBRID);
        for older in ["curve25519-sha256", "diffie-hellman-group14-sha256"] {
            assert!(offered.iter().any(|name| name == older), "{offered:?}");
        }
    }
}

#[test]
fn servers_with_and_without_the_hybrid_key_exchange_are_reached() {
    let root = tempfile::tempdir().unwrap();
    let Some((sshd, profile)) = start_sshd(root.path()) else {
        return;
    };
    drop(sshd);
    let known = std::process::Command::new("ssh")
        .args(["-Q", "kex"])
        .output()
        .unwrap();
    let known = String::from_utf8(known.stdout).unwrap();
    for name in [
        HYBRID,
        "curve25519-sha256",
        "ecdh-sha2-nistp256",
        "diffie-hellman-group14-sha256",
    ] {
        if !known.lines().any(|line| line == name) {
            eprintln!("skipped: the server on this machine has no {name}");
            continue;
        }
        let only = format!("KexAlgorithms {name}");
        let host = root.path().join("host");
        let Some(_sshd) = serve_with(root.path(), profile.port, &[&host], &only) else {
            return;
        };
        let session = connect(&profile, root.path()).unwrap();
        assert!(session.read_dir(root.path()).is_ok(), "{name}");
    }
}
