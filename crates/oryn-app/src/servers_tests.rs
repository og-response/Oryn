use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
#[cfg(unix)]
use std::process::Command;
use std::sync::mpsc::channel;

use oryn_core::services::remote::ftp::test_support::{self, FtpServer};
use oryn_ui::Secret;

use super::*;

#[cfg(unix)]
#[allow(clippy::print_stderr)]
#[path = "../../oryn-core/tests/common/mod.rs"]
mod common;

fn there(profile: &RemoteProfile) -> Server {
    Server {
        protocol: match profile.protocol {
            profile::Protocol::Sftp => Protocol::Sftp,
            profile::Protocol::Ftps => Protocol::Ftps,
            profile::Protocol::Ftp => Protocol::Ftp,
        },
        user: profile.username.clone(),
        host: profile.host.clone(),
        port: profile.port,
    }
}

fn call(
    visit: &Visit,
    server: &Server,
    path: &str,
    reply: Option<Reply>,
) -> Result<FarFolder, Hurdle> {
    let call = Call {
        server: server.clone(),
        path: path.into(),
        reply,
    };
    visit(&call, &AtomicBool::new(false))
}

fn hurdle(result: Result<FarFolder, Hurdle>) -> Hurdle {
    result.err().expect("something is in the way")
}

fn names(folder: &FarFolder) -> Vec<(&str, bool)> {
    let files = folder.files.iter();
    let mut names: Vec<_> = files.map(|f| (f.name.as_str(), f.folder)).collect();
    names.sort();
    names
}

fn password(text: &str) -> Option<Reply> {
    Some(Reply::Password(Secret::new(text)))
}

fn ftp(dir: &Path, tls: bool) -> (FtpServer, Server) {
    let ftp = test_support::start(dir, tls);
    std::fs::create_dir(ftp.served.join("sub")).unwrap();
    std::fs::write(ftp.served.join("a.txt"), "12345").unwrap();
    let server = there(&ftp.profile);
    (ftp, server)
}

/// No file below the folder holds the password.
fn is_nowhere(dir: &Path, secret: &str) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            is_nowhere(&path, secret);
        } else {
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).to_string();
            assert!(!text.contains(secret), "{}", path.display());
        }
    }
}

#[test]
fn a_password_is_asked_for_and_kept_until_oryn_quits() {
    for tls in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (ftp, server) = ftp(dir.path(), tls);
        if let Some(cert) = &ftp.cert {
            test_support::trust(cert);
        }
        let ssh = dir.path().join("ssh");
        let visit = visit(ssh.clone());
        let ask = |wrong| Hurdle::Ask(Question::Password { wrong });
        assert_eq!(hurdle(call(&visit, &server, "", None)), ask(false));
        let wrong = password(&test_support::wrong_password());
        assert_eq!(hurdle(call(&visit, &server, "", wrong)), ask(true));
        // It is not sent a second time.
        assert_eq!(hurdle(call(&visit, &server, "", None)), ask(false));
        let right = password(test_support::password());
        let folder = call(&visit, &server, "", right).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(folder.path, "/");
        assert_eq!(names(&folder), [("a.txt", false), ("sub", true)]);
        let file = folder.files.iter().find(|file| file.name == "a.txt");
        let file = file.unwrap();
        assert!(file.size == 5 && file.modified > 0);
        let sub = call(&visit, &server, "/sub", None).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!((sub.path.as_str(), sub.files.len()), ("/sub", 0));

        for (path, words) in [("/gone", "/gone: "), ("/a.txt", "This is a file")] {
            let Hurdle::Failed(why) = hurdle(call(&visit, &server, path, None)) else {
                panic!("{path} is asked about");
            };
            assert!(why.contains(words) && !why.contains("lost"), "{why}");
            assert!(!why.contains("docs.rs") && !why.contains('['), "{why}");
            assert!(!why.contains(test_support::password()), "{why}");
        }
        assert!(!ssh.exists());
        is_nowhere(dir.path(), test_support::password());
    }
}

