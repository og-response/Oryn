use std::path::PathBuf;
use std::sync::atomic::Ordering;

use organza::{EditCommand, Point, PointerButton, Role};
use oryn_ui::{
    Checked, Finding, Job, JobRequest, Mode, Spares, Stamp, Sum, SumKind, Twin, Verdict, Work,
};

use crate::stage::{COMMAND, SHIFT, Stage};

const KEY: organza::KeyModifiers = organza::KeyModifiers {
    shift: true,
    ..COMMAND
};

impl Stage {
    fn job(&mut self) -> JobRequest {
        self.window.next_job().expect("something to do")
    }

    fn sums_of(&mut self, names: &[&str]) -> JobRequest {
        self.click(names[0]);
        for name in &names[1..] {
            self.click_with(name, COMMAND);
        }
        self.key_with("k", KEY);
        self.job()
    }

    fn tell(&mut self, job: &JobRequest, findings: impl IntoIterator<Item = Finding>) {
        for finding in findings {
            self.window.finding(&mut self.ui, job.ticket, finding);
        }
        self.frame();
        self.frame();
    }

    fn end(&mut self, job: &JobRequest, findings: impl IntoIterator<Item = Finding>) {
        self.tell(job, findings);
        self.tell(job, [Finding::Done { left_out: 0 }]);
    }

    fn compare(&mut self, text: &str) {
        let field = self.node(Role::TextField, "Compare with").expect("a field");
        self.click_at(field.bounds.center());
        self.ui.edit(EditCommand::SelectAll);
        self.type_text(text);
        self.frame();
    }

    fn dialog_words(&self) -> Option<String> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.role == Role::Dialog).map(|n| n.label)
    }

    fn tick_boxes(&self) -> Vec<(String, bool, Point)> {
        let tree = self.ui.access_tree().into_iter();
        let boxes = tree.filter(|n| n.role == Role::CheckBox);
        let boxes = boxes.map(|n| {
            let on = n.value == organza::AccessValue::Toggled(true);
            (n.label, on, n.bounds.center())
        });
        boxes.collect()
    }

    fn ticked(&self) -> Vec<bool> {
        self.tick_boxes().into_iter().map(|(_, on, _)| on).collect()
    }

    fn tick_box(&mut self, index: usize) {
        let at = self.tick_boxes()[index].2;
        self.click_at(at);
        self.frame();
    }

    fn press_button(&mut self, start: &str) {
        let tree = self.ui.access_tree().into_iter();
        let mut buttons = tree.filter(|n| n.role == Role::Button && n.label.starts_with(start));
        let button = buttons.next().unwrap_or_else(|| panic!("no {start}"));
        self.click_at(button.bounds.center());
        self.frame();
    }

    fn press_on(&mut self, label: &str) {
        let tree = self.ui.access_tree().into_iter();
        let mut found = tree.filter(|n| n.label == label && !passive(n.role));
        let button = found.next().unwrap_or_else(|| panic!("no {label}"));
        self.click_at(button.bounds.center());
        self.frame();
    }

    fn look_for(&mut self, what: &str) -> JobRequest {
        self.press_with(PointerButton::Secondary, organza::point(700., 600.));
        let tree = self.ui.access_tree().into_iter();
        let mut items = tree.filter(|n| n.role == Role::MenuItem && n.label.starts_with(what));
        let at = items.next().expect("in the menu").bounds.center();
        self.click_at(at);
        self.job()
    }
}

fn passive(role: Role) -> bool {
    matches!(role, Role::Text | Role::Group)
}

fn sum(name: &str, kind: SumKind, value: &str) -> Sum {
    Sum {
        name: name.into(),
        kind,
        value: Ok(value.into()),
    }
}

fn twin(path: &str, modified: i128) -> Twin {
    Twin {
        path: path.into(),
        stamp: Stamp {
            id: (1, modified as u64),
            size: 2000,
            modified: modified * 1_000_000_000,
            changed: 0,
        },
    }
}

fn two_groups() -> Finding {
    Finding::Copies(vec![
        vec![
            twin("/home/new", 30),
            twin("/home/in/old", 10),
            twin("/home/in/mid", 20),
        ],
        vec![twin("/home/x", 5), twin("/home/y", 5)],
    ])
}

