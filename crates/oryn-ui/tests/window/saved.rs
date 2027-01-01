use organza::{PointerButton, Role};
use oryn_ui::{
    Crumb, KnownSearch, Mode, PlaceGroup, PlaceKind, SavedSearch, Search, Searched, SidebarPlace,
    Work,
};

use crate::search::{begin, bring, end, fill, hit, open_panel, panel, tabs, text};
use crate::stage::{COMMAND, Stage};

fn pdfs() -> Search {
    Search {
        folder: "/home/Work".into(),
        name: ".pdf".into(),
        modified: "7d".into(),
        ..Search::default()
    }
}

fn known(name: &str, search: Search) -> KnownSearch {
    let crumb = |label: &str, path: &str| Crumb {
        label: label.into(),
        path: path.into(),
    };
    KnownSearch {
        trail: vec![crumb("home", "/home"), crumb("Work", "/home/Work")],
        saved: SavedSearch {
            name: name.into(),
            search,
        },
    }
}

fn answer(stage: &mut Stage, searches: &[(&str, Search)], trouble: Option<&str>) {
    let place = |(name, _): &(&str, Search)| SidebarPlace {
        kind: PlaceKind::Search,
        label: name.to_string(),
        path: format!("search:{name}").into(),
        note: String::new(),
        room: None,
        pinned: false,
    };
    let group = PlaceGroup {
        title: "Saved searches".into(),
        places: searches.iter().map(place).collect(),
    };
    stage.window.set_places(&mut stage.ui, vec![group]);
    let known = searches.iter().map(|(name, s)| known(name, s.clone()));
    let known = known.collect();
    stage.window.set_searches(&mut stage.ui, known, trouble);
    stage.settle();
}

fn with_pdfs() -> Stage {
    let mut stage = Stage::new(Mode::List);
    answer(&mut stage, &[("PDFs", pdfs())], None);
    stage
}

fn run(stage: &mut Stage) -> u32 {
    match stage.window.next_work() {
        Some(Work::Search { ticket, search }) => {
            assert_eq!(search, pdfs());
            ticket
        }
        work => panic!("it does not search: {work:?}"),
    }
}

fn choose(stage: &mut Stage, item: &str) {
    let at = stage.button("PDFs").bounds.center();
    stage.press_with(PointerButton::Secondary, at);
    stage.click_at(
        stage
            .node(Role::MenuItem, item)
            .expect(item)
            .bounds
            .center(),
    );
    stage.settle();
}

fn is_marked(stage: &Stage, name: &str) -> bool {
    stage.button(name).value == organza::AccessValue::Toggled(true)
}

fn put(before: Option<&str>, name: &str, search: Search) -> Option<Work> {
    let search = SavedSearch {
        name: name.into(),
        search,
    };
    let before = before.map(String::from);
    Some(Work::PutSearch { before, search })
}

#[test]
fn a_press_on_a_saved_search_searches_again_in_its_folder() {
    let mut stage = with_pdfs();
    assert!(!is_marked(&stage, "PDFs"));
    stage.click("PDFs");
    let ticket = run(&mut stage);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert!(panel(&stage).is_none());
    assert_eq!(tabs(&stage).len(), 2);
    assert!(is_marked(&stage, "PDFs"));
    bring(&mut stage, ticket, vec![hit("/home/Work/a", "b.pdf", 1)]);
    end(&mut stage, ticket, false, 0);
    assert_eq!(stage.tiles(), ["b.pdf"]);
    stage.key_with("w", COMMAND);
    stage.settle();
    assert!(!is_marked(&stage, "PDFs"));
}

#[test]
fn a_saved_search_that_cannot_be_done_says_why() {
    let mut stage = with_pdfs();
    stage.click("PDFs");
    let ticket = run(&mut stage);
    let why = "Modified: this is no date";
    (stage.window).search_begins(&mut stage.ui, ticket, Err(why.into()));
    stage.settle();
    assert!(stage.has_text(why));
    assert_eq!(tabs(&stage).len(), 1);
    (stage.window).search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert_eq!(tabs(&stage).len(), 1, "it was answered");
    stage.click("PDFs");
    let ticket = run(&mut stage);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    let gone = Some(Searched {
        unread: 1,
        gone: true,
        more: false,
    });
    stage.window.searched(&mut stage.ui, ticket, gone);
    stage.settle();
    assert!(stage.has_text("The folder of this search cannot be opened"));
}

