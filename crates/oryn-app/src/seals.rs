use std::path::Path;

use oryn_core::services::age_lock::{self, Key, Lock, Refusal, Sealer, Strength, Unsealer};
use oryn_core::services::origin::{OriginMark, hand_down};
use oryn_ui::host::{Seals, Step};
use oryn_ui::{Finding, KeyKind, Seal, Unseal};
use oryn_words::tr;

use crate::utilities;

pub struct AgeSeals<M> {
    marks: M,
}

impl<M> AgeSeals<M> {
    pub fn new(marks: M) -> AgeSeals<M> {
        AgeSeals { marks }
    }
}

impl<M: OriginMark + Send + Sync> Seals for AgeSeals<M> {
    fn seal(&self, file: &Path, to: &Path, with: &Seal, step: &mut Step) -> Result<(), String> {
        let done = sealer(with).and_then(|sealer| age_lock::seal(file, to, &sealer, step));
        done.map_err(why)
    }

    fn unseal(&self, file: &Path, to: &Path, with: &Unseal, step: &mut Step) -> Result<(), String> {
        let done = unsealer(with).and_then(|unsealer| age_lock::unseal(file, to, &unsealer, step));
        done.map_err(why)?;
        hand_down(&self.marks, file, to);
        Ok(())
    }
}

pub fn check_keys(with: &Seal) -> Finding {
    match sealer(with) {
        Ok(sealer) => match sealer.strength() {
            Strength::QuantumSafe => Finding::Done { left_out: 0 },
            Strength::Older => Finding::OlderKeys,
        },
        Err(refusal) => Finding::Refused(why(refusal)),
    }
}

pub fn make_key(folder: &Path) -> Finding {
    match age_lock::make_key(folder) {
        Ok(key) => Finding::Key {
            private: key.private,
            public: key.public,
        },
        Err(refusal) => Finding::Refused(tr!("The key cannot be made: {why}", why = why(refusal))),
    }
}

pub fn ask_key(file: &Path) -> Finding {
    match age_lock::asks_passphrase(file) {
        Ok(true) => Finding::Asks(KeyKind::Passphrase),
        Ok(false) => Finding::Asks(KeyKind::KeyFile),
        Err(refusal) => cannot(refusal),
    }
}

pub fn try_key(file: &Path, with: &Unseal) -> Finding {
    let tried = unsealer(with).and_then(|unsealer| age_lock::opens(file, &unsealer));
    match (tried, with) {
        (Ok(()), _) => Finding::Done { left_out: 0 },
        (Err(Refusal::WrongKey), Unseal::Passphrase(_)) => {
            Finding::Refused(tr!("Wrong passphrase. Try again.").into())
        }
        (Err(Refusal::WrongKey), Unseal::KeyFile { .. }) => {
            Finding::Refused(tr!("This key does not open the file.").into())
        }
        (Err(Refusal::BadKey(why)), _) => Finding::Refused(why),
        (Err(refusal), _) => cannot(refusal),
    }
}

fn cannot(refusal: Refusal) -> Finding {
    Finding::Failed(tr!(
        "The file cannot be decrypted: {why}",
        why = why(refusal)
    ))
}

fn sealer(with: &Seal) -> Result<Sealer, Refusal> {
    age_lock::sealer(&match with {
        Seal::Passphrase(secret) => Lock::Passphrase(secret.text().to_string().into()),
        Seal::Keys { text, folder } => Lock::Keys {
            text: text.clone(),
            folder: folder.clone(),
        },
    })
}

fn unsealer(with: &Unseal) -> Result<Unsealer, Refusal> {
    match with {
        Unseal::Passphrase(secret) => {
            let key = Key::Passphrase(secret.text().to_string().into());
            age_lock::unsealer(&key, Path::new(""))
        }
        Unseal::KeyFile { path, folder } => age_lock::unsealer(&Key::File(path.into()), folder),
    }
}