#[test]
fn another_user_or_server_does_not_get_the_password() {
    let dir = tempfile::tempdir().unwrap();
    let (_ftp, server) = ftp(dir.path(), false);
    let visit = visit(dir.path().join("ssh"));
    assert!(call(&visit, &server, "/", password(test_support::password())).is_ok());
    let other = Server {
        user: "somebody".into(),
        ..server
    };
    let asked = Hurdle::Ask(Question::Password { wrong: false });
    assert_eq!(hurdle(call(&visit, &other, "/", None)), asked);
}

/// A server that says what the test wants: `pass` answers a password, and `list` gives the lines for
/// a folder, or None to hang up. Also returns all that it hears.
fn scripted_ftp(
    pass: impl Fn(&str) -> String + Send + Sync + 'static,
    list: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
) -> (Server, Arc<Mutex<Vec<String>>>) {
    scripted_ftp_that_enters(pass, list, |_| true)
}

/// A [`scripted_ftp`] that refuses to enter the folders that `enters` says no to.
fn scripted_ftp_that_enters(
    pass: impl Fn(&str) -> String + Send + Sync + 'static,
    list: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    enters: impl Fn(&str) -> bool + Send + Sync + 'static,
) -> (Server, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let (log, script) = (heard.clone(), Arc::new((pass, list, enters)));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut out, log, script) = (stream.unwrap(), log.clone(), script.clone());
            std::thread::spawn(move || {
                let data = TcpListener::bind("127.0.0.1:0").unwrap();
                let port = data.local_addr().unwrap().port();
                out.write_all(b"220 ready\r\n").unwrap();
                for line in BufReader::new(out.try_clone().unwrap()).lines() {
                    let Ok(line) = line else { break };
                    log.lock().unwrap().push(line.clone());
                    let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
                    let reply = match word {
                        "USER" => "331 password please".into(),
                        "PASS" => (script.0)(rest),
                        "CWD" if !(script.2)(rest) => "550 no".into(),
                        "TYPE" | "CWD" => "200 ok".into(),
                        "PWD" => "257 \"/home/me\"".into(),
                        "PASV" => format!("227 (127,0,0,1,{},{})", port >> 8, port & 255),
                        "LIST" => {
                            let Some(lines) = (script.1)(rest) else { break };
                            out.write_all(b"150 here it comes\r\n").unwrap();
                            let (mut sent, _) = data.accept().unwrap();
                            sent.write_all(lines.as_bytes()).unwrap();
                            "226 done".into()
                        }
                        _ => "502 not here".to_string(),
                    };
                    if out.write_all(format!("{reply}\r\n").as_bytes()).is_err() {
                        break;
                    }
                }
            });
        }
    });
    let server = Server {
        protocol: Protocol::Ftp,
        user: "me".into(),
        host: "127.0.0.1".into(),
        port,
    };
    (server, heard)
}

fn right_or_530(password: &str) -> String {
    match password {
        "right" => "230 in".into(),
        _ => "530 no".into(),
    }
}

#[test]
fn a_password_that_never_led_in_is_sent_once() {
    for refusal in ["530 no", "430 wrong name or password", "421 bye", "535 no"] {
        let pass = move |password: &str| match password {
            "" => "530 no".to_string(),
            _ => refusal.into(),
        };
        let (server, heard) = scripted_ftp(pass, |_| Some(String::new()));
        let visit = visit("/no/such/folder".into());
        let asks = Hurdle::Ask(Question::Password { wrong: false });
        let refused = hurdle(call(&visit, &server, "/", password("oops")));
        let wrong = Hurdle::Ask(Question::Password { wrong: true });
        let known = refusal.starts_with("530") || refusal.starts_with("430");
        assert_eq!(refused == wrong, known, "{refusal}: {refused:?}");
        for _ in 0..2 {
            assert_eq!(hurdle(call(&visit, &server, "/", None)), asks, "{refusal}");
        }
        let heard = heard.lock().unwrap();
        let sent = heard.iter().filter(|line| *line == "PASS oops").count();
        assert_eq!(sent, 1, "{refusal}");
    }
}

