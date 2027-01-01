#[path = "common/relay.rs"]
mod relay;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use oryn_core::batch::Progress;
use oryn_core::services::fs_transfer::OverwritePolicy;
use oryn_core::services::remote::ftp::test_support::{self, FtpServer};
use oryn_core::services::remote::mount;
use oryn_core::services::remote::ops;
use oryn_core::services::remote::profile::{Protocol, RemoteProfile};
use oryn_core::services::remote::session::{is_lost, Passphrases, RemoteSession};
use oryn_core::services::remote::transfer;
use oryn_core::services::remote::{ConnectError, LoginFailure};
use oryn_core::vfs::{VfsRouter, VirtualFileSystem};
use parking_lot::Mutex;
use suppaftp::rustls::crypto::aws_lc_rs::{self, kx_group};
use suppaftp::rustls::crypto::{CryptoProvider, SupportedKxGroup};
use suppaftp::rustls::pki_types::PrivateKeyDer;
use suppaftp::rustls::{NamedGroup, ServerConfig, ServerConnection};

fn fixture(served: &Path) {
    std::fs::create_dir_all(served.join("nested/deep")).unwrap();
    std::fs::write(served.join("hello.txt"), b"hello ftp").unwrap();
    std::fs::write(served.join("nested/deep/inside.txt"), b"deep bytes").unwrap();
}

fn connect_error(profile: &RemoteProfile) -> ConnectError {
    match RemoteSession::connect(profile) {
        Ok(_) => panic!("connected to {}:{}", profile.host, profile.port),
        Err(e) => e,
    }
}

fn why(error: &ConnectError) -> LoginFailure {
    match error {
        ConnectError::Login {
            why,
            takes_password: true,
            ..
        } => *why,
        other => panic!("{other:?}"),
    }
}

fn connect_err(profile: &RemoteProfile) -> String {
    connect_error(profile).to_string()
}

fn names(session: &RemoteSession, dir: &str) -> Vec<String> {
    ops::list_dir(session, dir)
        .unwrap()
        .items
        .into_iter()
        .map(|item| item.base)
        .collect()
}

fn browse_download_and_upload(server: &FtpServer, scratch: &Path) {
    fixture(&server.served);
    let session = RemoteSession::connect(&server.profile).unwrap();
    assert_eq!(names(&session, "/"), vec!["nested", "hello.txt"]);
    assert_eq!(names(&session, ""), vec!["nested", "hello.txt"]);
    let listing = ops::list_dir(&session, "/").unwrap();
    assert!(listing.items[0].is_dir);
    assert_eq!(listing.items[1].size, Some(9));
    assert!(!listing.items[1].mtime.is_empty());

    let local = scratch.join("down/hello.txt");
    assert_eq!(
        ops::download_file(&session, "/hello.txt", &local).unwrap(),
        9
    );
    assert_eq!(std::fs::read(&local).unwrap(), b"hello ftp");
    let nowhere = ops::download_file(&session, "/hello.txt", Path::new("/")).unwrap_err();
    assert!(
        format!("{nowhere}").contains("Invalid local destination"),
        "{nowhere}"
    );

    let up = scratch.join("up.bin");
    let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&up, &bytes).unwrap();
    assert_eq!(
        ops::upload_file(&session, &up, "/nested/up.bin").unwrap(),
        200_000
    );
    assert_eq!(
        std::fs::read(server.served.join("nested/up.bin")).unwrap(),
        bytes,
        "binary bytes arrive unchanged"
    );

    ops::mkdir(&session, "/made").unwrap();
    assert!(server.served.join("made").is_dir());
    assert!(session.stat(Path::new("/")).unwrap().is_dir);
    assert!(session.lstat(Path::new("/made")).unwrap().is_dir);
    let missing = session.stat(Path::new("/nope.txt")).unwrap_err();
    assert!(format!("{missing}").contains("/nope.txt"), "{missing}");
    assert_eq!(
        session.realpath(Path::new("/made")).unwrap(),
        PathBuf::from("/made")
    );
    assert!(session.readlink(Path::new("/made")).is_err());

    let taken = session
        .rename(Path::new("/nested/up.bin"), Path::new("/hello.txt"), false)
        .unwrap_err();
    assert!(format!("{taken}").contains("already exists"), "{taken}");
    session
        .rename(Path::new("/nested/up.bin"), Path::new("/moved.bin"), false)
        .unwrap();
    assert!(server.served.join("moved.bin").is_file());

    ops::delete_file(&session, "/moved.bin").unwrap();
    assert!(!server.served.join("moved.bin").exists());
    std::fs::write(server.served.join("made/a.txt"), b"a").unwrap();
    std::fs::create_dir_all(server.served.join("made/sub")).unwrap();
    ops::delete_dir_recursive(&session, "/made").unwrap();
    assert!(!server.served.join("made").exists());
    let gone = ops::download_file(&session, "/gone.txt", &scratch.join("gone.txt")).unwrap_err();
    assert!(format!("{gone:#}").contains("550"), "{gone:#}");
    assert!(!scratch.join("gone.txt").exists());
}

