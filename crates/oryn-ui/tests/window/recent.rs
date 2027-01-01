use organza::{AccessValue, Role};
use oryn_ui::{Finding, Job, Location, Mode, PlaceGroup, PlaceKind, SidebarPlace, Used, Work};

use crate::search::{begin, works};
use crate::stage::Stage;

impl Stage {
    fn open_recent(&mut self, files: &[&str], folders: &[&str]) {
        self.send_key("cmd-p");
        self.type_text("recent files");
        self.key("enter");
        self.frame();
        let job = self.window.next_job().expect("something to do");
        assert_eq!(job.job, Job::ListRecent);
        assert!(self.has_text("Looking"));
        let found = Finding::Recent {
            files: files
                .iter()
                .map(|path| Used {
                    path: path.into(),
                    at: 0,
                })
                .collect(),
            folders: folders.iter().map(Into::into).collect(),
        };
        self.window.finding(&mut self.ui, job.ticket, found);
        let done = Finding::Done { left_out: 0 };
        self.window.finding(&mut self.ui, job.ticket, done);
        self.frame();
        self.frame();
    }

    fn is_recent_open(&self) -> bool {
        self.node(Role::Button, "Clear both lists").is_some()
    }

    fn can_clear(&self) -> bool {
        self.button("Clear both lists").can_press
    }
}

fn both() -> Stage {
    let mut stage = Stage::new(Mode::List);
    let files = ["/home/Photos/two.jpg", "/many/file 3.txt"];
    stage.open_recent(&files, &["/home/Photos", "/"]);
    works(&mut stage);
    stage
}

#[test]
fn a_recent_file_opens_from_the_list() {
    let mut stage = both();
    assert!(!stage.has_text("Nothing is here"));
    let button = stage.button("file 3.txt");
    assert!(button.help.ends_with("many"), "{}", button.help);
    stage.click("file 3.txt");
    assert!(!stage.is_recent_open());
    let opened = works(&mut stage);
    let [Work::Open(files)] = &opened[..] else {
        panic!("{opened:?}");
    };
    assert!(
        files
            .folder
            .here()
            .is_some_and(|path| path.ends_with("many"))
    );
    assert_eq!(files.names, ["file 3.txt"]);
}

#[test]
fn a_recent_file_is_shown_in_its_folder() {
    let mut stage = both();
    stage.click("Show two.jpg in its folder");
    stage.settle();
    assert!(!stage.is_recent_open());
    assert_eq!(stage.selected(), ["two.jpg"]);
}

#[test]
fn a_folder_that_is_used_often_opens() {
    let mut stage = both();
    stage.click("Photos");
    stage.settle();
    assert!(!stage.is_recent_open());
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn both_lists_are_cleared() {
    let mut stage = both();
    assert!(stage.can_clear());
    stage.click("Clear both lists");
    stage.frame();
    assert_eq!(works(&mut stage), [Work::ForgetRecent]);
    assert!(stage.has_text("Nothing is here"));
    assert!(!stage.can_clear());
    stage.key("enter");
    stage.frame();
    assert!(!stage.is_recent_open());
}

#[test]
fn lists_that_are_empty_say_so() {
    let mut stage = Stage::new(Mode::List);
    stage.open_recent(&[], &[]);
    assert!(stage.has_text("Nothing is here"));
    assert!(!stage.can_clear());
    stage.key("escape");
    stage.frame();
    assert!(!stage.is_recent_open());
}

#[test]
fn lists_that_cannot_be_read_say_why() {
    let mut stage = Stage::new(Mode::List);
    stage.send_key("cmd-p");
    stage.type_text("recent files");
    stage.key("enter");
    stage.frame();
    let job = stage.window.next_job().expect("something to do");
    let why = Finding::Failed("The disk is gone".into());
    stage.window.finding(&mut stage.ui, job.ticket, why);
    stage.frame();
    assert!(stage.has_text("The disk is gone"));
}

#[test]
fn its_place_is_not_marked_while_results_are_in_front() {
    let mut stage = Stage::new(Mode::List);
    let place = SidebarPlace {
        kind: PlaceKind::Recent,
        label: "Recent".into(),
        path: Location::default(),
        note: String::new(),
        room: None,
        pinned: false,
    };
    let group = PlaceGroup {
        title: String::new(),
        places: vec![place],
    };
    stage.window.set_places(&mut stage.ui, vec![group]);
    stage.settle();
    begin(&mut stage, "x");
    assert_eq!(stage.button("Recent").value, AccessValue::Toggled(false));
}