#[test]
fn a_late_refusal_takes_only_what_was_refused() {
    let failed = || Hurdle::Failed("The connection broke".into());
    let wrong = || Hurdle::Ask(Question::Password { wrong: true });
    let mut said = Said::default();
    said.take(&password("old").unwrap());
    let old = said.clone();
    said.take(&password("new").unwrap());
    for hurdle in [wrong(), failed()] {
        said.forget(&hurdle, &old);
        assert_eq!(said.password.as_deref(), Some("new"));
    }
    let new = said.clone();
    said.proven = true;
    said.forget(&failed(), &new);
    assert!(said.password.is_some(), "it has led in before");
    said.forget(&wrong(), &new);
    assert_eq!(said.password, None);

    let key = PathBuf::from("id_rsa");
    let left_out = |passphrase: Option<&str>| Reply::Passphrase {
        key: key.clone(),
        passphrase: passphrase.map(Secret::new),
    };
    said.take(&left_out(None));
    let old = said.clone();
    said.take(&left_out(Some("open sesame")));
    let asks = Hurdle::Ask(Question::Passphrase {
        key: key.clone(),
        wrong: true,
    });
    for hurdle in [&failed(), &asks] {
        said.forget(hurdle, &old);
        assert!(said.passphrases[&key].is_some());
    }
}

#[test]
fn an_answer_to_one_folder_counts_for_another_that_is_on_its_way() {
    let (release, wait) = channel::<()>();
    let (asked, is_asked) = channel();
    let (wait, asked) = (Mutex::new(wait), Mutex::new(asked));
    let pass = move |password: &str| {
        if password.is_empty() {
            asked.lock().unwrap().send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
        }
        right_or_530(password)
    };
    let (server, _) = scripted_ftp(pass, |_| Some(String::new()));
    let visit = visit("/no/such/folder".into());
    let slow = {
        let (visit, server) = (visit.clone(), server.clone());
        std::thread::spawn(move || call(&visit, &server, "/b", None).is_ok())
    };
    is_asked.recv().unwrap();
    assert!(call(&visit, &server, "/a", password("right")).is_ok());
    release.send(()).unwrap();
    assert!(slow.join().unwrap(), "it is asked for a second time");
}

#[test]
fn a_password_that_is_being_tried_is_not_sent_for_another_folder_too() {
    let asks = |wrong| Hurdle::Ask(Question::Password { wrong });
    for (typed, right) in [("oops", false), ("right", true)] {
        let (release, wait) = channel::<()>();
        let (asked, is_asked) = channel();
        let (wait, asked) = (Mutex::new(wait), Mutex::new(asked));
        let first = AtomicBool::new(true);
        let pass = move |password: &str| {
            if password == typed && first.swap(false, Ordering::SeqCst) {
                asked.lock().unwrap().send(()).unwrap();
                wait.lock().unwrap().recv().unwrap();
            }
            right_or_530(password)
        };
        let (server, heard) = scripted_ftp(pass, |_| Some(String::new()));
        let visit = visit("/no/such/folder".into());
        let begin = |path: &'static str, reply| {
            let (visit, server) = (visit.clone(), server.clone());
            std::thread::spawn(move || call(&visit, &server, path, reply))
        };
        let slow = begin("/a", password(typed));
        is_asked.recv().unwrap();
        let other = begin("/b", None);
        // Who gives up does not wait for the first one.
        let stop = Arc::new(AtomicBool::new(false));
        let given_up = {
            let (visit, stop) = (visit.clone(), stop.clone());
            let call = Call {
                server: server.clone(),
                path: "/c".into(),
                reply: None,
            };
            std::thread::spawn(move || visit(&call, &stop))
        };
        std::thread::sleep(2 * LOOK);
        assert!(!other.is_finished() && !given_up.is_finished());
        stop.store(true, Ordering::Relaxed);
        assert_eq!(hurdle(given_up.join().unwrap()), nobody_waits());
        assert!(!other.is_finished());
        let count = |line: String| heard.lock().unwrap().iter().filter(|l| **l == line).count();
        assert_eq!(count(format!("PASS {typed}")), 1);

        release.send(()).unwrap();
        let (slow, other) = (slow.join().unwrap(), other.join().unwrap());
        if right {
            assert!(slow.is_ok() && other.is_ok());
        } else {
            assert_eq!((hurdle(slow), hurdle(other)), (asks(true), asks(false)));
            assert_eq!(count(format!("PASS {typed}")), 1);
        }
    }
}

