use std::sync::atomic::Ordering;
use std::sync::mpsc::TryRecvError;

use organza::{NodeId, Role};
use oryn_ui::{Finding, Job, Locked, Mode, Packing, Secret, Solver, Solving, Work};

use crate::stage::Stage;

const DONE: Finding = Finding::Done { left_out: 0 };
const DIFFER: &str = "The two are not the same.";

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

fn locking() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |all| {
        *all = ["Films/", "a.txt", "a.zip"].map(String::from).into();
    });
    stage.pick("a.txt", "Compress with password…");
    stage.frame();
    assert!(stage.is_asked() && stage.says("Compress 1 item with a password"));
    stage
}

fn asked(stage: &mut Stage, entry: Option<&str>) -> Solving {
    let (solved, answer) = Solver::new();
    let locked = Locked {
        archive: "/home/a.zip".into(),
        entry: entry.map(String::from),
    };
    stage.window.ask_password(&mut stage.ui, locked, solved);
    stage.settle();
    answer
}

fn show_password(stage: &mut Stage) {
    let tick = stage.node(Role::CheckBox, "Show the password");
    stage.click_at(tick.expect("a tick").bounds.center());
    stage.frame();
}

#[test]
fn a_zip_gets_the_password_that_was_typed_twice() {
    let mut stage = locking();
    assert_eq!(stage.ui.focused(), Some(field(&stage, "Password")));
    stage.key("enter");
    stage.type_text("abc");
    stage.key("enter");
    assert_eq!(
        stage.ui.focused(),
        Some(field(&stage, "The same password again"))
    );
    stage.type_text("ab");
    stage.frame();
    assert!(!stage.says(DIFFER), "it is right so far");
    stage.key("enter");
    stage.frame();
    assert!(stage.says(DIFFER) && stage.window.next_work().is_none());
    assert!(!stage.says("abc"));
    show_password(&mut stage);
    assert!(stage.says("abc"));
    write(&mut stage, "The same password again", "c");
    assert!(!stage.says(DIFFER));
    stage.key("enter");
    let Some(Work::Compress {
        files,
        name,
        packing,
        password,
    }) = stage.window.next_work()
    else {
        panic!("nothing is compressed");
    };
    assert_eq!(
        (&files.names[..], &*name),
        (&["a.txt".into()][..], "a 2.zip")
    );
    assert_eq!(packing, Packing::default());
    assert_eq!(password, Some(Secret::new("abc")));
    assert!(!format!("{password:?}").contains("abc"));
    assert!(!stage.is_asked());
}

#[test]
fn a_zip_with_a_password_needs_a_free_name() {
    let mut stage = locking();
    let name = field(&stage, "Name");
    stage.ui.focus(name);
    stage.ui.set_input_text(name, "a");
    write(&mut stage, "Password", "abc");
    write(&mut stage, "The same password again", "abc");
    stage.key("enter");
    assert!(stage.is_asked() && stage.window.next_work().is_none());
    assert_eq!(stage.ui.focused(), Some(name));
    stage.key("escape");
    assert!(!stage.is_asked() && stage.window.next_work().is_none());
}

#[test]
fn a_password_is_asked_again_until_it_opens_the_archive() {
    let mut stage = Stage::new(Mode::List);
    let answer = asked(&mut stage, None);
    assert!(stage.is_asked() && stage.says("a.zip is locked with a password."));
    stage.key("enter");
    assert!(stage.window.next_job().is_none(), "nothing is typed");
    stage.type_text("abd");
    stage.key("enter");
    let job = stage.work_for();
    let Job::Unlock { locked, password } = &job.job else {
        panic!("{:?}", job.job);
    };
    assert_eq!(locked.entry, None);
    assert_eq!(password.text(), "abd");
    assert!(stage.says("Checking"));
    stage.key("enter");
    assert!(stage.window.next_job().is_none(), "it checks already");
    let wrong = "Wrong password. Try again.";
    stage.bring(&job, [Finding::Refused(wrong.into()), DONE]);
    assert!(stage.is_asked() && stage.says(wrong));
    stage.type_text("abc");
    stage.frame();
    assert!(!stage.says(wrong));
    stage.key("enter");
    let job = stage.work_for();
    assert_eq!(answer.secrets.try_recv(), Err(TryRecvError::Empty));
    stage.bring(&job, [DONE]);
    assert_eq!(answer.secrets.try_recv(), Ok(Secret::new("abc")));
    assert!(!stage.is_asked());
}

#[test]
fn a_password_that_changes_is_not_taken_for_the_one_that_was_checked() {
    let mut stage = Stage::new(Mode::List);
    let answer = asked(&mut stage, Some("b.txt"));
    assert!(stage.says("b.txt in a.zip is locked with another password."));
    stage.type_text("abc");
    show_password(&mut stage);
    assert!(stage.says("abc"));
    write(&mut stage, "Password", "");
    stage.key("enter");
    let job = stage.work_for();
    stage.type_text("d");
    stage.frame();
    assert!(job.stop.load(Ordering::Relaxed));
    stage.bring(&job, [DONE]);
    assert!(stage.is_asked());
    assert_eq!(answer.secrets.try_recv(), Err(TryRecvError::Empty));
    stage.key("escape");
    assert!(!stage.is_asked());
    assert_eq!(answer.secrets.try_recv(), Err(TryRecvError::Disconnected));
}

#[test]
fn the_question_waits_for_another_dialog_and_goes_with_the_window() {
    let mut stage = locking();
    let answer = asked(&mut stage, None);
    assert!(!stage.says("Enter the password"));
    stage.key("escape");
    stage.frame();
    assert!(stage.says("Enter the password"));
    stage.window.ask_no_password();
    assert_eq!(answer.secrets.try_recv(), Err(TryRecvError::Disconnected));
}

#[test]
fn a_question_that_nobody_waits_for_any_more_is_not_shown() {
    let mut stage = locking();
    drop(asked(&mut stage, None));
    stage.key("escape");
    stage.frame();
    assert!(!stage.is_asked() && !stage.says("Enter the password"));
}
