use std::path::PathBuf;

use organza::{EditCommand, Motion, NodeId, PointerButton, Role};
use oryn_ui::{Finding, Job, KeyKind, Mode, Seal, Selected, Unseal, Work};

use crate::sizes::slashes;
use crate::stage::{COMMAND, Stage};

const DONE: Finding = Finding::Done { left_out: 0 };

fn stage(selected: &[&str]) -> Stage {
    let mut stage = Stage::new(Mode::List);
    let more = ["one.txt.age", "two.age"].map(String::from);
    stage.change("/home", |names| names.extend(more));
    for (at, name) in selected.iter().enumerate() {
        match at {
            0 => stage.click(name),
            _ => stage.click_with(name, COMMAND),
        }
    }
    stage
}

fn menu(stage: &mut Stage, name: &str, choice: &str) {
    let pos = stage.middle(name);
    stage.press_with(PointerButton::Secondary, pos);
    let item = stage.node(Role::MenuItem, choice).expect(choice);
    stage.click_at(item.bounds.center());
    stage.frame();
}

fn field(stage: &Stage, label: &str) -> NodeId {
    let tree = stage.ui.access_tree().into_iter();
    let mut fields = tree
        .filter(|n| n.label == label && [Role::TextField, Role::PasswordField].contains(&n.role));
    fields.next().expect(label).id
}

fn write(stage: &mut Stage, label: &str, text: &str) {
    let node = field(stage, label);
    stage.ui.focus(node);
    stage.type_text(text);
    stage.frame();
}

fn names(files: &Selected) -> Vec<&str> {
    files.names.iter().map(String::as_str).collect()
}

fn encrypting() -> Stage {
    let mut stage = stage(&["b.txt", "Photos"]);
    menu(&mut stage, "b.txt", "Encrypt…");
    assert!(stage.is_asked() && stage.says("Encrypt 2 items"));
    stage
}

fn decrypting(asks: KeyKind) -> Stage {
    let mut stage = stage(&["one.txt.age"]);
    stage.key("enter");
    let job = stage.work_for();
    assert!(matches!(&job.job, Job::AskKey(file) if slashes(file) == "/home/one.txt.age"));
    stage.bring(&job, [Finding::Asks(asks)]);
    stage
}

fn chosen(stage: &mut Stage, title: &str) -> u32 {
    stage.press_named("Choose…");
    match stage.window.next_work() {
        Some(Work::ChooseFile {
            ticket,
            title: said,
            start,
        }) => {
            assert_eq!((&*said, &*start), (title, "/home"));
            ticket
        }
        other => panic!("{other:?}"),
    }
}

fn answer(stage: &mut Stage, ticket: u32, found: Result<&str, &str>) {
    let found = found.map(|path| PathBuf::from(path).into());
    let found = found.map_err(String::from);
    stage.window.found(&mut stage.ui, ticket, found);
    stage.settle();
}

#[test]
fn files_are_encrypted_when_the_passphrase_was_typed_twice() {
    let mut stage = encrypting();
    let first = field(&stage, "Passphrase");
    assert_eq!(stage.ui.focused(), Some(first));
    stage.key("enter");
    stage.type_text("abc");
    stage.key("enter");
    assert!(stage.is_asked() && stage.window.next_work().is_none());
    let again = field(&stage, "The same passphrase again");
    assert_eq!(stage.ui.focused(), Some(again));
    let differ = "The two are not the same.";
    stage.type_text("ab");
    stage.frame();
    assert!(!stage.says(differ), "it is right so far");
    stage.key("enter");
    stage.frame();
    assert!(stage.says(differ) && stage.window.next_work().is_none());
    stage.type_text("d");
    stage.frame();
    assert!(stage.says(differ));
    stage.ui.edit(EditCommand::Delete(Motion::Left));
    stage.frame();
    assert!(!stage.says(differ));
    stage.press_named("Encrypt");
    assert!(stage.window.next_work().is_none());
    stage.ui.focus(again);
    stage.type_text("c");
    stage.frame();
    assert!(!stage.says(differ));
    stage.key("enter");
    let Some(Work::Encrypt { files, with }) = stage.window.next_work() else {
        panic!("nothing is encrypted");
    };
    assert_eq!(
        (names(&files), files.folder.here()),
        (vec!["Photos", "b.txt"], Some("/home"))
    );
    assert!(matches!(&with, Seal::Passphrase(secret) if secret.text() == "abc"));
    assert!(!format!("{with:?}").contains("abc"));
    assert!(!stage.is_asked());
}