fn spares(stage: &mut Stage) -> Vec<(Vec<PathBuf>, usize)> {
    let Some(Work::TrashSpares(spares)) = stage.window.next_work() else {
        panic!("nothing goes to the Trash");
    };
    let told = spares.iter().map(|spares| {
        let stays = match spares {
            Spares::Copies { stays, .. } => stays.len(),
            Spares::Empty(_) => 0,
        };
        (spares.paths(), stays)
    });
    told.collect()
}

#[test]
fn a_file_shows_its_safe_checksums_and_a_pasted_one_is_compared() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.sums_of(&["b.txt"]);
    let files = vec![PathBuf::from("/home/b.txt")];
    let kinds = SumKind::SAFE.to_vec();
    assert_eq!(job.job, Job::Sum { files, kinds });
    let words = stage.dialog_words();
    assert!(words.is_some_and(|words| words.contains("b.txt")));
    assert!(stage.has_text("Reading"));
    stage.tell(&job, [Finding::Read { done: 1, whole: 2 }]);
    assert!(stage.has_text("Reading, 50%"));
    stage.compare(" ABCD ");
    assert!(stage.has_text("Not the same so far"));
    let sums = SumKind::SAFE.map(|kind| sum("b.txt", kind, &format!("{:?}", kind).to_lowercase()));
    let mut sums = sums.to_vec();
    sums[2].value = Ok("abcd".into());
    stage.end(&job, [Finding::Sums(sums)]);
    assert!(stage.has_text("The same as BLAKE3") && stage.has_text("sha512"));
    stage.compare("other");
    assert!(stage.has_text("None of these is the same"));
    stage.press_button("Copy the checksum of SHA-512");
    assert!(stage.has_text("Copied"));
    stage.compare("");
    stage.ui.edit(EditCommand::Paste);
    stage.settle();
    stage.frame();
    assert!(stage.has_text("The same as SHA-512"));
    stage.key("enter");
    assert!(stage.dialog_words().is_some(), "the key is for the field");
    stage.press_on("Close");
    assert_eq!(stage.dialog_words(), None);
    assert!(job.stop.load(Ordering::Relaxed));
}

#[test]
fn checksums_that_are_not_secure_are_made_only_when_asked_for() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.sums_of(&["b.txt"]);
    let sums = SumKind::SAFE.map(|kind| sum("b.txt", kind, "aa"));
    stage.end(&job, [Finding::Sums(sums.to_vec())]);
    assert!(!stage.has_text("MD5"));
    let weak = "SHA-1 and MD5, which are not secure";
    stage.press_on(weak);
    let more = stage.job();
    assert!(matches!(&more.job, Job::Sum { kinds, .. } if *kinds == SumKind::WEAK));
    let sums = SumKind::WEAK.map(|kind| sum("b.txt", kind, "bb"));
    stage.end(&more, [Finding::Sums(sums.to_vec())]);
    stage.press_button("Copy the checksum of MD5");
    stage.press_on("MD5");
    assert!(stage.window.next_job().is_none(), "it is there");
    stage.press_on(weak);
    assert!(!stage.has_text("MD5"));
    stage.press_button("Create checksum file");
    let Some(Work::KeepSums { folder, name, sums }) = stage.window.next_work() else {
        panic!("no file is made");
    };
    assert_eq!((folder, &name[..]), ("/home".into(), "b.txt.sha256"));
    assert_eq!(sums, [sum("b.txt", SumKind::Sha256, "aa")]);
    assert_eq!(stage.dialog_words(), None);
}