fn mounted_pane_copies_both_ways(server: &FtpServer, scratch: &Path) {
    let session = RemoteSession::connect(&server.profile).unwrap();
    let id = server.profile.id.clone();
    mount::mount(&id, &server.profile.name, Arc::new(Mutex::new(session)));
    let router = VfsRouter::new();
    let folder = mount::remote_path(&id, "/")
        .to_string_lossy()
        .trim_end_matches('/')
        .to_string();

    let listing = router.read_dir(&folder).unwrap();
    let listed: Vec<&str> = listing.iter().map(|i| i.base.as_str()).collect();
    assert_eq!(listed, vec!["nested", "hello.txt"]);

    let out = scratch.join("out");
    std::fs::create_dir_all(&out).unwrap();
    router
        .extract_to(&format!("{folder}/hello.txt"), &out.join("hello.txt"))
        .unwrap();
    assert_eq!(std::fs::read(out.join("hello.txt")).unwrap(), b"hello ftp");
    assert!(router
        .extract_to(&format!("{folder}/gone.txt"), &out.join("gone.txt"))
        .is_err());
    assert!(!out.join("gone.txt").exists());
    let copied = router
        .copy_dir_out(
            &format!("{folder}/nested"),
            &out.join("nested"),
            true,
            &|| false,
        )
        .unwrap();
    assert_eq!(copied, 1);
    assert_eq!(
        std::fs::read(out.join("nested/deep/inside.txt")).unwrap(),
        b"deep bytes"
    );

    let src = scratch.join("src");
    std::fs::create_dir_all(src.join("tree/inner")).unwrap();
    std::fs::write(src.join("hello.txt"), b"replaced").unwrap();
    std::fs::write(src.join("tree/inner/leaf.txt"), b"leaf").unwrap();
    let sources = vec![src.join("hello.txt"), src.join("tree")];
    let names: Vec<String> = vec!["hello.txt".into(), "tree".into()];
    assert_eq!(
        transfer::conflicts(&id, "/", &names).unwrap(),
        vec!["hello.txt".to_string()]
    );
    assert_eq!(transfer::clashes(&id, "/", &sources).unwrap().len(), 1);

    let sent = transfer::upload(
        &id,
        &sources,
        "/",
        OverwritePolicy::Overwrite,
        &[],
        &Progress::default(),
    );
    assert_eq!(sent.report.done, 2, "{:?}", sent.report.failed);
    assert_eq!(
        std::fs::read(server.served.join("hello.txt")).unwrap(),
        b"replaced"
    );
    assert_eq!(
        std::fs::read(server.served.join("tree/inner/leaf.txt")).unwrap(),
        b"leaf"
    );

    let both = transfer::upload(
        &id,
        &sources[..1],
        "/",
        OverwritePolicy::KeepBoth,
        &[],
        &Progress::default(),
    );
    assert_eq!(both.report.done, 1, "{:?}", both.report.failed);
    assert!(server.served.join("hello (2).txt").is_file());

    let skipped = transfer::upload(
        &id,
        &sources[..1],
        "/",
        OverwritePolicy::Skip,
        &[],
        &Progress::default(),
    );
    assert_eq!(skipped.report.skipped, 1);

    let leftovers: Vec<String> = std::fs::read_dir(&server.served)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("oryn-part"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    let failed = transfer::remove(&id, &["/tree".into(), "/hello (2).txt".into()]);
    assert!(failed.is_empty(), "{failed:?}");
    assert!(!server.served.join("tree").exists());
    assert!(!server.served.join("hello (2).txt").exists());
    mount::unmount(&id);
}

#[test]
fn plain_ftp_browses_downloads_and_uploads() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    browse_download_and_upload(&server, &root.path().join("scratch"));
    mounted_pane_copies_both_ways(&server, &root.path().join("pane"));
}