#[test]
fn a_login_that_panics_lets_the_others_go_on() {
    let (server, _) = scripted_ftp(right_or_530, |_| None);
    let servers = Servers {
        ssh: "/no/such/folder".into(),
        known: Mutex::default(),
        tried: Condvar::new(),
    };
    let known = Known {
        said: Said {
            password: Some("right".into()),
            ..Said::default()
        },
        ..Known::default()
    };
    servers.known().insert(server.clone(), known);
    let go = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let login = scope.spawn(|| {
            let (_, _, trial) = servers.said(&server, &go).unwrap();
            assert!(trial.is_none(), "it is on trial");
        });
        assert!(login.join().is_err());
    });
    assert!(!servers.known()[&server].on_trial);
    assert!(
        servers
            .said(&server, &go)
            .is_ok_and(|said| said.2.is_some())
    );
}

#[test]
fn an_empty_folder_opens_when_the_one_around_it_does_not_name_it() {
    let list = |path: &str| match path {
        "/srv" => Some("-rw-r--r-- 1 a b 5 Nov 22 2025 file\r\n".into()),
        "/closed" => None,
        _ => Some(String::new()),
    };
    let (server, _) = scripted_ftp(right_or_530, list);
    let visit = visit("/no/such/folder".into());
    let start =
        call(&visit, &server, "", password("right")).unwrap_or_else(|why| panic!("{why:?}"));
    assert_eq!((start.path.as_str(), start.files.len()), ("/home/me", 0));
    let below = call(&visit, &server, "~/a/b", None).unwrap_or_else(|why| panic!("{why:?}"));
    assert_eq!(below.path, "/home/me/a/b");
    let hidden = call(&visit, &server, "/srv/.hidden", None);
    assert!(
        hidden
            .unwrap_or_else(|why| panic!("{why:?}"))
            .files
            .is_empty()
    );
    for (path, words) in [("/srv/file", "This is a file"), ("/closed/a", "was lost")] {
        let Hurdle::Failed(why) = hurdle(call(&visit, &server, path, None)) else {
            panic!("it asks");
        };
        assert!(why.contains(words), "{path}: {why}");
    }
}

#[test]
fn a_file_that_the_server_lists_as_its_own_content_is_no_folder() {
    let line = |name: &str| Some(format!("-rw-r--r-- 1 a b 5 Nov 22 2025 {name}\r\n"));
    let (server, _) = scripted_ftp(right_or_530, move |path| match path {
        "/srv" => Some(
            "-rw-r--r-- 1 a b 5 Nov 22 2025 named\r\n\
             -rw-r--r-- 1 a b 5 Nov 22 2025 whole\r\n\
             drwxr-xr-x 1 a b 5 Nov 22 2025 same\r\n"
                .into(),
        ),
        "/srv/named" => line("named"),
        "/srv/whole" => line("/srv/whole"),
        // A folder with one file of its own name is a folder.
        "/srv/same" => line("same"),
        _ => Some(String::new()),
    });
    let visit = visit("/no/such/folder".into());
    for path in ["/srv/named", "/srv/whole"] {
        let Hurdle::Failed(why) = hurdle(call(&visit, &server, path, password("right"))) else {
            panic!("it asks");
        };
        assert!(why.contains("This is a file"), "{path}: {why}");
    }
    let same = call(&visit, &server, "/srv/same", None).unwrap_or_else(|why| panic!("{why:?}"));
    assert_eq!(names(&same), [("same", false)]);
}