#[test]
fn many_files_have_one_kind_of_checksum_at_a_time() {
    let mut stage = Stage::new(Mode::List);
    let first = stage.sums_of(&["b.txt", "Photos"]);
    assert!(matches!(&first.job, Job::Sum { kinds, .. } if *kinds == [SumKind::Sha256]));
    stage.tell(
        &first,
        [Finding::Sums(vec![sum("half", SumKind::Sha256, "a")])],
    );
    stage.press_button("Create checksum file");
    assert!(stage.window.next_work().is_none(), "not all are there");
    stage.press_on("SHA-512");
    let second = stage.job();
    assert!(first.stop.load(Ordering::Relaxed));
    let kind = SumKind::Sha512;
    let found = vec![sum("b.txt", kind, "aa"), sum("Photos/a", kind, "bb")];
    stage.end(&first, [Finding::Sums(vec![sum("late", kind, "a")])]);
    assert!(!stage.has_text("late"));
    stage.end(&second, [Finding::Sums(found)]);
    stage.compare("BB");
    assert!(stage.has_text("The same as Photos/a") && !stage.has_text("half"));
    stage.press_button("Create checksum file");
    let work = stage.window.next_work();
    let Some(Work::KeepSums { name, sums, .. }) = work else {
        panic!("{work:?}");
    };
    assert_eq!((&name[..], sums.len()), ("Checksums.sha512", 2));
}

#[test]
fn a_file_without_a_checksum_says_why_and_is_in_no_list() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.sums_of(&["b.txt", "a.jpg"]);
    let bad = Sum {
        value: Err("it is locked".into()),
        ..sum("b.txt", SumKind::Sha256, "")
    };
    let good = sum("a.jpg", SumKind::Sha256, "aa");
    stage.end(&job, [Finding::Sums(vec![good, bad])]);
    assert!(stage.has_text("it is locked"));
    stage.compare("other");
    let words = "Not all could be read, and none of the others is the same";
    assert!(stage.has_text(words));
    stage.press_button("Create checksum file");
    assert!(stage.window.next_work().is_none());
    stage.key("escape");
    let job = stage.sums_of(&["Photos"]);
    stage.end(&job, []);
    assert!(stage.has_text("There are no files in it"));
    stage.press_on("BLAKE3");
    let job = stage.job();
    stage.tell(&job, [Finding::Failed("it is gone".into())]);
    assert!(stage.has_text("it is gone"));
}

#[test]
fn a_checksum_file_is_checked_and_what_is_wrong_comes_first() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| names.push("all.sha256".into()));
    let job = stage.sums_of(&["all.sha256"]);
    assert_eq!(job.job, Job::CheckList("/home/all.sha256".into()));
    stage.tell(&job, [Finding::Read { done: 9, whole: 9 }]);
    assert!(stage.has_text("Reading, 99%"));
    let line = |name: &str, verdict| Checked {
        name: name.into(),
        verdict,
    };
    let lines = vec![
        line("one", Verdict::Right),
        line("two", Verdict::Changed),
        line("three", Verdict::Missing),
        line("four", Verdict::Unread("it is locked".into())),
        line("../five", Verdict::Invalid),
    ];
    stage.end(&job, [Finding::Checked(lines)]);
    let counts = "1 is right, 1 changed, 1 is missing, 2 were not checked";
    assert!(stage.has_text(counts));
    for words in ["Right", "Changed", "Missing", "it is locked"] {
        assert!(stage.has_text(words), "{words}");
    }
    let tree = stage.ui.access_tree();
    let row = |name| {
        let row = tree.iter().find(|n| n.label == name);
        row.expect("a row").bounds.y
    };
    assert!(row("two") < row("one") && row("../five") < row("one"));
    stage.key("enter");
    assert_eq!(stage.dialog_words(), None);
    let job = stage.sums_of(&["all.sha256"]);
    stage.end(&job, [Finding::Checked(vec![line("one", Verdict::Right)])]);
    assert!(stage.has_text("All files are as they are listed"));
    stage.key("escape");
    let job = stage.sums_of(&["all.sha256"]);
    stage.end(&job, []);
    assert!(stage.has_text("There are no checksums in it"));
    stage.key("escape");
    let job = stage.sums_of(&["all.sha256"]);
    stage.tell(&job, [Finding::Failed("it is no list".into())]);
    assert!(stage.has_text("it is no list"));
}