#[test]
fn a_search_is_saved_from_its_dialog_and_then_done() {
    let mut stage = Stage::at(Mode::List, "/home/Work");
    open_panel(&mut stage);
    stage.click("Save…");
    assert!(panel(&stage).is_some(), "there is nothing to save");
    fill(&mut stage, "Name", ".pdf");
    fill(&mut stage, "Modified", "7d");
    stage.click("Save…");
    assert!(panel(&stage).is_none());
    assert_eq!(text(&stage, "Name"), ".pdf, 7d");
    stage.key("escape");
    assert_eq!(text(&stage, "Modified"), "7d", "the way back");
    stage.click("Save…");
    fill(&mut stage, "Name", "  ");
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None);
    fill(&mut stage, "Name", " PDFs ");
    stage.key("enter");
    assert_eq!(stage.window.next_work(), put(None, "PDFs", pdfs()));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None, "it was asked");
    let taken = "A search named “PDFs” already exists.";
    answer(&mut stage, &[], Some(taken));
    assert!(stage.has_text(taken));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), put(None, "PDFs", pdfs()));
    answer(&mut stage, &[("PDFs", pdfs())], None);
    let ticket = run(&mut stage);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert!(is_marked(&stage, "PDFs"));
}

#[test]
fn the_results_in_front_can_be_saved() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "a");
    end(&mut stage, ticket, false, 0);
    let at = stage.files().bounds.center();
    stage.press_with(PointerButton::Secondary, at);
    let item = stage.node(Role::MenuItem, "Save the search…");
    stage.click_at(item.expect("an item").bounds.center());
    stage.settle();
    stage.key("enter");
    let search = Search {
        folder: "/home".into(),
        name: "a".into(),
        ..Search::default()
    };
    assert_eq!(stage.window.next_work(), put(None, "a", search.clone()));
    answer(&mut stage, &[("a", search)], None);
    assert!(stage.has_text("Saved the search “a”"));
    assert_eq!(stage.window.next_work(), None);
    assert!(is_marked(&stage, "a"));
}

#[test]
fn a_saved_search_is_changed_renamed_and_removed_from_its_menu() {
    let mut stage = with_pdfs();
    choose(&mut stage, "Search");
    run(&mut stage);
    choose(&mut stage, "Edit…");
    assert!(stage.node(Role::Dialog, "“PDFs” in Work").is_some());
    assert_eq!(text(&stage, "Name"), ".pdf");
    fill(&mut stage, "Size", "big");
    stage.click("Save");
    let sized = |size: &str| Search {
        size: size.into(),
        ..pdfs()
    };
    let right = put(Some("PDFs"), "PDFs", sized("big"));
    assert_eq!(stage.window.next_work(), right);
    let why = "Size: this is no size";
    answer(&mut stage, &[("PDFs", pdfs())], Some(why));
    assert!(stage.has_text(why));
    fill(&mut stage, "Size", ">1 MB");
    stage.click("Save");
    let right = put(Some("PDFs"), "PDFs", sized(">1 MB"));
    assert_eq!(stage.window.next_work(), right);
    answer(&mut stage, &[("PDFs", pdfs())], None);
    assert!(stage.has_text("Saved the search “PDFs”"));
    assert!(stage.node(Role::TextField, "Size").is_none());
    choose(&mut stage, "Rename…");
    assert_eq!(text(&stage, "Name"), "PDFs");
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None, "the name is the same");
    choose(&mut stage, "Rename…");
    fill(&mut stage, "Name", "Papers");
    stage.key("escape");
    assert!(stage.node(Role::Dialog, "Rename the search").is_none());
    choose(&mut stage, "Rename…");
    fill(&mut stage, "Name", "Papers");
    stage.key("enter");
    assert_eq!(
        stage.window.next_work(),
        put(Some("PDFs"), "Papers", pdfs())
    );
    answer(&mut stage, &[("PDFs", pdfs())], None);
    choose(&mut stage, "Remove");
    let dropped = Work::DropSearch("PDFs".into());
    assert_eq!(stage.window.next_work(), Some(dropped));
    answer(&mut stage, &[], Some("The disk is full"));
    assert!(stage.has_text("The disk is full"));
}