#[test]
fn a_wrong_password_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    let wrong = RemoteProfile {
        password: Some(test_support::wrong_password()),
        ..server.profile.clone()
    };
    let error = connect_error(&wrong);
    assert_eq!(why(&error), LoginFailure::PasswordRefused);
    let none = connect_error(&RemoteProfile {
        password: None,
        ..server.profile.clone()
    });
    assert_eq!(why(&none), LoginFailure::PasswordNeeded);
    let err = error.to_string();
    assert!(err.contains("FTP login failed"), "{err}");
    assert!(!err.contains(&test_support::wrong_password()), "{err}");
}

#[test]
fn ftps_refuses_an_untrusted_certificate() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), true);
    let error = connect_error(&server.profile);
    assert!(
        matches!(error, ConnectError::UntrustedServer(_)),
        "{error:?}"
    );
    let err = error.to_string();
    assert!(
        err.contains("Could not open a secure connection to 127.0.0.1"),
        "{err}"
    );
    assert!(err.contains("certificate"), "{err}");
    assert!(!err.contains(test_support::password()), "{err}");
}

#[test]
fn ftps_works_with_a_trusted_certificate() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), true);
    test_support::trust(server.cert.as_deref().unwrap());
    browse_download_and_upload(&server, &root.path().join("scratch"));
}

#[test]
fn ftps_to_a_server_without_tls_fails_plainly() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    let secure = RemoteProfile {
        protocol: Protocol::Ftps,
        ..server.profile.clone()
    };
    let error = connect_error(&secure);
    assert!(matches!(error, ConnectError::Other(_)), "{error:?}");
    let err = error.to_string();
    assert!(err.contains("may not offer FTPS"), "{err}");
}

#[test]
fn an_unreachable_ftp_server_reports_where() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let refused = RemoteProfile {
        protocol: Protocol::Ftp,
        host: "127.0.0.1".into(),
        port: closed,
        ..RemoteProfile::default()
    };
    assert!(connect_err(&refused).contains(&format!("Failed to connect to 127.0.0.1:{closed}")));
    let unknown = RemoteProfile {
        host: "no-such-host.invalid".into(),
        ..refused
    };
    assert!(connect_err(&unknown).contains("Failed to resolve address no-such-host.invalid"));
}

#[test]
fn a_line_break_never_reaches_a_command() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    fixture(&server.served);
    let session = RemoteSession::connect(&server.profile).unwrap();
    for text in [
        "/x\r\nDELE hello.txt",
        "/x\nDELE hello.txt",
        "/x\rDELE hello.txt",
    ] {
        let (bad, good) = (Path::new(text), Path::new("/nested"));
        assert!(session.read_dir(bad).is_err());
        assert!(session.stat(&bad.join("y")).is_err());
        assert!(session.open(bad).is_err());
        assert!(session.create(bad).is_err());
        assert!(session.mkdir(bad).is_err());
        assert!(session.unlink(bad).is_err());
        assert!(session.rmdir(bad).is_err());
        assert!(session.rename(bad, good, true).is_err());
        assert!(session.rename(good, bad, true).is_err());
        // Both would log in if the second line were cut off, and delete if it were sent.
        let line = text.trim_start_matches("/x");
        let (user, password) = (test_support::USER, test_support::password());
        for (username, password) in [
            (format!("{user}{line}"), password.to_string()),
            (user.to_string(), format!("{password}{line}")),
        ] {
            connect_err(&RemoteProfile {
                username,
                password: Some(password),
                ..server.profile.clone()
            });
            assert!(server.served.join("hello.txt").is_file());
        }
    }
    assert_eq!(names(&session, "/"), vec!["nested", "hello.txt"]);
}