#[test]
fn a_connection_that_the_server_closed_is_made_again_once() {
    let file = || Some("-rw-r--r-- 1 a b 5 Nov 22 2025 file\r\n".into());
    let breaks = AtomicBool::new(true);
    let (server, heard) = scripted_ftp(right_or_530, move |path| match path {
        "/broken" => None,
        "/once" if breaks.swap(false, Ordering::SeqCst) => None,
        _ => file(),
    });
    let visit = visit("/no/such/folder".into());
    let logins = || {
        let heard = heard.lock().unwrap();
        heard.iter().filter(|line| *line == "PASS right").count()
    };
    assert!(call(&visit, &server, "/", password("right")).is_ok());
    assert!(call(&visit, &server, "/once", None).is_ok());
    assert_eq!(logins(), 2);
    for count in [3, 4] {
        // After the first round there is no idle one, and then a new one is not made twice.
        let Hurdle::Failed(why) = hurdle(call(&visit, &server, "/broken", None)) else {
            panic!("it asks");
        };
        assert!(why.contains("was lost") && logins() == count, "{why}");
    }
}

/// Oryn closes a connection when an answer comes too late, as nobody knows what the next one is for.
#[test]
fn a_connection_that_a_timeout_closed_is_made_again_once() {
    test_support::set_timeout(Duration::from_millis(300));
    let looks = AtomicBool::new(false);
    let late = || std::thread::sleep(Duration::from_millis(900));
    let (server, heard) = scripted_ftp(right_or_530, move |path| {
        match path {
            "/slow" => late(),
            // The second time it is about the link.
            "/links" if looks.swap(true, Ordering::SeqCst) => late(),
            _ => {}
        }
        Some("lrwxrwxrwx 1 a b 5 Nov 22 2025 link -> file\r\n".into())
    });
    let visit = visit("/no/such/folder".into());
    let count = |line: &str| {
        let heard = heard.lock().unwrap();
        heard.iter().filter(|heard| *heard == line).count()
    };
    let folder = call(&visit, &server, "/links", password("right")).unwrap();
    assert_eq!(names(&folder), [("link", false)]);
    assert_eq!((count("LIST /links"), count("PASS right")), (2, 1));
    // The idle connection is the closed one, and a new one is as late.
    let Hurdle::Failed(why) = hurdle(call(&visit, &server, "/slow", None)) else {
        panic!("it asks");
    };
    assert!(why.contains("was lost"), "{why}");
    assert_eq!((count("LIST /slow"), count("PASS right")), (1, 2));
    assert!(call(&visit, &server, "/", None).is_ok());
    assert_eq!(count("PASS right"), 3);
}

/// A look at a link goes into it and back. Where it cannot come back, the connection is left in
/// the folder of the link, and the folder that Oryn starts in would be that one.
#[test]
fn a_connection_that_cannot_go_back_from_a_link_is_not_used_again() {
    let list = |_: &str| Some("lrwxrwxrwx 1 a b 5 Nov 22 2025 link -> dir\r\n".into());
    let (server, heard) = scripted_ftp_that_enters(right_or_530, list, |to| to != "/home/me");
    let visit = visit("/no/such/folder".into());
    let folder = call(&visit, &server, "/links", password("right")).unwrap();
    assert_eq!(names(&folder), [("link", false)]);
    assert!(call(&visit, &server, "", None).is_ok());
    let heard = heard.lock().unwrap();
    let logins = heard.iter().filter(|line| *line == "PASS right").count();
    assert_eq!(logins, 2, "{heard:?}");
}

#[test]
fn nothing_is_read_when_the_user_gave_up_during_the_login() {
    let stop = Arc::new(AtomicBool::new(false));
    let told = stop.clone();
    let pass = move |password: &str| {
        told.store(true, Ordering::Relaxed);
        right_or_530(password)
    };
    let (server, heard) = scripted_ftp(pass, |_| Some(String::new()));
    let visit = visit("/no/such/folder".into());
    let request = Call {
        server: server.clone(),
        path: "/a".into(),
        reply: password("right"),
    };
    let Hurdle::Failed(_) = hurdle(visit(&request, &stop)) else {
        panic!("it asks");
    };
    let count = |word: &str| {
        let heard = heard.lock().unwrap();
        heard.iter().filter(|line| line.starts_with(word)).count()
    };
    assert_eq!((count("PASS"), count("LIST")), (1, 0));
    // The connection is there for the next folder.
    assert!(call(&visit, &server, "/a", None).is_ok());
    assert_eq!(count("PASS"), 1);
}

