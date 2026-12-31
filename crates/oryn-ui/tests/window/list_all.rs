use oryn_ui::{Mode, Search, Work};

use crate::search::{begin, bring, end, hit, panel, tabs, text};
use crate::stage::Stage;

const WORDS: &str = "Show the files of all folders below";

fn list(stage: &mut Stage) -> (u32, Search) {
    stage.send_key("cmd-p");
    stage.type_text("files of all folders");
    stage.key("enter");
    stage.settle();
    let mut works = std::iter::from_fn(|| stage.window.next_work());
    let asked = works.find_map(|work| match work {
        Work::Search { ticket, search } => Some((ticket, search)),
        _ => None,
    });
    asked.expect("it asks for the files")
}

fn listed(stage: &mut Stage) -> u32 {
    let (ticket, _) = list(stage);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    ticket
}

#[test]
fn the_files_of_all_folders_come_into_a_tab_with_their_folders() {
    let mut stage = Stage::new(Mode::List);
    let (ticket, search) = list(&mut stage);
    let wanted = Search {
        folder: "/home".into(),
        all: true,
        ..Search::default()
    };
    assert_eq!(search, wanted);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert_eq!(tabs(&stage), ["home", "All files in home"]);
    let hits = vec![
        hit("/home/Work", "b.txt", 1),
        hit("/home/Photos", "a.jpg", 2),
    ];
    bring(&mut stage, ticket, hits);
    end(&mut stage, ticket, true, 0);
    assert_eq!(stage.tiles(), ["a.jpg", "b.txt"]);
    let all = "Too many to show them all. 2 items";
    assert!(stage.has_text(all));
}

#[test]
fn a_folder_without_files_says_so() {
    let mut stage = Stage::new(Mode::List);
    let ticket = listed(&mut stage);
    end(&mut stage, ticket, false, 0);
    assert!(stage.has_text("There are no files here"));
}

#[test]
fn it_can_be_stopped() {
    let mut stage = Stage::new(Mode::List);
    let ticket = listed(&mut stage);
    assert_eq!(stage.window.searching(), Some(ticket));
    stage.click("Stop search");
    assert_eq!(stage.window.searching(), None);
}

#[test]
fn a_search_from_it_begins_empty_in_the_same_folder() {
    let mut stage = Stage::new(Mode::List);
    let ticket = listed(&mut stage);
    end(&mut stage, ticket, false, 0);
    stage.send_key("cmd-shift-f");
    stage.settle();
    assert!(panel(&stage).is_some());
    assert_eq!(text(&stage, "Name"), "");
    stage.key("enter");
    stage.settle();
    assert!(panel(&stage).is_some(), "there is nothing to search for");
}

#[test]
fn it_is_not_kept_as_a_search_and_not_offered_in_results() {
    let mut stage = Stage::new(Mode::List);
    let offers = |stage: &mut Stage, words: &str| {
        stage.send_key("cmd-p");
        stage.type_text(words);
        stage.settle();
        let there = stage.has_text(words);
        stage.key("escape");
        stage.settle();
        while stage.window.next_work().is_some() {}
        there
    };
    assert!(offers(&mut stage, WORDS));
    let ticket = listed(&mut stage);
    end(&mut stage, ticket, false, 0);
    assert!(!offers(&mut stage, WORDS));
    assert!(!offers(&mut stage, "Save the search…"));
    let ticket = begin(&mut stage, "x");
    end(&mut stage, ticket, false, 0);
    assert!(offers(&mut stage, "Save the search…"));
}