#[cfg(unix)]
#[test]
fn a_name_that_is_left_out_is_told() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    let inner = server.served.join("top/inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("a\\b.txt"), "bytes").unwrap();
    std::fs::write(inner.join("good.txt"), "bytes").unwrap();
    let id = server.profile.id.clone();
    let session = RemoteSession::connect(&server.profile).unwrap();
    mount::mount(&id, "ftp", Arc::new(Mutex::new(session)));
    let from = mount::remote_path(&id, "/top");
    let out = root.path().join("out");
    let copied = VfsRouter::new().copy_dir_out(from.to_str().unwrap(), &out, false, &|| false);
    let error = copied.unwrap_err().to_string();
    assert!(error.contains("b.txt"), "{error}");
    assert!(out.join("inner/good.txt").is_file());
    let session = mount::session(&id).unwrap();
    let error = ops::delete_dir_recursive(&session.lock(), "/top").unwrap_err();
    mount::unmount(&id);
    assert!(format!("{error:#}").contains("b.txt"), "{error:#}");
    assert!(
        inner.join("good.txt").is_file(),
        "that folder is left whole"
    );
}

#[test]
fn a_name_whose_first_address_is_dead_still_connects() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    // On most systems this name is ::1 first, where the server does not listen.
    let named = RemoteProfile {
        host: "localhost".into(),
        ..server.profile.clone()
    };
    assert!(RemoteSession::connect(&named).is_ok());
}

/// Some servers repeat the command that they do not take, and some have a code of their own for a
/// login that they refuse.
#[test]
fn a_password_that_the_server_repeats_is_not_shown() {
    for code in [530, 430] {
        a_refusal_with(code);
    }
}

fn a_refusal_with(code: u16) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.write_all(b"220 ready\r\n").unwrap();
        for line in BufReader::new(socket.try_clone().unwrap()).lines() {
            let Ok(line) = line else { break };
            let reply = match line.starts_with("USER") {
                true => "331 password please\r\n".into(),
                false => format!("{code} {line} is wrong\r\n"),
            };
            socket.write_all(reply.as_bytes()).unwrap();
        }
    });
    let error = connect_error(&RemoteProfile {
        protocol: Protocol::Ftp,
        host: "127.0.0.1".into(),
        port,
        password: Some("hunter2".into()),
        ..RemoteProfile::default()
    });
    assert_eq!(why(&error), LoginFailure::PasswordRefused);
    assert!(!format!("{error} {error:?}").contains("hunter2"));
}

#[test]
fn no_login_follows_when_nobody_waits_any_more() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let told = stop.clone();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        // The connection waits for these words, so it is past the address.
        std::thread::sleep(std::time::Duration::from_millis(200));
        told.store(true, Ordering::Relaxed);
        socket.write_all(b"220 ready\r\n").unwrap();
        let mut heard = String::new();
        let _ = socket.read_to_string(&mut heard);
        heard
    });
    let profile = RemoteProfile {
        protocol: Protocol::Ftp,
        host: "127.0.0.1".into(),
        port,
        password: Some("hunter2".into()),
        ..RemoteProfile::default()
    };
    let none = Passphrases::new();
    let ended = RemoteSession::connect_as_usual(&profile, Path::new("/no"), &none, &stop);
    let error = ended.err().unwrap();
    assert!(error.to_string().contains("Nobody waits"), "{error}");
    let heard = server.join().unwrap();
    assert!(
        !heard.contains("PASS") && !heard.contains("USER"),
        "{heard}"
    );
}

fn list_err(session: &RemoteSession) -> String {
    match ops::list_dir(session, "/") {
        Ok(_) => panic!("the listing was accepted"),
        Err(e) => format!("{e:#}"),
    }
}

fn scripted_ftp(listing: &'static str) -> u16 {
    scripted_ftp_dripping(listing, std::time::Duration::ZERO)
}

fn scripted_ftp_dripping(payload: &'static str, gap: std::time::Duration) -> u16 {
    let control = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    scripted_ftp_on(control, payload, gap)
}