/// The user gives up before the call begins, or while the server is slow to greet.
#[test]
fn a_password_that_was_not_sent_is_kept_when_the_user_gives_up() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = Server {
        protocol: Protocol::Ftp,
        user: "me".into(),
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let told = stop.clone();
    let heard = std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        told.store(true, Ordering::Relaxed);
        stream.write_all(b"220 ready\r\n").unwrap();
        let mut heard = String::new();
        let _ = stream.read_to_string(&mut heard);
        heard
    });
    let servers = Servers {
        ssh: "/no/such/folder".into(),
        known: Mutex::default(),
        tried: Condvar::new(),
    };
    let call = Call {
        server: server.clone(),
        path: "/a".into(),
        reply: password("right"),
    };
    let kept = || servers.known()[&server].said.password.clone();
    for _ in ["during it", "before it"] {
        assert_eq!(hurdle(servers.visit(&call, &stop)), nobody_waits());
        assert_eq!(kept().as_deref(), Some("right"));
        assert!(!servers.known()[&server].on_trial);
    }
    assert_eq!(heard.join().unwrap(), "");
}

#[test]
fn a_server_that_is_not_there_says_so() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let visit = visit("/no/such/folder".into());
    for protocol in [Protocol::Sftp, Protocol::Ftps, Protocol::Ftp] {
        let server = Server {
            protocol,
            user: "me".into(),
            host: "127.0.0.1".into(),
            port,
        };
        let Hurdle::Failed(why) = hurdle(call(&visit, &server, "/", None)) else {
            panic!("it asks");
        };
        assert!(why.contains("127.0.0.1"), "{why}");
    }
}

/// The test of a real SSH server runs in a process of its own, as libssh2 finds the agent of the
/// user through the environment.
#[cfg(unix)]
#[test]
fn a_real_ssh_server_is_looked_at() {
    let home = tempfile::tempdir().unwrap();
    let done = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "servers::tests::ssh::alone",
            "--ignored",
            "--nocapture",
        ])
        .env("HOME", home.path())
        .env("ORYN_DATA_DIR", home.path().join("data"))
        .env("SSH_AUTH_SOCK", home.path().join("no-agent"))
        .env(ssh::ALONE, "yes")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

#[cfg(unix)]
mod ssh {
    use std::io::Read;
    use std::net::{Shutdown, TcpStream};
    use std::sync::atomic::AtomicU16;

    use super::common::{fingerprint, keygen, serve, serve_with, start_sshd};
    use super::*;

    pub const ALONE: &str = "ORYN_TEST_ALONE";

    const HYBRID: &str = "mlkem768x25519-sha256";

    /// A way to a server that can break, and that can lead to another one.
    struct Way {
        port: u16,
        to: Arc<AtomicU16>,
        open: Arc<Mutex<Vec<TcpStream>>>,
    }

    impl Way {
        fn new(to: u16) -> Way {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let to = Arc::new(AtomicU16::new(to));
            let open: Arc<Mutex<Vec<TcpStream>>> = Arc::default();
            let (target, streams) = (to.clone(), open.clone());
            std::thread::spawn(move || {
                for near in listener.incoming() {
                    let near = near.unwrap();
                    let far = TcpStream::connect(("127.0.0.1", target.load(Ordering::SeqCst)));
                    let far = far.unwrap();
                    for (from, to) in [(&near, &far), (&far, &near)] {
                        let (from, to) = (from.try_clone().unwrap(), to.try_clone().unwrap());
                        streams.lock().unwrap().push(from.try_clone().unwrap());
                        std::thread::spawn(move || pass(from, to));
                    }
                }
            });
            Way { port, to, open }
        }