#[test]
fn the_passphrase_is_hidden_until_the_user_wants_to_see_it() {
    let mut stage = encrypting();
    write(&mut stage, "Passphrase", "abc");
    assert!(!stage.says("abc"));
    let show = |stage: &mut Stage| {
        let tick = stage.node(Role::CheckBox, "Show the passphrase");
        stage.click_at(tick.expect("a tick").bounds.center());
        stage.frame();
    };
    show(&mut stage);
    assert!(stage.says("abc"));
    show(&mut stage);
    assert!(!stage.says("abc"));
}

#[test]
fn public_keys_are_looked_at_before_anything_is_encrypted() {
    let mut stage = encrypting();
    stage.press_named("Public keys");
    let keys = field(&stage, "Public keys");
    assert_eq!(stage.ui.focused(), Some(keys));
    stage.key("enter");
    assert!(stage.window.next_job().is_none());
    stage.type_text("age1x");
    stage.key("enter");
    let job = stage.work_for();
    let right = Seal::Keys {
        text: "age1x".into(),
        folder: "/home".into(),
    };
    assert_eq!(job.job, Job::CheckKeys(right));
    assert!(stage.says("Checking"));
    stage.key("enter");
    assert!(stage.window.next_job().is_none(), "it checks already");
    stage.bring(&job, [Finding::Refused("This is no key".into()), DONE]);
    assert!(stage.is_asked() && stage.says("This is no key"));
    let ticket = chosen(&mut stage, "A file with public keys");
    answer(&mut stage, ticket, Err(""));
    let ticket = chosen(&mut stage, "A file with public keys");
    answer(&mut stage, ticket, Ok("/keys/me.pub"));
    assert!(!stage.says("This is no key"));
    stage.key("enter");
    let job = stage.work_for();
    stage.bring(&job, [DONE]);
    let Some(Work::Encrypt { with, .. }) = stage.window.next_work() else {
        panic!("nothing is encrypted");
    };
    assert!(matches!(with, Seal::Keys { text, .. } if text == "age1x, /keys/me.pub"));
}

#[test]
fn older_keys_are_used_only_after_a_warning() {
    let mut stage = encrypting();
    stage.press_named("Public keys");
    stage.type_text("age1x");
    stage.key("enter");
    let job = stage.work_for();
    stage.bring(&job, [Finding::OlderKeys]);
    let warns = |stage: &Stage| stage.node(Role::Button, "Encrypt anyway").is_some();
    assert!(stage.is_asked() && warns(&stage));
    assert!(stage.window.next_work().is_none());
    stage.type_text("y");
    stage.frame();
    assert!(!warns(&stage), "other keys are looked at anew");
    stage.key("enter");
    let job = stage.work_for();
    stage.bring(&job, [Finding::OlderKeys]);
    stage.press_named("Encrypt anyway");
    let Some(Work::Encrypt { with, .. }) = stage.window.next_work() else {
        panic!("nothing is encrypted");
    };
    assert!(matches!(with, Seal::Keys { text, .. } if text == "age1xy"));
}