fn scripted_ftp_on(
    control: std::net::TcpListener,
    payload: &'static str,
    gap: std::time::Duration,
) -> u16 {
    use std::io::{BufRead, BufReader, Write};
    let own = control.local_addr().unwrap();
    std::thread::spawn(move || {
        let (socket, _) = control.accept().unwrap();
        let mut out = socket.try_clone().unwrap();
        let data = std::net::TcpListener::bind((own.ip(), 0)).unwrap();
        let data_port = data.local_addr().unwrap().port();
        out.write_all(b"220 ready\r\n").unwrap();
        for line in BufReader::new(socket).lines() {
            let Ok(line) = line else { break };
            let reply = match line.split(' ').next().unwrap() {
                "USER" => "331 password please\r\n".to_string(),
                "PASS" => "230 logged in\r\n".into(),
                "TYPE" => "200 ok\r\n".into(),
                "EPSV" => format!("229 Extended Passive Mode (|||{data_port}|)\r\n"),
                "PASV" => format!(
                    "227 Entering Passive Mode (127,0,0,1,{},{})\r\n",
                    data_port >> 8,
                    data_port & 255
                ),
                "LIST" | "RETR" => {
                    out.write_all(b"150 here it comes\r\n").unwrap();
                    let (mut sent, _) = data.accept().unwrap();
                    let whole = if gap.is_zero() { payload.len() } else { 1 };
                    let delivered = payload.as_bytes().chunks(whole).all(|part| {
                        std::thread::sleep(gap);
                        sent.write_all(part).is_ok()
                    });
                    drop(sent);
                    if delivered {
                        "226 done\r\n"
                    } else {
                        "426 broken off\r\n"
                    }
                    .into()
                }
                _ => "502 not here\r\n".into(),
            };
            if out.write_all(reply.as_bytes()).is_err() {
                break;
            }
        }
    });
    own.port()
}

fn scripted_profile(port: u16) -> RemoteProfile {
    RemoteProfile {
        protocol: Protocol::Ftp,
        host: "127.0.0.1".into(),
        port,
        username: "me".into(),
        password: Some(test_support::password().into()),
        ..RemoteProfile::default()
    }
}

#[test]
fn a_listing_in_an_unknown_format_is_an_error_not_an_empty_folder() {
    let session = RemoteSession::connect(&scripted_profile(scripted_ftp(
        "weird line one\r\nweird two\r\n",
    )))
    .unwrap();
    let err = list_err(&session);
    assert!(
        err.contains("could not read the server's listing of /"),
        "{err}"
    );
    assert!(err.contains("weird line one"), "{err}");
}

#[test]
fn a_line_that_cannot_be_read_is_told() {
    let root = tempfile::tempdir().unwrap();
    let port = scripted_ftp(
        "total 8\r\n\r\n \r\n\
         -rw-r--r--+ 1 me staff 5 2024-01-02 10:30 good.txt\r\n\
         -rw-r--r-- 1 me Domain Users 5 Jan  1 10:00 lost.txt\r\n",
    );
    let session = RemoteSession::connect(&scripted_profile(port)).unwrap();
    let listing = ops::list_dir(&session, "/top").unwrap();
    assert_eq!(listing.items.len(), 1);
    assert_eq!(
        listing.left_out,
        ["-rw-r--r-- 1 me Domain Users 5 Jan  1 10:00 lost.txt"]
    );
    mount::mount("odd-lines", "ftp", Arc::new(Mutex::new(session)));
    let from = mount::remote_path("odd-lines", "/top");
    let out = root.path().join("out");
    let copied = VfsRouter::new().copy_dir_out(from.to_str().unwrap(), &out, false, &|| false);
    mount::unmount("odd-lines");
    let error = copied.unwrap_err().to_string();
    assert!(error.contains("lost.txt"), "{error}");
    assert!(out.join("good.txt").is_file());
}

#[test]
fn deleting_folders_without_end_stops_with_an_error() {
    let port = scripted_ftp("drwxr-xr-x 2 me staff 5 Nov 22 2025 d\r\n");
    let session = RemoteSession::connect(&scripted_profile(port)).unwrap();
    let error = ops::delete_dir_recursive(&session, "/top").unwrap_err();
    let error = format!("{error:#}");
    assert!(
        error.ends_with("/d: folders are nested too deep"),
        "{error}"
    );
    assert_eq!(error.matches("/d").count(), 65, "{error}");
}

#[test]
fn an_empty_listing_with_only_a_total_line_is_an_empty_folder() {
    let session = RemoteSession::connect(&scripted_profile(scripted_ftp("total 0\r\n"))).unwrap();
    assert!(ops::list_dir(&session, "/").unwrap().items.is_empty());
}

#[test]
fn a_server_that_never_answers_times_out() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let held = std::thread::spawn(move || silent.accept().map(|(socket, _)| socket));
    test_support::set_timeout(std::time::Duration::from_millis(300));
    let started = std::time::Instant::now();
    let err = connect_err(&scripted_profile(port));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(err.contains("did not answer as an FTP server"), "{err}");
    drop(held.join());
}