#[test]
fn one_file_of_each_group_always_stays() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("u", KEY);
    let job = stage.job();
    let folder = PathBuf::from("/home");
    let hidden = false;
    assert_eq!(job.job, Job::FindCopies { folder, hidden });
    assert!(stage.has_text("Looking"));
    stage.tell(&job, [Finding::Seen(3)]);
    assert!(stage.has_text("Looking at 3 files"));
    stage.key("enter");
    assert!(stage.dialog_words().is_some(), "it looks still");
    stage.tell(&job, [Finding::Read { done: 1, whole: 4 }]);
    assert!(stage.has_text("Comparing the files, 25%"));
    stage.end(&job, [two_groups()]);
    assert!(stage.has_text("3 same files") && stage.has_text("Tick what you do not need"));
    assert_eq!(stage.ticked(), [false; 5]);
    stage.tick_box(3);
    stage.tick_box(4);
    assert_eq!(stage.ticked(), [false, false, false, true, false]);
    assert!(stage.has_text("One file of each group always stays"));
    stage.tick_box(3);
    stage.tick_box(4);
    assert_eq!(stage.ticked(), [false, false, false, false, true]);
    stage.press_button("Move 1 item to");
    assert_eq!(spares(&mut stage), [(vec!["/home/y".into()], 1)]);
    assert_eq!(stage.dialog_words(), None);
}

#[test]
fn all_but_the_oldest_or_the_newest_file_are_ticked_at_once() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("u", KEY);
    let job = stage.job();
    stage.end(&job, [two_groups()]);
    stage.press_on("All but the oldest");
    assert_eq!(stage.ticked(), [true, false, true, false, true]);
    stage.press_on("None");
    assert_eq!(stage.ticked(), [false; 5]);
    stage.press_on("All but the newest");
    assert_eq!(stage.ticked(), [false, true, true, false, true]);
    stage.key_with("enter", SHIFT);
    stage.press_button("Open");
    let Some(Work::Open(files)) = stage.window.next_work() else {
        panic!("it does not open");
    };
    assert_eq!((files.folder, &files.names[0][..]), ("/home".into(), "new"));
    stage.press_button("Move 3 items to");
    let old = vec!["/home/in/old".into(), "/home/in/mid".into()];
    let right = [(old, 1), (vec!["/home/y".into()], 1)];
    assert_eq!(spares(&mut stage), right);
}

#[test]
fn empty_folders_are_ticked_and_some_can_stay() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.look_for("Find empty folders");
    assert!(matches!(job.job, Job::FindEmpty { .. }));
    stage.tell(&job, [Finding::Seen(1)]);
    assert!(stage.has_text("Looking at 1 folder"));
    let folders = Finding::Empty(vec!["/home/a".into(), "/home/in/b".into()]);
    stage.tell(&job, [folders, Finding::Done { left_out: 2 }]);
    assert!(stage.has_text("2 empty folders. 2 items could not be read"));
    assert_eq!(stage.ticked(), [true, true]);
    stage.tick_box(0);
    stage.press_on("All");
    assert_eq!(stage.ticked(), [true, true]);
    stage.tick_box(0);
    stage.press_button("Move 1 item to");
    assert_eq!(spares(&mut stage), [(vec!["/home/in/b".into()], 0)]);
}

#[test]
fn a_search_for_spares_that_finds_nothing_or_fails_says_so() {
    for (what, words) in [
        ("Find duplicates", "There are no duplicates"),
        ("Find empty folders", "There are no empty folders"),
    ] {
        let mut stage = Stage::new(Mode::List);
        let job = stage.look_for(what);
        stage.end(&job, []);
        assert!(stage.has_text(words));
        stage.key("enter");
        assert_eq!(stage.dialog_words(), None);
        assert!(stage.window.next_work().is_none());
        let job = stage.look_for(what);
        stage.tell(&job, [Finding::Failed("it is gone".into())]);
        assert!(stage.has_text("it is gone"));
        stage.press_on("Close");
        assert_eq!(stage.dialog_words(), None);
        stage
            .window
            .finding(&mut stage.ui, job.ticket, Finding::Seen(1));
    }
}

#[test]
fn nothing_is_looked_for_in_an_archive() {
    let mut stage = Stage::new(Mode::List);
    stage.disk.push(("/home/a.zip", vec!["b.txt".into()]));
    stage.window.visit("/home/a.zip");
    stage.settle();
    stage.key_with("u", KEY);
    assert!(stage.window.next_job().is_none());
    assert_eq!(stage.dialog_words(), None);
    stage.click("b.txt");
    stage.key_with("k", KEY);
    assert!(stage.window.next_job().is_none());
}