fn place_for_key(stage: &mut Stage) -> u32 {
    stage.press_named("New key…");
    match stage.window.next_work() {
        Some(Work::ChooseFolder { ticket, title, .. }) => {
            assert_eq!(title, "Where to keep the new key");
            ticket
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_key_is_made_in_the_chosen_folder_and_used() {
    let mut stage = encrypting();
    stage.press_named("Public keys");
    let ticket = place_for_key(&mut stage);
    answer(&mut stage, ticket, Err(""));
    assert!(stage.window.next_job().is_none());
    let ticket = place_for_key(&mut stage);
    answer(&mut stage, ticket, Ok("/keys"));
    let job = stage.work_for();
    assert_eq!(job.job, Job::MakeKey("/keys".into()));
    stage.key("enter");
    assert!(
        stage.window.next_job().is_none(),
        "the key is not there yet"
    );
    let why = "The key cannot be made: the disk is full";
    stage.bring(&job, [Finding::Refused(why.into())]);
    assert!(stage.is_asked() && stage.says(why));
    let ticket = place_for_key(&mut stage);
    answer(&mut stage, ticket, Ok("/keys"));
    let job = stage.work_for();
    let made = Finding::Key {
        private: "/keys/age-key.txt".into(),
        public: "/keys/age-key.pub".into(),
    };
    stage.bring(&job, [made]);
    assert!(!stage.says(why));
    assert!(stage.says(
        "The private key is in /keys/age-key.txt. Keep it safe and have a copy of it: without it nobody can open the files. Give others only age-key.pub."
    ));
    stage.key("enter");
    let job = stage.work_for();
    assert!(
        matches!(&job.job, Job::CheckKeys(Seal::Keys { text, .. }) if text == "/keys/age-key.pub")
    );
}

#[test]
fn a_key_file_alone_is_put_into_the_empty_field_and_a_change_ends_the_check() {
    let mut stage = encrypting();
    stage.press_named("Public keys");
    let ticket = chosen(&mut stage, "A file with public keys");
    answer(&mut stage, ticket, Ok("/keys/me.pub"));
    stage.key("enter");
    let job = stage.work_for();
    assert!(matches!(&job.job, Job::CheckKeys(Seal::Keys { text, .. }) if text == "/keys/me.pub"));
    stage.press_named("Passphrase");
    stage.bring(&job, [DONE]);
    assert!(stage.is_asked() && stage.window.next_work().is_none());
    assert!(job.stop.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn enter_on_an_encrypted_file_asks_for_its_passphrase() {
    let mut stage = decrypting(KeyKind::Passphrase);
    assert!(stage.says("Decrypt 1 file"));
    stage.key("enter");
    assert!(stage.window.next_job().is_none(), "nothing is typed");
    stage.type_text("abd");
    stage.key("enter");
    let job = stage.work_for();
    assert!(
        matches!(&job.job, Job::TryKey { with: Unseal::Passphrase(secret), .. }
        if secret.text() == "abd")
    );
    assert!(stage.says("Checking"));
    let wrong = "Wrong passphrase. Try again.";
    stage.bring(&job, [Finding::Refused(wrong.into())]);
    assert!(stage.is_asked() && stage.says(wrong));
    stage.type_text("abc");
    stage.frame();
    assert!(!stage.says(wrong));
    stage.key("enter");
    let job = stage.work_for();
    stage.bring(&job, [DONE]);
    let Some(Work::Decrypt { files, with }) = stage.window.next_work() else {
        panic!("nothing is decrypted");
    };
    assert_eq!(names(&files), ["one.txt.age"]);
    assert!(matches!(with, Unseal::Passphrase(secret) if secret.text() == "abc"));
    assert!(!stage.is_asked());
}

#[test]
fn a_file_for_a_key_asks_for_the_private_key() {
    let mut stage = decrypting(KeyKind::KeyFile);
    let ticket = chosen(&mut stage, "A file with a private key");
    answer(&mut stage, ticket, Err(""));
    let ticket = chosen(&mut stage, "A file with a private key");
    answer(&mut stage, ticket, Ok("/keys/me"));
    stage.key("enter");
    let job = stage.work_for();
    stage.type_text("2");
    stage.frame();
    stage.bring(&job, [DONE]);
    assert!(stage.is_asked(), "another key was not looked at yet");
    stage.key("enter");
    let job = stage.work_for();
    stage.bring(&job, [DONE]);
    let Some(Work::Decrypt { with, .. }) = stage.window.next_work() else {
        panic!("nothing is decrypted");
    };
    let right = Unseal::KeyFile {
        path: "/keys/me2".into(),
        folder: "/home".into(),
    };
    assert_eq!(with, right);
}

#[test]
fn a_file_that_is_not_encrypted_is_refused_before_anything_is_typed() {
    let mut stage = stage(&["one.txt.age", "two.age"]);
    menu(&mut stage, "two.age", "Decrypt…");
    assert!(stage.says("Decrypt 2 files"));
    let job = stage.work_for();
    let why = "The file cannot be decrypted: it is damaged";
    stage.bring(&job, [Finding::Failed(why.into())]);
    assert!(stage.says(why));
    stage.type_text("abc");
    stage.key("enter");
    assert!(stage.window.next_job().is_none() && stage.says(why));
    stage.key("escape");
    assert!(!stage.is_asked());
}

#[test]
fn the_menu_offers_what_fits_the_files() {
    let mut stage = stage(&["one.txt.age", "b.txt"]);
    let pos = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, pos);
    assert!(stage.node(Role::MenuItem, "Encrypt…").is_some());
    assert!(stage.node(Role::MenuItem, "Decrypt…").is_none());
}

#[test]
fn a_new_passphrase_ends_the_check_and_can_be_shown() {
    let mut stage = decrypting(KeyKind::Passphrase);
    stage.type_text("abc");
    stage.key("enter");
    let job = stage.work_for();
    let tick = stage.node(Role::CheckBox, "Show the passphrase");
    stage.click_at(tick.expect("a tick").bounds.center());
    stage.frame();
    assert!(stage.says("abc"));
    write(&mut stage, "Passphrase", "d");
    stage.bring(&job, [DONE]);
    assert!(stage.is_asked() && stage.window.next_work().is_none());
}
