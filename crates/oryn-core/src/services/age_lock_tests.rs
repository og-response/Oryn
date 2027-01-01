use super::*;
use age::secrecy::ExposeSecret;

const SSH_PUBLIC: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHXILVS9VpwQyyqdly3ZWDSPruTcFIB/7hBuwFcUATNo";
const SSH_BODY: &str = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZWQyNTUxOQAAACB1yC1UvVacEMsqnZct2Vg0j67k3BSAf+4QbsBXFAEzaAAAAIjMUW2ZzFFtmQAAAAtzc2gtZWQyNTUxOQAAACB1yC1UvVacEMsqnZct2Vg0j67k3BSAf+4QbsBXFAEzaAAAAEDCtfXzp5M1WKFVvtLXCGaLOB7HsoC7NzRhIuc8rvxnV3XILVS9VpwQyyqdly3ZWDSPruTcFIB/7hBuwFcUATNoAAAAAAECAwQF";
const SSH_LOCKED_BODY: &str = "b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0AAAAGAAAABAnPI+VFSDyN9REdgeKnqszAAAAGAAAAAEAAAAzAAAAC3NzaC1lZDI1NTE5AAAAIFh7joviTFKXAPa4BjlqkalBzqqIsEduGf+TSYhTk/PiAAAAkIpFnwjH3MNiO564XHqxKdmGqlu1Y8pooHRE+1TfQSV8TXF1rp8g2C07WKFNagz9zsB9AbsHI+2g4ABa/XZsrdzeHg8+hLa/fPEl1ZOIAHSCHAQGYv0JydPmRZATP3OwfuZA86TZBQa4oxQ/9B4F9FT3xXyvKtDV5vNKhaeTzTUDXIg93mhsripnoEO0BnYtWA==";
const RSA_PUBLIC: &str = "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQDOwuPi41nAWmoY8S0Te26a0pZusL0gvkYUzBJAYRLIpmsogck/kIX3P0l5cWbDaZjq6psoDbAj7rIvz1f7x75HVIFB8srUjeCgAboQEwGwBt9Wy+R7Qo9ZtjuNrNiTd8OvGJXhogv4TOLmDhmXZI0WoqtzhOAZiQcFkQjw6EvHFKXJg9gn4laLBMXDHXsgyvRDFpJR9Gfdc7L8vBvWFtnYhvMY9TpaYRtpvgLs+4cck80qt/i1cMNnxO1AueA4UrsiS6W5h9fYYaa21srJYELxnKm9iuwhBvJK9z28gHaYX7RxKHHhWHRQ9wGA5BA/8EsqFvQwv3VzmzaJoFuXqwSZ";

fn ssh_key(body: &str) -> String {
    let mut text = format!("-----BEGIN {} PRIVATE KEY-----\n", "OPENSSH");
    for line in body.as_bytes().chunks(70) {
        text.push_str(std::str::from_utf8(line).unwrap());
        text.push('\n');
    }
    text + &format!("-----END {} PRIVATE KEY-----\n", "OPENSSH")
}

fn keys(text: &str, folder: &Path) -> Result<Sealer, Refusal> {
    sealer(&Lock::Keys {
        text: text.into(),
        folder: folder.into(),
    })
}

fn word(text: &str) -> Zeroizing<String> {
    Zeroizing::new(text.to_string())
}

fn with_word(text: &str) -> (Sealer, Unsealer) {
    let sealer = sealer(&Lock::Passphrase(word(text))).unwrap();
    let key = Key::Passphrase(word(text));
    (sealer, unsealer(&key, Path::new("")).unwrap())
}

fn with_file(name: &str, folder: &Path) -> Result<Unsealer, Refusal> {
    unsealer(&Key::File(name.into()), folder)
}

struct Room(tempfile::TempDir);

impl Room {
    fn new() -> Room {
        let room = Room(tempfile::tempdir().unwrap());
        fs::create_dir_all(room.at("docs/deep")).unwrap();
        fs::write(room.at("plan.txt"), "the plan").unwrap();
        fs::write(room.at("docs/deep/note.txt"), "deep note").unwrap();
        room
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn seal(&self, name: &str, to: &str, sealer: &Sealer) -> Result<(), Refusal> {
        seal(&self.at(name), &self.at(to), sealer, &mut |_| true)
    }

    fn unseal(&self, name: &str, to: &str, unsealer: &Unsealer) -> Result<(), Refusal> {
        unseal(&self.at(name), &self.at(to), unsealer, &mut |_| true)
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).unwrap()
    }