#[test]
fn an_oversized_listing_is_refused_and_the_session_keeps_working() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    fixture(&server.served);
    let session = RemoteSession::connect(&server.profile).unwrap();
    test_support::set_list_limits(1, 1 << 20);
    let lines = list_err(&session);
    assert!(lines.contains("has over 1 lines"), "{lines}");
    test_support::set_list_limits(100, 16);
    let bytes = list_err(&session);
    assert!(bytes.contains("stopped reading"), "{bytes}");
    test_support::set_list_limits(100, 1 << 20);
    assert_eq!(names(&session, "/"), vec!["nested", "hello.txt"]);
}

#[test]
fn a_download_the_server_breaks_keeps_the_old_local_file() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start_cutting_downloads(root.path(), 4);
    fixture(&server.served);
    let session = RemoteSession::connect(&server.profile).unwrap();
    let tool = root.path().join("tool");
    std::fs::create_dir_all(&tool).unwrap();
    std::fs::write(tool.join("hello.txt"), b"old copy").unwrap();
    let broken = ops::download_file(&session, "/hello.txt", &tool.join("hello.txt")).unwrap_err();
    assert!(format!("{broken:#}").contains("Failed to download /hello.txt"));
    assert_eq!(std::fs::read(tool.join("hello.txt")).unwrap(), b"old copy");
    assert_eq!(
        std::fs::read_dir(&tool).unwrap().count(),
        1,
        "a broken download leaves no partial file"
    );

    let id = format!("{}-cut", server.profile.id);
    mount::mount(&id, "cut", Arc::new(Mutex::new(session)));
    let router = VfsRouter::new();
    let folder = mount::remote_path(&id, "/").to_string_lossy().into_owned();
    let out = root.path().join("out");
    std::fs::create_dir_all(out.join("nested/deep")).unwrap();
    std::fs::write(out.join("hello.txt"), b"old copy").unwrap();
    std::fs::write(out.join("nested/deep/inside.txt"), b"old inside").unwrap();

    assert!(router
        .extract_to(&format!("{folder}hello.txt"), &out.join("hello.txt"))
        .is_err());
    assert_eq!(std::fs::read(out.join("hello.txt")).unwrap(), b"old copy");
    assert!(router
        .copy_dir_out(
            &format!("{folder}nested"),
            &out.join("nested"),
            true,
            &|| false
        )
        .is_err());
    assert_eq!(
        std::fs::read(out.join("nested/deep/inside.txt")).unwrap(),
        b"old inside"
    );
    mount::unmount(&id);
}

#[cfg(unix)]
#[test]
fn links_on_an_ftp_server_open_copy_and_delete_as_links() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    let served = &server.served;
    std::fs::create_dir_all(served.join("public_html")).unwrap();
    std::fs::write(served.join("public_html/index.html"), b"<p>hi</p>").unwrap();
    std::fs::write(served.join("notes.txt"), b"notes").unwrap();
    symlink("public_html", served.join("www")).unwrap();
    symlink("notes.txt", served.join("note-link")).unwrap();
    std::fs::create_dir_all(served.join("box")).unwrap();
    symlink("../public_html", served.join("box/inside")).unwrap();

    let session = RemoteSession::connect(&server.profile).unwrap();
    let www = session.lstat(Path::new("/www")).unwrap();
    assert!(www.link && !www.is_dir);
    assert!(session.stat(Path::new("/www")).unwrap().is_dir);
    assert!(!session.stat(Path::new("/note-link")).unwrap().is_dir);

    let id = format!("{}-links", server.profile.id);
    mount::mount(&id, "links", Arc::new(Mutex::new(session)));
    let router = VfsRouter::new();
    let folder = mount::remote_path(&id, "/").to_string_lossy().into_owned();
    let listing = router.read_dir(&folder).unwrap();
    let www_item = listing.iter().find(|i| i.base == "www").unwrap();
    assert!(www_item.is_dir, "a link to a folder opens as a folder");
    let inside = router.read_dir(&format!("{folder}www")).unwrap();
    assert_eq!(inside[0].base, "index.html");

    let out = root.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let copied = router
        .copy_dir_out(&format!("{folder}www"), &out.join("www"), true, &|| false)
        .unwrap();
    assert_eq!(copied, 1);
    assert_eq!(
        std::fs::read(out.join("www/index.html")).unwrap(),
        b"<p>hi</p>"
    );

    let failed = transfer::remove(&id, &["/www".into(), "/box".into()]);
    assert!(failed.is_empty(), "{failed:?}");
    assert!(std::fs::symlink_metadata(served.join("www")).is_err());
    assert!(!served.join("box").exists());
    assert_eq!(
        std::fs::read(served.join("public_html/index.html")).unwrap(),
        b"<p>hi</p>",
        "removing a link never touches its target"
    );
    mount::unmount(&id);
}

