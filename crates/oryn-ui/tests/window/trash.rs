use organza::Role;
use oryn_ui::{
    Finding, Job, JobRequest, Mode, PlaceGroup, PlaceKind, SidebarPlace, Stamp, Thrown, Work,
};

use crate::stage::Stage;

fn thrown(name: &str, place: Option<&str>) -> Thrown {
    Thrown {
        path: format!("/trash/{name}").into(),
        name: name.into(),
        place: place.map(Into::into),
        gone: 1_000_000,
        folder: !name.contains('.'),
        size: 2000,
        inside: Some(3),
        stamp: Stamp::default(),
    }
}

fn can() -> &'static str {
    match cfg!(windows) {
        true => "Recycle Bin",
        false => "Trash",
    }
}

impl Stage {
    fn open_trash(&mut self) -> JobRequest {
        self.window.set_places(
            &mut self.ui,
            vec![PlaceGroup {
                title: String::new(),
                places: vec![SidebarPlace {
                    kind: PlaceKind::Trash,
                    label: can().into(),
                    path: oryn_ui::Location::default(),
                    note: String::new(),
                    room: None,
                    pinned: false,
                }],
            }],
        );
        self.frame();
        self.press_start(can());
        let job = self.window.next_job().expect("something to do");
        assert_eq!(job.job, Job::ListTrash);
        job
    }

    fn press_start(&mut self, start: &str) {
        let tree = self.ui.access_tree().into_iter();
        let found = tree.filter(|n| {
            matches!(n.role, Role::Button | Role::CheckBox) && n.label.starts_with(start)
        });
        let button = found.min_by_key(|n| n.label.len());
        let button = button.unwrap_or_else(|| panic!("no {start}"));
        self.click_at(button.bounds.center());
        self.frame();
        self.frame();
    }

    fn told(&mut self, items: Vec<Thrown>, whole: bool) {
        let job = self.open_trash();
        for finding in [
            Finding::Trash { items, whole },
            Finding::Done { left_out: 0 },
        ] {
            self.window.finding(&mut self.ui, job.ticket, finding);
        }
        self.frame();
        self.frame();
    }

    fn has(&self, words: &str) -> bool {
        let mut tree = self.ui.access_tree().into_iter();
        tree.any(|n| n.label.contains(words))
    }
}

fn three() -> Vec<Thrown> {
    vec![
        thrown("a.txt", Some("/home/Work/a.txt")),
        thrown("Plans", Some("/home/Plans")),
        thrown("lost.txt", None),
    ]
}

fn names(items: &[Thrown]) -> Vec<&str> {
    items.iter().map(|item| &item.name[..]).collect()
}

#[test]
fn ticked_files_go_back_and_those_from_nowhere_stay() {
    let mut stage = Stage::new(Mode::List);
    stage.told(three(), true);
    assert!(stage.has("3 items, the files take"));
    assert!(stage.has("/home/Work") && stage.has("Unknown place"));
    assert!(!stage.has("does not let Oryn see") && !stage.has("Full Disk Access"));

    stage.press_start("lost.txt");
    stage.press_start("Restore");
    assert_eq!(stage.window.next_work(), None);
    assert!(stage.has("1 item stays here"));

    stage.press_start("Tick all");
    stage.press_start("Restore 2 items");
    let Some(Work::Restore(items)) = stage.window.next_work() else {
        panic!("nothing goes back");
    };
    assert_eq!(names(&items), ["a.txt", "Plans"]);
}

#[test]
fn deleting_for_good_and_emptying_ask_first() {
    let mut stage = Stage::new(Mode::List);
    stage.told(three(), false);
    assert!(stage.has("does not let Oryn see") || stage.has("Full Disk Access"));

    stage.press_start("Plans");
    stage.press_start("Delete permanently");
    assert!(stage.has("Delete 1 item permanently? Nothing brings it back"));
    assert_eq!(stage.window.next_work(), None);
    stage.press_start("Cancel");
    assert!(stage.has("Restore 1 item"));

    stage.press_start("Empty the");
    stage.press_start("a.txt");
    assert!(stage.has("Delete 3 items permanently? Nothing brings them back"));
    stage.press_start("Cancel");
    stage.press_start("Delete permanently");
    stage.press_start("Delete");
    let Some(Work::Purge(items)) = stage.window.next_work() else {
        panic!("nothing is deleted");
    };
    assert_eq!(names(&items), ["Plans"]);

    stage.told(three(), true);
    stage.press_start("Empty the");
    stage.key("enter");
    let Some(Work::Purge(items)) = stage.window.next_work() else {
        panic!("nothing is deleted");
    };
    assert_eq!(items.len(), 3);
}

#[test]
fn an_empty_trash_and_one_that_cannot_be_read_say_so() {
    let mut stage = Stage::new(Mode::List);
    stage.told(Vec::new(), true);
    assert!(stage.has("Nothing is here") && !stage.has("Empty the"));
    stage.press_start("Close");
    assert_eq!(stage.window.next_work(), None);

    let job = stage.open_trash();
    let why = Finding::Failed("the disk is gone".into());
    stage.window.finding(&mut stage.ui, job.ticket, why);
    stage.frame();
    assert!(stage.has("the disk is gone"));
}