    fn change(&self, name: &str, change: impl FnOnce(&mut Vec<u8>)) {
        let mut bytes = fs::read(self.at(name)).unwrap();
        change(&mut bytes);
        fs::write(self.at(name), bytes).unwrap();
    }
}

fn said<T>(done: Result<T, Refusal>) -> String {
    done.err().expect("a refusal").to_string()
}

#[test]
fn a_file_and_a_folder_come_back_with_their_passphrase() {
    let room = Room::new();
    let (sealer, unsealer) = with_word(" spaced words ");
    let mut read = 0;
    let step = &mut |bytes| {
        read += bytes;
        true
    };
    seal(&room.at("plan.txt"), &room.at("a.age"), &sealer, step).unwrap();
    assert_eq!(read, 8);
    let sealed = fs::read(room.at("a.age")).unwrap();
    assert!(sealed.starts_with(b"age-encryption.org/v1"));
    assert!(!sealed.windows(8).any(|part| part == b"the plan"));
    assert!(asks_passphrase(&room.at("a.age")).unwrap());
    opens(&room.at("a.age"), &unsealer).unwrap();
    room.unseal("a.age", "back.txt", &unsealer).unwrap();
    assert_eq!(room.text("back.txt"), "the plan");

    room.seal("docs", "docs.tar.age", &sealer).unwrap();
    room.unseal("docs.tar.age", "docs.tar", &unsealer).unwrap();
    let mut tar = tar::Archive::new(File::open(room.at("docs.tar")).unwrap());
    tar.unpack(room.at("out")).unwrap();
    assert_eq!(room.text("out/docs/deep/note.txt"), "deep note");
}