fn why(refusal: Refusal) -> String {
    match refusal {
        Refusal::Disk(error) => utilities::why(&error),
        refusal => refusal.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs::{self, Metadata};
    use std::io;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use age::pq::Identity;
    use age::secrecy::ExposeSecret;
    use oryn_ui::Secret;

    use super::*;

    const DONE: Finding = Finding::Done { left_out: 0 };

    #[derive(Default)]
    struct Marks(Mutex<Vec<PathBuf>>);

    impl OriginMark for Marks {
        fn read(&self, path: &Path) -> Option<Vec<u8>> {
            path.ends_with("a.age").then(|| b"web".to_vec())
        }

        fn write(&self, path: &Path, _: &Metadata, mark: &[u8]) -> io::Result<()> {
            assert_eq!(mark, b"web");
            self.0.lock().expect("no panic").push(path.into());
            Ok(())
        }
    }

    fn phrase(text: &str) -> Unseal {
        Unseal::Passphrase(Secret::new(text))
    }

    #[test]
    fn a_file_is_encrypted_tried_and_decrypted_with_its_mark() {
        let room = tempfile::tempdir().expect("a folder");
        let at = |name: &str| room.path().join(name);
        fs::write(at("a"), "text").expect("a file");
        let seals = AgeSeals::new(Marks::default());
        let read = RefCell::new(0);
        let step = &mut |bytes| {
            *read.borrow_mut() += bytes;
            true
        };
        let with = Seal::Passphrase(Secret::new("abc"));
        assert_eq!(check_keys(&with), DONE);
        assert_eq!(seals.seal(&at("a"), &at("a.age"), &with, step), Ok(()));
        assert_eq!(*read.borrow(), 4);
        assert_eq!(ask_key(&at("a.age")), Finding::Asks(KeyKind::Passphrase));
        let wrong = Finding::Refused("Wrong passphrase. Try again.".into());
        assert_eq!(try_key(&at("a.age"), &phrase("abd")), wrong);
        assert_eq!(try_key(&at("a.age"), &phrase("abc")), DONE);
        let step = &mut |_| true;
        let failed = seals.unseal(&at("a.age"), &at("b"), &phrase("abd"), step);
        assert!(failed.is_err() && !at("b").exists());
        assert!(seals.marks.0.lock().expect("no panic").is_empty());
        let done = seals.unseal(&at("a.age"), &at("b"), &phrase("abc"), step);
        assert_eq!(done, Ok(()));
        assert_eq!(fs::read_to_string(at("b")).expect("a file"), "text");
        assert_eq!(*seals.marks.0.lock().expect("no panic"), [at("b")]);
    }

    #[test]
    fn a_file_for_a_key_opens_with_that_key_alone() {
        let room = tempfile::tempdir().expect("a folder");
        let at = |name: &str| room.path().join(name);
        fs::write(at("a"), "text").expect("a file");
        let [right, wrong] = [(); 2].map(|()| Identity::generate());
        for (name, key) in [("right", &right), ("wrong", &wrong)] {
            fs::write(at(name), key.to_string().expose_secret()).expect("a file");
        }
        let keys = |text: &str| Seal::Keys {
            text: text.into(),
            folder: room.path().into(),
        };
        assert!(matches!(check_keys(&keys("age1x")), Finding::Refused(_)));
        let seals = AgeSeals::new(Marks::default());
        let public = right.to_public().to_string();
        let done = seals.seal(&at("a"), &at("a.age"), &keys(&public), &mut |_| true);
        assert_eq!(done, Ok(()));
        assert_eq!(ask_key(&at("a.age")), Finding::Asks(KeyKind::KeyFile));
        let tried = |path: &str| {
            let with = Unseal::KeyFile {
                path: path.into(),
                folder: room.path().into(),
            };
            try_key(&at("a.age"), &with)
        };
        assert_eq!(tried("right"), DONE);
        let wrong = Finding::Refused("This key does not open the file.".into());
        assert_eq!(tried("wrong"), wrong);
        assert!(matches!(tried("a"), Finding::Refused(_)));
    }

    #[test]
    #[allow(deprecated)]
    fn a_key_is_made_and_an_older_one_is_told() {
        let room = tempfile::tempdir().expect("a folder");
        let keys = |text: String| Seal::Keys {
            text,
            folder: room.path().into(),
        };
        let [private, public] = ["age-key.txt", "age-key.pub"].map(|name| room.path().join(name));
        let made = Finding::Key {
            private: private.clone(),
            public: public.clone(),
        };
        assert_eq!(make_key(room.path()), made);
        assert!(private.is_file());
        assert_eq!(check_keys(&keys(public.display().to_string())), DONE);
        let older = age::x25519::Identity::generate().to_public();
        assert_eq!(check_keys(&keys(older.to_string())), Finding::OlderKeys);
        let refused = make_key(&room.path().join("gone"));
        assert!(
            matches!(refused, Finding::Refused(why) if why.starts_with("The key cannot be made: "))
        );
    }

    #[test]
    fn what_cannot_be_decrypted_says_why() {
        let room = tempfile::tempdir().expect("a folder");
        let file = room.path().join("a.age");
        let says = |finding| match finding {
            Finding::Failed(why) => why,
            finding => panic!("{finding:?}"),
        };
        let gone = says(ask_key(&file));
        assert!(gone.starts_with("The file cannot be decrypted: "), "{gone}");
        fs::write(&file, "text").expect("a file");
        assert_ne!(says(ask_key(&file)), gone);
        assert_eq!(says(try_key(&file, &phrase("abc"))), says(ask_key(&file)));
    }
}