#[cfg(unix)]
#[test]
fn a_backslash_in_an_uploaded_name_keeps_the_file_in_its_folder() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    std::fs::create_dir_all(server.served.join("uploads")).unwrap();
    let local = root.path().join("..\\victim.txt");
    std::fs::write(&local, b"mine").unwrap();
    let session = RemoteSession::connect(&server.profile).unwrap();
    ops::upload_file(&session, &local, "/uploads/..\\victim.txt").unwrap();
    assert_eq!(
        std::fs::read(server.served.join("uploads/..\\victim.txt")).unwrap(),
        b"mine"
    );
    assert!(!server.served.join("victim.txt").exists());
}

#[test]
fn a_server_that_trickles_bytes_is_stopped() {
    let slow = "-rw-r--r-- 1 owner group 12 Nov 22 2025 hello.txt\r\n";
    let gap = std::time::Duration::from_millis(40);
    test_support::set_timeout(std::time::Duration::from_millis(300));
    let session =
        RemoteSession::connect(&scripted_profile(scripted_ftp_dripping(slow, gap))).unwrap();
    let started = std::time::Instant::now();
    let err = list_err(&session);
    assert!(err.contains("stopped the transfer"), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(2));

    let root = tempfile::tempdir().unwrap();
    let session =
        RemoteSession::connect(&scripted_profile(scripted_ftp_dripping(slow, gap))).unwrap();
    let local = root.path().join("hello.txt");
    std::fs::write(&local, b"old copy").unwrap();
    let err = format!(
        "{:#}",
        ops::download_file(&session, "/hello.txt", &local).unwrap_err()
    );
    assert!(err.contains("stopped the transfer"), "{err}");
    assert_eq!(std::fs::read(&local).unwrap(), b"old copy");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn a_transfer_dropped_early_leaves_the_session_working() {
    use std::io::{Read, Write};
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    fixture(&server.served);
    std::fs::write(server.served.join("big.bin"), vec![7u8; 8 << 20]).unwrap();
    let session = RemoteSession::connect(&server.profile).unwrap();

    let mut download = session.open(Path::new("/big.bin")).unwrap();
    let mut head = [0u8; 16];
    download.read_exact(&mut head).unwrap();
    drop(download);
    assert_eq!(names(&session, "/nested"), vec!["deep"]);

    let mut upload = session.create(Path::new("/half.bin")).unwrap();
    upload.write_all(b"half").unwrap();
    drop(upload);
    assert_eq!(names(&session, "/nested"), vec!["deep"]);
    assert_eq!(session.stat(Path::new("/hello.txt")).unwrap().size, Some(9));
}

#[cfg(unix)]
#[test]
fn probing_a_link_keeps_the_working_folder() {
    let root = tempfile::tempdir().unwrap();
    let server = test_support::start(root.path(), false);
    fixture(&server.served);
    std::os::unix::fs::symlink("nested/deep", server.served.join("deep-link")).unwrap();
    std::os::unix::fs::symlink("hello.txt", server.served.join("file-link")).unwrap();
    let session = RemoteSession::connect(&server.profile).unwrap();
    assert!(session.stat(Path::new("/deep-link")).unwrap().is_dir);
    assert_eq!(names(&session, "nested"), vec!["deep"]);
    assert!(!session.stat(Path::new("/file-link")).unwrap().is_dir);
    assert_eq!(names(&session, "nested"), vec!["deep"]);
}

#[test]
fn a_late_ftp_answer_is_never_taken_for_the_next_one() {
    let root = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.path(), root.path().join("link")).unwrap();
    std::fs::write(root.path().join("kept"), "kept").unwrap();
    std::fs::write(root.path().join("other"), "other").unwrap();
    let server = test_support::start(root.path(), false);
    test_support::set_timeout(std::time::Duration::from_millis(500));
    let late = |call: &dyn Fn(&RemoteSession) -> bool| {
        let relay = relay::Relay::to(server.profile.port);
        let mut profile = server.profile.clone();
        profile.port = relay.port;
        let session = RemoteSession::connect(&profile).unwrap();
        assert!(relay.answer_late(|| call(&session)), "it has to fail");
        let next = session.mkdir(Path::new("/new")).unwrap_err();
        assert!(is_lost(&next), "{next:#}");
        let next = next.to_string();
        assert!(next.contains("closed the connection"), "{next}");
        assert!(!root.path().join("new").exists());
    };
    late(&|session| session.unlink(Path::new("/missing")).is_err());
    late(&|session| session.stat(Path::new("/link")).is_err());
    late(&|session| {
        let (from, to) = (Path::new("/other"), Path::new("/kept"));
        session.rename(from, to, false).is_err()
    });
    assert_eq!(std::fs::read(root.path().join("kept")).unwrap(), b"kept");
}