#[test]
fn files_of_0_0_22_and_of_the_age_program_open() {
    let room = Room::new();
    for (name, bytes) in [
        (
            "0.0.22",
            &include_bytes!("age_lock_tests/oryn-0.0.22.age")[..],
        ),
        ("age", include_bytes!("age_lock_tests/age-1.3.2.age")),
        (
            "armored",
            include_bytes!("age_lock_tests/age-1.3.2-armored.age"),
        ),
    ] {
        fs::write(room.at("old.age"), bytes).unwrap();
        let (_, unsealer) = with_word("correct horse battery staple");
        room.unseal("old.age", name, &unsealer).unwrap();
        assert_eq!(room.text(name), "An old secret\n");
    }
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_what_was_written() {
    use std::os::unix::fs::PermissionsExt;

    let room = Room::new();
    let (sealer, unsealer) = with_word("pass");
    room.seal("plan.txt", "a.age", &sealer).unwrap();
    room.unseal("a.age", "back.txt", &unsealer).unwrap();
    make_key(room.0.path()).unwrap();
    for name in ["a.age", "back.txt", "age-key.txt"] {
        let mode = fs::metadata(room.at(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
#[allow(deprecated)]
fn a_wrong_passphrase_or_key_writes_nothing() {
    let room = Room::new();
    let (sealer, _) = with_word("right");
    let (_, wrong) = with_word("wrong");
    room.seal("plan.txt", "a.age", &sealer).unwrap();
    let identity = age::x25519::Identity::generate();
    fs::write(room.at("me.txt"), identity.to_string().expose_secret()).unwrap();
    let by_key = with_file("me.txt", room.0.path()).unwrap();
    for unsealer in [wrong, by_key] {
        for done in [
            opens(&room.at("a.age"), &unsealer),
            room.unseal("a.age", "back.txt", &unsealer),
        ] {
            assert!(matches!(done, Err(Refusal::WrongKey)));
        }
        assert!(!room.at("back.txt").exists());
    }
}

#[test]
#[allow(deprecated)]
fn public_keys_typed_or_listed_in_a_file_all_open_the_result() {
    let room = Room::new();
    let [one, two] = [(); 2].map(|()| age::x25519::Identity::generate());
    let list = format!("# team\n\n{}\n", two.to_public());
    fs::write(room.at("team.txt"), list).unwrap();
    let text = format!("{}, team.txt\n{SSH_PUBLIC} me@home", one.to_public());
    let sealer = keys(&text, room.0.path()).unwrap();
    room.seal("plan.txt", "a.age", &sealer).unwrap();
    assert!(!asks_passphrase(&room.at("a.age")).unwrap());
    let secrets = [
        one.to_string().expose_secret().to_string(),
        two.to_string().expose_secret().to_string(),
        ssh_key(SSH_BODY),
    ];
    for (number, secret) in secrets.iter().enumerate() {
        fs::write(room.at("key"), secret).unwrap();
        let back = format!("back{number}");
        let unsealer = with_file("key", room.0.path()).unwrap();
        room.unseal("a.age", &back, &unsealer).unwrap();
        assert_eq!(room.text(&back), "the plan");
    }
    assert!(keys(RSA_PUBLIC, room.0.path()).is_ok());
}

#[test]
fn bad_keys_and_key_files_are_named() {
    let room = Room::new();
    let folder = room.0.path();
    fs::write(room.at("bad.txt"), "# ok\nnot a key\n").unwrap();
    fs::write(room.at("odd.txt"), [0xff, 0xfe, b'\n']).unwrap();
    fs::write(room.at("locked"), ssh_key(SSH_LOCKED_BODY)).unwrap();
    let huge = "#".repeat(KEY_FILE_LIMIT as usize + 1);
    fs::write(room.at("huge.txt"), huge).unwrap();
    let long = "x".repeat(60);
    let cut = "x".repeat(40);
    for (text, right) in [
        (" , ", "It needs a public key.".to_string()),
        (
            "age1nope",
            "“age1nope” is neither a public key nor a file of keys.".into(),
        ),
        (
            &long,
            format!("“{cut}…” is neither a public key nor a file of keys."),
        ),
        ("bad.txt", "Line 2 of “bad.txt” is not a public key.".into()),
        ("odd.txt", "“odd.txt” is not a file of keys.".into()),
        (
            "huge.txt",
            "“huge.txt” is too large for a file of keys.".into(),
        ),
    ] {
        assert_eq!(said(keys(text, folder)), right);
    }
    for (name, right) in [
        ("plan.txt", "“plan.txt” is no private key of age or SSH."),
        (
            "locked",
            "Oryn cannot use the key in “locked”. It takes age keys, and SSH keys without a passphrase.",
        ),
        ("gone", "“gone” cannot be read."),
    ] {
        assert_eq!(said(with_file(name, folder)), right);
    }
}

#[test]
fn names_of_key_files_may_hold_commas_and_spaces() {
    let room = Room::new();
    let folder = room.0.path();
    let [one, two] = [(); 2].map(|()| age::x25519::Identity::generate());
    let public = |key: &age::x25519::Identity| key.to_public().to_string();
    fs::write(room.at("team"), "not a key").unwrap();
    fs::write(room.at("team,prod.pub"), public(&two)).unwrap();
    let sealer = keys(&format!("{}, team,prod.pub, ", public(&one)), folder).unwrap();
    assert_eq!(sealer.keys.len(), 2);
    let missing = said(keys("team.pub, team,prod.pub", folder));
    assert!(missing.starts_with("“team.pub” is neither"));

    let secret = |key: &age::x25519::Identity| key.to_string().expose_secret().to_string();
    fs::write(room.at(" id"), secret(&one)).unwrap();
    fs::write(room.at("id"), "not a key").unwrap();
    assert!(with_file(" id", folder).is_ok());
    fs::write(room.at("id"), secret(&one)).unwrap();
    assert!(with_file(" id ", folder).is_ok());
}

#[test]
fn a_tilde_stands_for_the_home_folder() {
    let home = dirs::home_dir().unwrap();
    assert_eq!(place("~/.ssh/id", Path::new("/a")), home.join(".ssh/id"));
    assert_eq!(place("id", Path::new("/a")), Path::new("/a").join("id"));
}

#[test]
fn a_stop_leaves_nothing() {
    let room = Room::new();
    fs::write(room.at("big.bin"), vec![7; 1 << 20]).unwrap();
    let (sealer, unsealer) = with_word("pass");
    room.seal("big.bin", "big.age", &sealer).unwrap();
    let whole = fs::read(room.at("big.age")).unwrap();
    let mut left = 300_000;
    let mut step = |bytes: u64| {
        left -= bytes as i64;
        left > 0
    };
    let sealing = seal(&room.at("big.bin"), &room.at("new"), &sealer, &mut step);
    assert_eq!(said(sealing), "it was stopped");
    let folder = seal(&room.at("docs"), &room.at("new"), &sealer, &mut |_| false);
    assert!(folder.is_err());
    let mut left = 300_000;
    let mut step = |bytes: u64| {
        left -= bytes as i64;
        left > 0
    };
    let back = unseal(&room.at("big.age"), &room.at("new"), &unsealer, &mut step);
    assert!(back.is_err());
    assert!(!room.at("new").exists());
    assert_eq!(fs::read(room.at("big.age")).unwrap(), whole);
}

#[test]
fn a_damaged_file_leaves_nothing() {
    let room = Room::new();
    fs::write(room.at("big.bin"), vec![7; 200_000]).unwrap();
    let (sealer, unsealer) = with_word("pass");
    room.seal("big.bin", "whole.age", &sealer).unwrap();
    let whole = fs::read(room.at("whole.age")).unwrap();
    let end = whole.len() - 10;
    let mac = whole.windows(4).position(|part| part == b"--- ").unwrap() + 4;
    let flip = |at: usize| move |bytes: &mut Vec<u8>| bytes[at] ^= 1;
    let chunk = 65_552;
    type Cut = Box<dyn FnOnce(&mut Vec<u8>)>;
    let cuts: [(&str, Cut); 5] = [
        ("changed at the end", Box::new(flip(end))),
        ("cut", Box::new(move |bytes| bytes.truncate(end))),
        (
            "cut between two parts",
            Box::new(move |bytes| bytes.truncate(bytes.len() - (200_000 % 65_536 + 16))),
        ),
        (
            "without a part in the middle",
            Box::new(move |bytes| drop(bytes.drain(end - 2 * chunk..end - chunk))),
        ),
        (
            "with another header",
            Box::new(move |bytes| bytes[mac] = if bytes[mac] == b'A' { b'B' } else { b'A' }),
        ),
    ];
    for (what, cut) in cuts {
        fs::write(room.at("cut.age"), &whole).unwrap();
        room.change("cut.age", cut);
        let done = room.unseal("cut.age", "back.bin", &unsealer);
        assert!(matches!(done, Err(Refusal::Damaged)), "{what}: {done:?}");
        assert!(!room.at("back.bin").exists(), "{what}");
    }
}

#[test]
fn what_is_not_encrypted_or_not_there_is_refused() {
    let room = Room::new();
    let (sealer, unsealer) = with_word("pass");
    for name in ["plan.txt", "empty"] {
        fs::File::options()
            .append(true)
            .create(true)
            .open(room.at(name))
            .unwrap();
        let asks = asks_passphrase(&room.at(name));
        assert_eq!(said(asks), "it is not encrypted with age");
        assert!(room.unseal(name, "new", &unsealer).is_err());
    }
    let gone = room.seal("gone", "new", &sealer);
    assert!(matches!(gone, Err(Refusal::Disk(_))));
    assert!(!room.at("new").exists());
}

#[test]
fn a_file_that_is_there_is_not_replaced() {
    let room = Room::new();
    let (sealer, unsealer) = with_word("pass");
    room.seal("plan.txt", "a.age", &sealer).unwrap();
    fs::write(room.at("mine"), "mine").unwrap();
    assert!(room.seal("plan.txt", "mine", &sealer).is_err());
    assert!(room.unseal("a.age", "mine", &unsealer).is_err());
    assert_eq!(room.text("mine"), "mine");
}

#[test]
fn a_passphrase_that_takes_too_much_work_is_refused_at_once() {
    let room = Room::new();
    let (sealer, unsealer) = with_word("pass");
    room.seal("plan.txt", "a.age", &sealer).unwrap();
    room.change("a.age", |bytes| {
        let text = String::from_utf8_lossy(bytes);
        let at = text.find(" 10\n").unwrap();
        bytes[at + 1..at + 3].copy_from_slice(b"40");
    });
    let done = opens(&room.at("a.age"), &unsealer);
    assert!(matches!(done, Err(Refusal::TooMuchWork)));
    assert!(said(done).starts_with("its passphrase takes more work"));
}

#[cfg(unix)]
#[test]
fn a_socket_is_no_file() {
    let room = Room::new();
    let _socket = std::os::unix::net::UnixListener::bind(room.at("socket")).unwrap();
    let (sealer, _) = with_word("pass");
    let (_, unsealer) = with_word("pass");
    let opened = room.unseal("socket", "new", &unsealer);
    assert!(matches!(opened, Err(Refusal::NotSealed)));
    let done = room.seal("socket", "new", &sealer);
    assert_eq!(said(done), "it is neither a file nor a folder");
}

#[cfg(unix)]
#[test]
fn a_folder_keeps_its_links_and_leaves_out_what_is_no_file() {
    let room = Room::new();
    let _socket = std::os::unix::net::UnixListener::bind(room.at("docs/socket")).unwrap();
    std::os::unix::fs::symlink("deep/note.txt", room.at("docs/short")).unwrap();
    std::os::unix::fs::symlink("docs", room.at("way")).unwrap();
    let (sealer, unsealer) = with_word("pass");
    room.seal("way", "way.age", &sealer).unwrap();
    room.unseal("way.age", "way.tar", &unsealer).unwrap();
    let mut tar = tar::Archive::new(File::open(room.at("way.tar")).unwrap());
    tar.unpack(room.at("out")).unwrap();
    let target = fs::read_link(room.at("out/way/short")).unwrap();
    assert_eq!(target, Path::new("deep/note.txt"));
    assert_eq!(room.text("out/way/short"), "deep note");
    assert!(!room.at("out/way/socket").exists());
}

#[test]
fn a_new_key_is_safe_from_quantum_computers_and_replaces_nothing() {
    let room = Room::new();
    let folder = room.0.path();
    let first = make_key(folder).unwrap();
    assert_eq!(first.private, room.at("age-key.txt"));
    assert_eq!(first.public, room.at("age-key.pub"));
    let public = room.text("age-key.pub");
    assert!(public.starts_with("age1pq1") && public.ends_with('\n'));
    let private = room.text("age-key.txt");
    let secret = private.strip_prefix(&format!("# public key: {public}"));
    assert!(secret.unwrap().starts_with("AGE-SECRET-KEY-PQ-1"));

    let sealer = keys("age-key.pub", folder).unwrap();
    assert_eq!(sealer.strength(), Strength::QuantumSafe);
    room.seal("plan.txt", "a.age", &sealer).unwrap();
    let unsealer = with_file("age-key.txt", folder).unwrap();
    room.unseal("a.age", "back.txt", &unsealer).unwrap();
    assert_eq!(room.text("back.txt"), "the plan");

    fs::write(room.at("age-key 2.pub"), "mine").unwrap();
    let next = make_key(folder).unwrap();
    assert_eq!(next.private, room.at("age-key 3.txt"));
    assert_eq!(next.public, room.at("age-key 3.pub"));
    assert_eq!(room.text("age-key 2.pub"), "mine");
    assert!(!room.at("age-key 2.txt").exists());
    assert_eq!(room.text("age-key.txt"), private);
    let other = with_file("age-key 3.txt", folder).unwrap();
    let done = opens(&room.at("a.age"), &other);
    assert!(matches!(done, Err(Refusal::WrongKey)));
    assert!(matches!(make_key(&room.at("gone")), Err(Refusal::Disk(_))));
}

#[test]
fn a_key_that_cannot_be_kept_leaves_no_public_half() {
    let room = Room::new();
    fs::write(room.at("half.pub"), "age1pq1").unwrap();
    let key = NewKey {
        private: room.at("gone/half.txt"),
        public: room.at("half.pub"),
    };
    let done = write_private(&key, "age1pq1", &secret("made up"));
    assert!(matches!(done, Err(Refusal::Disk(_))));
    assert!(!room.at("half.pub").exists());

    fs::write(room.at("age-key.txt"), "").unwrap();
    for number in 2..=MOST_NAMES {
        fs::write(room.at(&format!("age-key {number}.txt")), "").unwrap();
    }
    let full = make_key(room.0.path());
    assert!(matches!(full, Err(Refusal::Disk(error)) if error.kind() == ErrorKind::AlreadyExists));
}

#[test]
fn a_file_of_the_age_program_for_a_quantum_safe_key_opens() {
    let room = Room::new();
    fs::write(
        room.at("old.age"),
        include_bytes!("age_lock_tests/age-1.3.2-pq.age"),
    )
    .unwrap();
    let secret = format!(
        "AGE-SECRET-KEY-{}",
        include_str!("age_lock_tests/age-1.3.2-pq.txt")
    );
    fs::write(room.at("key"), secret).unwrap();
    let unsealer = with_file("key", room.0.path()).unwrap();
    room.unseal("old.age", "back", &unsealer).unwrap();
    assert_eq!(room.text("back"), "An old secret\n");
}

#[test]
#[allow(deprecated)]
fn older_keys_are_told_apart_and_do_not_mix_with_new_ones() {
    let room = Room::new();
    let folder = room.0.path();
    make_key(folder).unwrap();
    let older = age::x25519::Identity::generate().to_public().to_string();
    fs::write(room.at("team.txt"), format!("# team\n{older}\n")).unwrap();
    for text in [&older, SSH_PUBLIC, RSA_PUBLIC, "team.txt"] {
        assert_eq!(keys(text, folder).unwrap().strength(), Strength::Older);
        for both in [
            format!("age-key.pub, {text}"),
            format!("{text}, age-key.pub"),
        ] {
            assert!(said(keys(&both, folder)).starts_with("Keys that start with age1pq cannot"));
        }
    }
    let (by_word, _) = with_word("pass");
    assert_eq!(by_word.strength(), Strength::QuantumSafe);
}
