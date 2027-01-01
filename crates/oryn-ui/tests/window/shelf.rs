use std::path::PathBuf;

use organza::Role;
use oryn_ui::{Finding, Job, Mode, Outcome, Place, Went, Work};

use crate::search::{results, select, works};
use crate::stage::Stage;

const COPIES: &str = "Copy here";
const MOVES: &str = "Move here";
const CLEARS: &str = "Clear the shelf";

impl Stage {
    fn shelve(&mut self, name: &str) {
        self.click(name);
        self.send_key("cmd-p");
        self.type_text("add to the shelf");
        self.key("enter");
        self.settle();
    }

    fn open_shelf(&mut self, there: &[(&str, Option<bool>)]) {
        self.send_key("cmd-shift-e");
        self.frame();
        self.find_shelved(there);
    }

    fn find_shelved(&mut self, there: &[(&str, Option<bool>)]) {
        let job = self.window.next_job().expect("something to do");
        let Job::LookFor(files) = job.job else {
            panic!("{:?}", job.job);
        };
        let found = there.iter().map(|(path, there)| (path.into(), *there));
        let found: Vec<(PathBuf, Option<bool>)> = found.collect();
        assert!(files.iter().eq(found.iter().map(|(path, _)| path)));
        for finding in [Finding::LookedFor(found), Finding::Done { left_out: 0 }] {
            self.window.finding(&mut self.ui, job.ticket, finding);
        }
        self.frame();
        self.frame();
        works(self);
    }

    fn press_item(&mut self, name: &str) {
        let at = self.button(name).bounds.center();
        self.click_at(at);
    }

    fn in_sidebar(&self) -> bool {
        self.node(Role::Button, "Shelf").is_some()
    }

    fn can(&self, button: &str) -> bool {
        self.button(button).can_press
    }
}

fn filled() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.shelve("Photos");
    stage.shelve("b.txt");
    stage
}

fn put(files: &[&str], moves: bool) -> Vec<Work> {
    vec![Work::Put {
        files: files.iter().map(PathBuf::from).collect(),
        to: Place::At("/many".into()),
        moves,
    }]
}

#[test]
fn files_gather_on_the_shelf_and_the_sidebar_shows_it() {
    let mut stage = Stage::new(Mode::List);
    assert!(!stage.in_sidebar());
    stage.shelve("Photos");
    assert!(stage.in_sidebar());
    assert!(stage.has_text("1 item is on the shelf now"));
    stage.shelve("Photos");
    assert!(stage.has_text("They are on the shelf already"));
    stage.shelve("b.txt");
    assert!(stage.has_text("2 items are on the shelf now"));
}

#[test]
fn what_is_there_goes_to_the_open_folder_and_the_rest_is_marked() {
    for moves in [false, true] {
        let mut stage = filled();
        stage.window.visit("/many");
        stage.settle();
        stage.open_shelf(&[("/home/Photos", Some(true)), ("/home/b.txt", None)]);
        assert!(stage.has_text("They go to “many”"));
        assert_eq!(stage.button("b.txt").help, "No longer in /home");
        stage.click(if moves { MOVES } else { COPIES });
        assert_eq!(works(&mut stage), put(&["/home/Photos"], moves));
        assert!(stage.node(Role::Button, CLEARS).is_none());
    }
}

#[test]
fn moved_files_leave_the_shelf_once_they_went() {
    let mut stage = Stage::new(Mode::List);
    stage.shelve("Photos");
    stage.window.visit("/many");
    stage.settle();
    stage.open_shelf(&[("/home/Photos", Some(true))]);
    stage.click(MOVES);
    works(&mut stage);
    assert!(stage.in_sidebar());
    let went = Went {
        from: "/home/Photos".into(),
        to: "/many/Photos".into(),
        thrown: false,
    };
    let outcome = Outcome {
        went: vec![went],
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    assert!(!stage.in_sidebar());
}

#[test]
fn a_file_is_opened_shown_or_taken_off() {
    let there = [("/home/Photos", Some(true)), ("/home/b.txt", Some(false))];
    let mut stage = filled();
    stage.open_shelf(&there);
    stage.click("Show b.txt in its folder");
    stage.settle();
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.open_shelf(&there);
    stage.press_item("b.txt");
    let opened = works(&mut stage);
    assert!(matches!(&opened[..], [Work::Open(files)] if files.names == ["b.txt"]));
    stage.open_shelf(&there);
    stage.click("Take b.txt off the shelf");
    stage.frame();
    assert!(stage.has_text("1 item"));
    stage.press_item("Photos");
    stage.settle();
    assert_eq!(stage.window.folders().next(), Some("/home/Photos"));
}

#[test]
fn an_empty_shelf_takes_nothing_anywhere() {
    let mut stage = filled();
    stage.open_shelf(&[("/home/Photos", Some(true)), ("/home/b.txt", Some(false))]);
    stage.click(CLEARS);
    stage.frame();
    assert!(stage.has_text("Nothing is here"));
    assert!(![COPIES, MOVES, CLEARS].iter().any(|b| stage.can(b)));
    stage.key("enter");
    assert_eq!(works(&mut stage), []);
    stage.click("Close");
    stage.settle();
    assert!(!stage.in_sidebar());
}

#[test]
fn results_go_on_the_shelf_but_take_nothing_from_it() {
    let mut stage = results(Mode::List);
    select(&mut stage, "a.jpg", "home/Work");
    stage.send_key("cmd-p");
    stage.type_text("add to the shelf");
    stage.key("enter");
    stage.settle();
    stage.open_shelf(&[("/home/Work/a.jpg", Some(false))]);
    assert!(stage.has_text("Open a folder first, to put them there"));
    assert!(!stage.can(COPIES) && !stage.can(MOVES));
}

#[test]
fn files_that_move_while_the_shelf_is_open_are_brought_from_their_new_place() {
    let mut stage = Stage::new(Mode::List);
    stage.shelve("b.txt");
    stage.window.visit("/many");
    stage.settle();
    stage.open_shelf(&[("/home/b.txt", Some(false))]);
    stage.window.worked(&mut stage.ui, Outcome::default());
    assert!(stage.window.next_job().is_none());
    let went = Went {
        from: "/home/b.txt".into(),
        to: "/home/Work/b.txt".into(),
        thrown: false,
    };
    let outcome = Outcome {
        went: vec![went],
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.frame();
    assert!(!stage.can(COPIES));
    stage.find_shelved(&[("/home/Work/b.txt", Some(false))]);
    stage.click(COPIES);
    assert_eq!(works(&mut stage), put(&["/home/Work/b.txt"], false));
}