#[test]
fn a_connection_that_is_gone_is_known_from_a_folder_that_is_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_support::start(dir.path(), false);
    let session = RemoteSession::connect(&server.profile).unwrap();
    assert_eq!(session.start_folder().unwrap(), PathBuf::from("/"));
    let gone = session.stat(Path::new("/gone.txt")).unwrap_err();
    assert!(!is_lost(&gone), "{gone:#}");
    let refused = ops::download_file(&session, "/gone.txt", &dir.path().join("x")).unwrap_err();
    assert!(!is_lost(&refused), "{refused:#}");
    drop(server);
    let lost = session.read_dir(Path::new("/")).unwrap_err();
    assert!(is_lost(&lost), "{lost:#}");
}

#[test]
fn a_folder_is_listed_over_ipv6() {
    let Ok(control) = std::net::TcpListener::bind("[::1]:0") else {
        return eprintln!("skipped: this machine has no IPv6");
    };
    let listing = "-rw-r--r-- 1 me me 5 Jan 01 12:00 six.txt\r\n";
    let port = scripted_ftp_on(control, listing, std::time::Duration::ZERO);
    let session = RemoteSession::connect(&RemoteProfile {
        host: "::1".into(),
        ..scripted_profile(port)
    })
    .unwrap();
    assert_eq!(names(&session, "/"), vec!["six.txt"]);
}

fn key_exchange_with(groups: Vec<&'static dyn SupportedKxGroup>, as_usual: bool) -> NamedGroup {
    let made = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    test_support::trust(made.cert.der());
    let key = PrivateKeyDer::try_from(made.signing_key.serialize_der()).unwrap();
    let provider = CryptoProvider {
        kx_groups: groups,
        ..aws_lc_rs::default_provider()
    };
    let config = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key)
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let profile = RemoteProfile {
        protocol: Protocol::Ftps,
        ..scripted_profile(listener.local_addr().unwrap().port())
    };
    let server = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        client.write_all(b"220 ready\r\n").unwrap();
        let mut asked = [0; 10];
        client.read_exact(&mut asked).unwrap();
        assert_eq!(&asked, b"AUTH TLS\r\n");
        client.write_all(b"234 go on\r\n").unwrap();
        let mut tls = ServerConnection::new(Arc::new(config)).unwrap();
        while tls.is_handshaking() {
            tls.complete_io(&mut client).unwrap();
        }
        tls.negotiated_key_exchange_group().unwrap().name()
    });
    let (ssh, none) = (Path::new("/no"), Passphrases::new());
    let session = match as_usual {
        true => RemoteSession::connect_as_usual(&profile, ssh, &none, &AtomicBool::new(false)),
        false => RemoteSession::connect(&profile),
    };
    assert!(session.is_err());
    server.join().unwrap()
}

#[test]
fn ftps_takes_the_hybrid_key_exchange_where_the_server_has_it() {
    let (hybrid, older) = (kx_group::X25519MLKEM768, kx_group::X25519);
    for as_usual in [false, true] {
        let both = key_exchange_with(vec![older, hybrid], as_usual);
        assert_eq!(both, NamedGroup::X25519MLKEM768);
        let old = key_exchange_with(vec![older], as_usual);
        assert_eq!(old, NamedGroup::X25519);
    }
}