        fn cut(&self) {
            for stream in self.open.lock().unwrap().drain(..) {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    fn pass(mut from: TcpStream, mut to: TcpStream) {
        let mut buffer = [0; 4096];
        while let Ok(read) = from.read(&mut buffer) {
            if read == 0 || to.write_all(&buffer[..read]).is_err() {
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    }

    /// Whether the server of this machine takes `line` in its config. The key `host` is in `dir`.
    fn sshd_knows(dir: &Path, line: &str) -> bool {
        let config = dir.join("sshd_config_tried");
        let host = dir.join("host");
        std::fs::write(&config, format!("{line}\nHostKey {}\n", host.display())).unwrap();
        let mut tried = Command::new("/usr/sbin/sshd");
        let tried = tried.arg("-t").arg("-f").arg(&config).output();
        tried.is_ok_and(|out| out.status.success())
    }

    fn lock(key: &Path) {
        let mut change = Command::new("ssh-keygen");
        change.args(["-q", "-p", "-P", "", "-N", "open sesame", "-f"]);
        assert!(change.arg(key).output().unwrap().status.success());
    }

    #[test]
    #[ignore = "a_real_ssh_server_is_looked_at runs it"]
    fn alone() {
        assert!(std::env::var_os(ALONE).is_some(), "not with the real agent");
        let root = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(root.path()).unwrap();
        let Some((sshd, profile)) = start_sshd(&dir) else {
            return;
        };
        // Where sshd has it, this server takes only the key exchange that is safe from quantum
        // computers, so the question about its key and each new connection have to ask for it.
        // An older sshd takes what it has, as before.
        let only = format!("KexAlgorithms {HYBRID}");
        let mut sshd = Some(sshd);
        if sshd_knows(&dir, &only) {
            // The port has to be free first.
            drop(sshd.take());
            let host = dir.join("host");
            sshd = serve_with(&dir, profile.port, &[&host], &only)
                .or_else(|| serve(&dir, profile.port, &[&host]));
        }
        let Some(_sshd) = sshd else {
            return;
        };
        let way = Way::new(profile.port);
        let server = Server {
            port: way.port,
            ..there(&profile)
        };
        let ssh = dir.join("ssh");
        std::fs::create_dir(&ssh).unwrap();
        let served = dir.join("served");
        std::fs::create_dir_all(served.join("sub")).unwrap();
        std::fs::write(served.join("a.txt"), "12345").unwrap();
        std::os::unix::fs::symlink("sub", served.join("link")).unwrap();
        std::os::unix::fs::symlink("nowhere", served.join("lost")).unwrap();
        let served = served.to_str().unwrap();
        let key = ssh.join("id_ed25519");
        std::fs::copy(dir.join("user"), &key).unwrap();
        lock(&key);

        let visit = visit(ssh.clone());
        let known_hosts = ssh.join("known_hosts");
        let trust = Reply::Trust(profile.expected_fingerprint.clone().unwrap());
        for _ in 0..2 {
            let Hurdle::Ask(Question::NewKey { kind, fingerprint }) =
                hurdle(call(&visit, &server, served, None))
            else {
                panic!("the key is not asked about");
            };
            assert_eq!(kind, "ssh-ed25519");
            assert_eq!(Some(fingerprint), profile.expected_fingerprint);
            assert!(!known_hosts.exists(), "nobody has said yes");
        }
        let ask = |wrong| {
            let key = key.clone();
            Hurdle::Ask(Question::Passphrase { key, wrong })
        };
        assert_eq!(
            hurdle(call(&visit, &server, served, Some(trust))),
            ask(false)
        );
        assert!(known_hosts.is_file());
        let passphrase = |text: Option<&str>| {
            let (key, passphrase) = (key.clone(), text.map(Secret::new));
            Some(Reply::Passphrase { key, passphrase })
        };
        let wrong = passphrase(Some("sesame"));
        assert_eq!(hurdle(call(&visit, &server, served, wrong)), ask(true));
        // Without the key nothing is left, and then it is asked for again.
        let Hurdle::Failed(_) = hurdle(call(&visit, &server, served, passphrase(None))) else {
            panic!("it asks");
        };
        assert_eq!(hurdle(call(&visit, &server, served, None)), ask(false));
        let right = passphrase(Some("open sesame"));
        let folder = call(&visit, &server, served, right).unwrap_or_else(|why| panic!("{why:?}"));
        let right = [
            ("a.txt", false),
            ("link", true),
            ("lost", false),
            ("sub", true),
        ];
        assert_eq!(names(&folder), right);
        let start = call(&visit, &server, "", None).unwrap_or_else(|why| panic!("{why:?}"));
        assert!(start.path.starts_with('/'));
        for (path, words) in [("a.txt", "This is a file"), ("gone", "gone")] {
            let path = format!("{served}/{path}");
            let Hurdle::Failed(why) = hurdle(call(&visit, &server, &path, None)) else {
                panic!("it asks");
            };
            assert!(why.contains(words) && !why.contains('['), "{why}");
        }

        way.cut();
        // The passphrase is still known, so nothing is asked again.
        assert!(call(&visit, &server, served, None).is_ok());

        // Now another server answers there.
        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let other = keygen(&elsewhere, "other", "ed25519");
        let port = free_port();
        std::fs::copy(dir.join("user.pub"), elsewhere.join("user.pub")).unwrap();
        let _other = serve(&elsewhere, port, &[&other]).unwrap();
        way.to.store(port, Ordering::SeqCst);
        way.cut();
        for _ in 0..2 {
            let found = hurdle(call(&visit, &server, served, None));
            let Hurdle::Ask(Question::BadKey(why)) = found else {
                panic!("the changed key is taken: {found:?}");
            };
            assert!(why.contains("line 1 of"), "{why}");
        }
        // The user has made sure of it, and known_hosts says no more what the key was.
        std::fs::remove_file(&known_hosts).unwrap();
        let asks = Hurdle::Ask(Question::NewKey {
            kind: "ssh-ed25519".into(),
            fingerprint: fingerprint(&other),
        });
        assert_eq!(hurdle(call(&visit, &server, served, None)), asks);
        let trust = Some(Reply::Trust(fingerprint(&other)));
        assert!(call(&visit, &server, served, trust).is_ok());

        // This one hangs up at the first wrong password.
        let strict = dir.join("strict");
        std::fs::create_dir(&strict).unwrap();
        let host = keygen(&strict, "host", "ed25519");
        let port = free_port();
        let config = "MaxAuthTries 1\nPasswordAuthentication yes\nLogLevel VERBOSE";
        let _strict = serve_with(&strict, port, &[&host], config).unwrap();
        // Nobody on this machine, so that no real account sees a wrong password.
        let server = Server {
            user: "oryn-test-nobody".into(),
            port,
            ..server
        };
        std::fs::remove_file(&key).unwrap();
        let trust = Some(Reply::Trust(fingerprint(&host)));
        let asks = Hurdle::Ask(Question::Password { wrong: false });
        assert_eq!(hurdle(call(&visit, &server, "", trust)), asks);
        hurdle(call(&visit, &server, "", password("oops")));
        for _ in 0..2 {
            assert_eq!(hurdle(call(&visit, &server, "", None)), asks);
        }
        let log = std::fs::read_to_string(strict.join("sshd.log")).unwrap();
        assert_eq!(log.matches("Failed password").count(), 1, "{log}");

        // This one takes a password only as the answer to a question.
        let asking = dir.join("asking");
        std::fs::create_dir(&asking).unwrap();
        let port = free_port();
        let config = "KbdInteractiveAuthentication yes\nUsePAM yes\nLogLevel VERBOSE";
        let _asking = serve_with(&asking, port, &[&host], config).unwrap();
        let server = Server { port, ..server };
        let trust = Some(Reply::Trust(fingerprint(&host)));
        assert_eq!(hurdle(call(&visit, &server, "", trust)), asks);
        let wrong = Hurdle::Ask(Question::Password { wrong: true });
        let refused = hurdle(call(&visit, &server, "", password("oops")));
        let log = std::fs::read_to_string(asking.join("sshd.log")).unwrap();
        assert_eq!(refused, wrong, "{log}");
        assert!(log.contains("Failed keyboard-interactive"), "{log}");
        assert_eq!(hurdle(call(&visit, &server, "", None)), asks);
    }

    fn free_port() -> u16 {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    }
}
