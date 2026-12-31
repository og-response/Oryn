//! A search below a folder, and its results in a tab.

use std::path::{Path, PathBuf};

use organza::{
    AccessNode, AccessValue, EditCommand, Event, KeyModifiers, Point, PointerButton, Role, point,
    size,
};
use oryn_ui::{
    FoundHit, FoundPath, Hit, LookAgain, Mode, Outcome, Place, Search, Searched, Selected,
    Settings, Theme, View, Went, Work,
};

use crate::drag::{OUTSIDE, asked, drag, framed, inside, label, let_go, put};
use crate::stage::{COMMAND, SHIFT, Stage};
use crate::view::press_hidden_key;

const EMPTY: &str = "Type a name, some text, a size or a date to search for.";
const NOT_HERE: &str = "Files cannot be put here";
const COMMAND_SHIFT: KeyModifiers = KeyModifiers {
    shift: true,
    ..COMMAND
};

/// A file, or a folder if its name ends in "/". The size tells it from others.
pub fn hit(parent: &str, name: &str, size: u64) -> Hit {
    Hit {
        parent: parent.into(),
        name: name.trim_end_matches('/').into(),
        folder: name.ends_with('/'),
        hidden: name.starts_with('.'),
        size,
        modified: size as i64,
        ..Hit::default()
    }
}

pub fn open_panel(stage: &mut Stage) {
    assert!(stage.key_with("f", COMMAND_SHIFT));
}

pub fn panel(stage: &Stage) -> Option<AccessNode> {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.role == Role::Dialog && n.label.starts_with("Search in "))
}

pub fn text(stage: &Stage, field: &str) -> String {
    match stage.node(Role::TextField, field).expect("a field").value {
        AccessValue::Text(text) => text,
        value => panic!("no text: {value:?}"),
    }
}

pub fn fill(stage: &mut Stage, field: &str, text: &str) {
    let field = stage.node(Role::TextField, field).expect("a field").id;
    stage.ui.focus(field);
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text(text);
}

/// Presses Enter in the panel. Returns the ticket and what to search for.
fn ask(stage: &mut Stage) -> (u32, Search) {
    stage.key("enter");
    match stage.window.next_work() {
        Some(Work::Search { ticket, search }) => (ticket, search),
        work => panic!("it does not search: {work:?}"),
    }
}

/// Searches for `name` in the folder that is open. The search goes on.
pub fn begin(stage: &mut Stage, name: &str) -> u32 {
    open_panel(stage);
    fill(stage, "Name", name);
    let (ticket, _) = ask(stage);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    ticket
}

pub fn bring(stage: &mut Stage, ticket: u32, hits: Vec<Hit>) {
    stage.window.hits(&mut stage.ui, ticket, hits);
    stage.settle();
}

pub fn end(stage: &mut Stage, ticket: u32, more: bool, unread: usize) {
    let how = Some(Searched {
        more,
        unread,
        gone: false,
    });
    stage.window.searched(&mut stage.ui, ticket, how);
    stage.settle();
}

/// Two files of one name in two folders, a picture in each, a folder and a
/// hidden file, all below "/home".
fn hits() -> Vec<Hit> {
    vec![
        hit("/home/Work", "b.txt", 2000),
        hit("/home/Photos", "b.txt", 1000),
        hit("/home/Photos", "a.jpg", 3000),
        hit("/home/Work", "a.jpg", 4000),
        hit("/home/Work/.old", "Plans/", 0),
        hit("/home/Work", ".env", 5000),
    ]
}

/// The window with these results in front, and "/home" in the tab before.
pub fn results(mode: Mode) -> Stage {
    let mut stage = Stage::new(mode);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, hits());
    end(&mut stage, ticket, false, 0);
    stage
}

/// The tile of the file with this name in this place.
fn tile(stage: &Stage, name: &str, place: &str) -> AccessNode {
    let mut tiles = stage.tile_nodes().into_iter();
    let help = format!("In {}", place.replace('/', std::path::MAIN_SEPARATOR_STR));
    tiles
        .find(|n| n.label == name && n.help == help)
        .unwrap_or_else(|| panic!("no {name} in {place}"))
}

pub fn select(stage: &mut Stage, name: &str, place: &str) {
    let at = tile(stage, name, place).bounds.center();
    stage.time += std::time::Duration::from_secs(2);
    stage.frame();
    stage.click_at(at);
}

/// The places of the selected files.
pub fn places(stage: &Stage) -> Vec<String> {
    let mut tiles = stage.tile_nodes();
    tiles.retain(|n| n.selected);
    let places = tiles.into_iter().map(|n| n.help);
    places.map(|p| p.replace('\\', "/")).collect()
}

pub fn tabs(stage: &Stage) -> Vec<String> {
    let strip = stage.node(Role::Group, "Tabs").expect("the tabs").id;
    let tree = stage.ui.access_tree();
    let mut picks: Vec<_> = (tree.iter())
        .filter(|n| n.role == Role::Button && matches!(n.value, AccessValue::Toggled(_)))
        .collect();
    picks.retain(|n| n.parent == Some(strip) || n.bounds.y < 48.);
    picks.iter().map(|n| n.label.clone()).collect()
}

pub fn works(stage: &mut Stage) -> Vec<Work> {
    std::iter::from_fn(|| stage.window.next_work()).collect()
}

/// The path of the folder in front, which may have the separators of Windows.
fn went_to(stage: &Stage) -> String {
    let path = stage.window.path().expect("a folder");
    path.replace('\\', "/")
}

/// Answers the host's look for a folder. Returns the path that was asked for.
fn find(stage: &mut Stage, found: Result<(&str, Option<&str>), &str>) -> String {
    let work = stage.window.next_work();
    let Some(Work::FindFolder {
        ticket,
        path,
        opens: true,
    }) = work
    else {
        panic!("it goes nowhere: {work:?}");
    };
    let found = found.map(|(folder, file)| FoundPath {
        folder: PathBuf::from(folder),
        file: file.map(Into::into),
    });
    let found = found.map_err(String::from);
    stage.window.found(&mut stage.ui, ticket, found);
    stage.settle();
    path
}

#[test]
fn the_panel_asks_for_what_stands_in_it() {
    let mut stage = Stage::new(Mode::List);
    open_panel(&mut stage);
    assert_eq!(
        panel(&stage).map(|n| n.label),
        Some("Search in home".into())
    );
    let name = stage.node(Role::TextField, "Name").expect("the field").id;
    assert_eq!(stage.ui.focused(), Some(name));
    fill(&mut stage, "Name", " *.txt");
    fill(&mut stage, "Text in the file", "two  words ");
    fill(&mut stage, "Size", ">1 MB");
    fill(&mut stage, "Modified", "7d");
    for flag in ["Match case", "Regular expressions", "Hidden files"] {
        let switch = stage.node(Role::Switch, flag).expect("the switch");
        assert_eq!(switch.value, AccessValue::Toggled(false));
        stage.click_at(switch.bounds.center());
        let switch = stage.node(Role::Switch, flag).expect("the switch");
        assert_eq!(switch.value, AccessValue::Toggled(true));
    }
    let (_, search) = {
        stage.ui.focus(name);
        ask(&mut stage)
    };
    let right = Search {
        folder: "/home".into(),
        name: " *.txt".into(),
        text: "two  words ".into(),
        size: ">1 MB".into(),
        modified: "7d".into(),
        case: true,
        regex: true,
        hidden: true,
        here: false,
        all: false,
    };
    assert_eq!(search, right, "as it was written");
}

#[test]
fn the_folders_below_are_searched_until_that_is_turned_off() {
    let mut stage = Stage::new(Mode::List);
    let below = |stage: &Stage| stage.node(Role::Switch, "Subfolders").expect("the switch");
    open_panel(&mut stage);
    assert_eq!(below(&stage).value, AccessValue::Toggled(true));
    let at = below(&stage).bounds.center();
    stage.click_at(at);
    assert_eq!(below(&stage).value, AccessValue::Toggled(false));
    fill(&mut stage, "Name", "x");
    let (ticket, search) = ask(&mut stage);
    assert!(search.here);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    // The next search from the results starts with it, and one from a folder does not.
    open_panel(&mut stage);
    assert_eq!(below(&stage).value, AccessValue::Toggled(false));
    stage.key("escape");
    stage.click("home");
    open_panel(&mut stage);
    assert_eq!(below(&stage).value, AccessValue::Toggled(true));
}

#[test]
fn a_search_for_nothing_is_refused_with_a_reason() {
    let mut stage = Stage::new(Mode::List);
    open_panel(&mut stage);
    assert!(stage.has_text(EMPTY));
    assert!(!stage.button("Search").can_press);
    for text in ["", "  "] {
        fill(&mut stage, "Name", text);
        stage.key("enter");
        assert!(stage.has_text(EMPTY) && panel(&stage).is_some());
    }
    assert_eq!(stage.window.next_work(), None);
    // Two spaces can be looked for in a text.
    fill(&mut stage, "Text in the file", "  ");
    assert!(!stage.has_text(EMPTY) && stage.button("Search").can_press);
}

#[test]
fn what_cannot_be_searched_for_is_told_in_the_panel() {
    let mut stage = Stage::new(Mode::List);
    open_panel(&mut stage);
    fill(&mut stage, "Size", "10");
    let (ticket, _) = ask(&mut stage);
    let why = "Size: Add a unit";
    let begins = Err(why.into());
    stage.window.search_begins(&mut stage.ui, ticket, begins);
    stage.settle();
    assert!(stage.has_text(why) && panel(&stage).is_some());
    assert_eq!(text(&stage, "Size"), "10");
    assert_eq!(stage.window.searching(), None);
    stage.type_text(" MB");
    assert!(!stage.has_text(why));
    let (ticket, search) = ask(&mut stage);
    assert_eq!(search.size, "10 MB");
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert_eq!(tabs(&stage), ["home", "Search: 10 MB"]);
}

#[test]
fn a_panel_that_was_closed_begins_nothing() {
    let mut stage = Stage::new(Mode::List);
    open_panel(&mut stage);
    fill(&mut stage, "Name", "x");
    let (ticket, _) = ask(&mut stage);
    stage.key("escape");
    assert!(panel(&stage).is_none());
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert_eq!(stage.window.searching(), None);
    // Nor does the answer to another one.
    open_panel(&mut stage);
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert!(panel(&stage).is_some());
    stage.key("escape");
    assert_eq!(tabs(&stage), ["home"]);
}

#[test]
fn the_key_does_nothing_under_a_dialog_and_ends_a_typed_path() {
    let mut stage = Stage::new(Mode::List);
    stage.key("f7");
    open_panel(&mut stage);
    assert!(panel(&stage).is_none());
    stage.key("escape");
    stage.open_settings(None);
    open_panel(&mut stage);
    assert!(panel(&stage).is_none());
    stage.key("escape");
    stage.key_with("l", COMMAND);
    open_panel(&mut stage);
    assert!(panel(&stage).is_some());
    assert!(stage.node(Role::TextField, "Path").is_none());
    stage.key("escape");
    assert_eq!(stage.ui.focused(), Some(stage.files().id));
}

#[test]
fn the_menu_of_the_folder_opens_the_panel() {
    let mut stage = Stage::new(Mode::List);
    let files = stage.files().bounds;
    let below = point(files.x + 50., files.bottom() - 20.);
    stage.press_with(PointerButton::Secondary, below);
    let item = stage.node(Role::MenuItem, "Search in all folders below…");
    stage.click_at(item.expect("the item").bounds.center());
    assert!(panel(&stage).is_some());
}

#[test]
fn the_panel_starts_with_the_choice_for_hidden_files() {
    let mut stage = Stage::new(Mode::List);
    press_hidden_key(&mut stage);
    open_panel(&mut stage);
    let switch = stage.node(Role::Switch, "Hidden files");
    assert_eq!(switch.expect("it").value, AccessValue::Toggled(true));
}

#[test]
fn results_come_into_a_new_tab_while_the_search_goes_on() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    assert_eq!(tabs(&stage), ["home", "Search: x"]);
    assert_eq!(stage.window.searching(), Some(ticket));
    assert!(stage.has_text("Searching… 0 items") && stage.has_text("Searching…"));
    assert_eq!(stage.ui.focused(), Some(stage.files().id));
    bring(&mut stage, ticket, hits()[..2].to_vec());
    assert_eq!(stage.tiles(), ["b.txt", "b.txt"]);
    assert!(stage.has_text("Searching… 2 items"));
    bring(&mut stage, ticket, hits()[2..].to_vec());
    let all = ["Plans", ".env", "a.jpg", "a.jpg", "b.txt", "b.txt"];
    assert_eq!(
        stage.tiles(),
        all,
        "hidden ones too, as the search found them"
    );
    end(&mut stage, ticket, false, 0);
    assert_eq!(stage.window.searching(), None);
    assert!(stage.has_text("6 items"));
    bring(&mut stage, ticket, hits());
    assert_eq!(stage.tiles().len(), 6, "it has ended");
    stage.click("home");
    assert_eq!(stage.tiles().len(), 5, "the folder is as it was");
}

#[test]
fn a_search_can_be_stopped_and_what_comes_late_does_nothing() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, hits()[..2].to_vec());
    stage.click("Stop search");
    assert_eq!(stage.window.searching(), None);
    assert!(stage.has_text("Stopped early. 2 items"));
    assert!(stage.node(Role::Button, "Stop search").is_none());
    bring(&mut stage, ticket, hits());
    end(&mut stage, ticket, true, 3);
    assert!(stage.has_text("Stopped early. 2 items"));
    assert_eq!(stage.ui.focused(), Some(stage.files().id));
}

#[test]
fn the_row_at_the_bottom_says_what_is_missing() {
    let mut stage = Stage::new(Mode::List);
    for (more, unread, words) in [
        (true, 0, "Too many to show them all. 6 items"),
        (false, 1, "6 items. 1 item could not be read"),
        (
            true,
            2,
            "Too many to show them all. 6 items. 2 items could not be read",
        ),
    ] {
        let ticket = begin(&mut stage, "x");
        bring(&mut stage, ticket, hits());
        end(&mut stage, ticket, more, unread);
        assert!(stage.has_text(words), "{words}");
    }
    stage.click("Plans");
    let words = "Too many to show them all. 1 of 6 selected. 2 items could not be read";
    assert!(stage.has_text(words), "with a selection too");
}

#[test]
fn a_tab_without_results_says_why() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    stage.click("Stop search");
    assert!(stage.has_text("Stopped before anything was found"));
    bring(&mut stage, ticket, hits());
    let ticket = begin(&mut stage, "y");
    end(&mut stage, ticket, false, 0);
    assert!(stage.has_text("Nothing was found") && !stage.has_text("This folder is empty"));
}

#[test]
fn a_search_ends_with_its_tab_and_with_the_next_one() {
    let mut stage = Stage::new(Mode::List);
    let first = begin(&mut stage, "one");
    stage.key_with("w", COMMAND);
    assert_eq!(tabs(&stage), ["home"]);
    assert_eq!(stage.window.searching(), None);
    bring(&mut stage, first, hits());
    assert_eq!(stage.tiles().len(), 5);
    let second = begin(&mut stage, "two");
    bring(&mut stage, second, hits());
    stage.click("home");
    let third = begin(&mut stage, "three");
    assert_eq!(stage.window.searching(), Some(third));
    bring(&mut stage, second, hits());
    stage.click("Search: two");
    assert!(stage.has_text("Stopped early. 6 items"));
}

#[test]
fn a_search_from_results_changes_that_search_in_its_tab() {
    let mut stage = results(Mode::List);
    let before = stage.window.path().map(String::from);
    open_panel(&mut stage);
    assert_eq!(text(&stage, "Name"), "x");
    assert_eq!(
        panel(&stage).map(|n| n.label),
        Some("Search in home".into())
    );
    fill(&mut stage, "Text in the file", "y");
    let (ticket, search) = ask(&mut stage);
    assert_eq!((&search.folder[..], &search.name[..]), ("/home", "x"));
    stage.window.search_begins(&mut stage.ui, ticket, Ok(0));
    stage.settle();
    assert_eq!(tabs(&stage), ["home", "Search: x, y"]);
    assert!(stage.tiles().is_empty());
    assert_eq!(stage.window.path().map(String::from), before);
}

#[test]
fn what_is_selected_stays_on_the_same_file_while_more_come() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, hits()[..2].to_vec());
    select(&mut stage, "b.txt", "home/Photos");
    let more = [
        hit("/home/A", "b.txt", 1),
        hit("/home/B", "a", 2),
        hit("/home/C", "c", 3),
    ];
    for hit in more {
        bring(&mut stage, ticket, vec![hit]);
        assert_eq!(places(&stage), ["In home/Photos"]);
    }
    // In the order of another column too.
    stage.click("Size");
    let sizes = ["b.txt", "a", "c", "b.txt", "b.txt"];
    assert_eq!(stage.tiles(), sizes);
    bring(&mut stage, ticket, vec![hit("/home/D", "z", 1500)]);
    assert_eq!(stage.tiles(), ["b.txt", "a", "c", "b.txt", "z", "b.txt"]);
    assert_eq!(places(&stage), ["In home/Photos"]);
}

#[test]
fn what_is_in_view_does_not_move_while_more_come() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        let ticket = begin(&mut stage, "x");
        let many = |kind: &str| -> Vec<Hit> {
            let hit = |i| hit("/home", &format!("{kind}{i:03}"), 1);
            (0..300).map(hit).collect()
        };
        bring(&mut stage, ticket, many("m"));
        stage.click(&stage.tiles()[4].clone());
        let at = |stage: &Stage, name: &str| stage.tile(name).bounds.y;
        let selected = stage.selected()[0].clone();
        let was = at(&stage, &selected);
        bring(&mut stage, ticket, many("a"));
        assert!(
            (at(&stage, &selected) - was).abs() < 1.,
            "{mode:?}: the file with the cursor"
        );
        stage.scroll(3000.);
        assert!(stage.selected().is_empty(), "it is out of view");
        let columns = if mode == Mode::Grid { 5 } else { 1 };
        let first = stage.tiles()[columns].clone();
        let was = at(&stage, &first);
        bring(&mut stage, ticket, many("b"));
        assert!(
            (at(&stage, &first) - was).abs() < 1.,
            "{mode:?}: what is on top"
        );
    }
}

#[test]
fn the_file_with_the_cursor_is_in_view_after_results_came_out_of_sight() {
    let many = |kind: &str| -> Vec<Hit> {
        let hit = |i| hit("/home", &format!("{kind}{i:03}"), 1);
        (0..300).map(hit).collect()
    };
    type Hide = fn(&mut Stage);
    let ways: [(&str, Hide, Hide); 2] = [
        ("tab", |s| s.click("home"), |s| s.click("Search: x")),
        (
            "pane",
            |s| {
                s.key_with("\\", COMMAND);
                s.key("tab");
                s.key_with("\\", COMMAND);
            },
            |s| {
                s.key_with("\\", COMMAND);
                s.key("tab");
            },
        ),
    ];
    for (way, hide, show) in ways {
        let mut stage = Stage::new(Mode::List);
        let ticket = begin(&mut stage, "x");
        bring(&mut stage, ticket, many("m"));
        stage.click(&stage.tiles()[4].clone());
        let was = stage.selected();
        assert_eq!(was.len(), 1);
        hide(&mut stage);
        bring(&mut stage, ticket, many("a"));
        show(&mut stage);
        assert_eq!(stage.selected(), was, "{way}");
        // Without more the view is as it was left.
        stage.scroll(-9000.);
        if way == "tab" {
            hide(&mut stage);
            show(&mut stage);
            assert!(stage.selected().is_empty());
        }
    }
}

#[test]
fn thousands_of_results_do_not_open_at_once() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    let hit = |i| hit(&format!("/home/{i}"), "same.txt", 1);
    bring(&mut stage, ticket, (0..5000).map(hit).collect());
    stage.key_with("a", COMMAND);
    stage.key("enter");
    assert_eq!(works(&mut stage), []);
    assert!(stage.has_text("At most 20 files open at once"));
}

#[test]
fn a_search_that_broke_says_so() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    stage.window.searched(&mut stage.ui, ticket, None);
    stage.settle();
    assert_eq!(stage.window.searching(), None);
    assert!(stage.has_text("The search failed. 0 items") && stage.has_text("The search failed"));
}

#[test]
fn files_open_from_their_own_folders() {
    let mut stage = results(Mode::List);
    let open = |folder: &str, names: &[&str]| {
        Work::Open(Selected {
            folder: folder.into(),
            names: names.iter().map(|name| name.to_string()).collect(),
        })
    };
    for (place, folder) in [("home/Work", "/home/Work"), ("home/Photos", "/home/Photos")] {
        select(&mut stage, "b.txt", place);
        stage.key("enter");
        assert_eq!(works(&mut stage), [open(folder, &["b.txt"])]);
    }
    stage.key_with("a", COMMAND);
    stage.key_with("o", COMMAND);
    let mut opened = works(&mut stage);
    opened.sort_by_key(|work| format!("{work:?}"));
    let right = [
        open("/home/Photos", &["a.jpg", "b.txt"]),
        open("/home/Work", &[".env", "a.jpg", "b.txt"]),
    ];
    assert_eq!(opened, right, "and not the folder among them");
    stage.double_click("Plans");
    assert_eq!(went_to(&stage), "/home/Work/.old/Plans");
}

#[test]
fn pictures_are_of_the_file_in_its_own_folder() {
    let mut stage = results(Mode::Grid);
    let mut asked = Vec::new();
    while let Some(request) = stage.window.next_picture() {
        asked.push((request.folder, request.file));
    }
    asked.sort();
    let picture = |folder: &str| (folder.to_string(), "a.jpg".to_string());
    assert_eq!(asked, [picture("/home/Photos"), picture("/home/Work")]);
    for (place, folder) in [("home/Work", "/home/Work"), ("home/Photos", "/home/Photos")] {
        select(&mut stage, "a.jpg", place);
        let request = stage.window.next_picture().expect("the one at the side");
        assert_eq!((request.folder, request.file), picture(folder));
        let sizes = if folder == "/home/Work" {
            "4 KB"
        } else {
            "3 KB"
        };
        let details = stage.node(Role::Group, "Details").expect("the panel").id;
        let tree = stage.ui.access_tree().into_iter();
        let facts: Vec<_> = tree.filter(|n| n.parent == Some(details)).collect();
        let says = |words: &str| facts.iter().any(|n| n.label == words);
        assert!(says(sizes) && says(&place.replace('/', std::path::MAIN_SEPARATOR_STR)));
    }
}

/// Whether the host may do this for a results tab: nothing of it changes a file.
pub fn is_harmless(work: &Work) -> bool {
    match work {
        Work::Open(files) => files.folder.starts_with("/home/"),
        Work::Pin { folder, .. } => {
            let plans = Place::Inside {
                parent: "/home/Work/.old".into(),
                name: "Plans".into(),
            };
            *folder == plans
        }
        Work::FindFolder { opens, .. } => *opens,
        // It only reads the files, and each one where it was found.
        Work::Compare(files) => files.iter().all(
            |file| matches!(file, Place::Inside { parent, .. } if parent.starts_with("/home/")),
        ),
        Work::OpenWith { files, .. } | Work::OpenInEditor(files) => {
            files.iter().all(|file| file.starts_with("/home/"))
        }
        Work::Search { .. } | Work::FindComparers | Work::Set(_) => true,
        Work::FindOften { .. } | Work::ForgetFolders | Work::SetKeys(_) => true,
        Work::PutCommand { .. }
        | Work::DropCommand(_)
        | Work::PutSearch { .. }
        | Work::DropSearch(_)
        | Work::PutTag { .. }
        | Work::DropTag(_)
        | Work::StopRun(_) => true,
        Work::Update | Work::Quit | Work::Leave | Work::Stop | Work::Pause(_) => true,
        Work::PauseWork(..) | Work::StopWork(_) => true,
        Work::Run { .. }
        | Work::Copy { .. }
        | Work::Paste { .. }
        | Work::Put { .. }
        | Work::Again(_)
        | Work::ChooseFolder { .. }
        | Work::ChooseFile { .. }
        | Work::Encrypt { .. }
        | Work::Decrypt { .. }
        | Work::Send { .. }
        | Work::NewFolder { .. }
        | Work::NewFile { .. }
        | Work::Link(_)
        | Work::SetDate { .. }
        | Work::CopyContents(_)
        | Work::PasteAsFile(_)
        | Work::FindTarget { .. }
        | Work::Gather { .. }
        | Work::Rename { .. }
        | Work::Extract(_)
        | Work::Compress { .. }
        | Work::Split { .. }
        | Work::Join(_)
        | Work::Remake { .. }
        | Work::Trash(_)
        | Work::TrashSpares(_)
        | Work::Restore(_)
        | Work::Purge(_)
        | Work::Sync(_)
        | Work::Rewrite(_)
        | Work::KeepSums { .. }
        | Work::Delete(_)
        | Work::Permit { .. }
        | Work::Tag { .. }
        | Work::Undo(_)
        | Work::Redo
        | Work::KeepPins(_)
        | Work::ForgetRecent
        | Work::Settle(_) => false,
    }
}

/// Every key that a user may press, with everything that may be held.
fn keys() -> Vec<String> {
    let mut keys: Vec<String> = (1..=12).map(|i| format!("f{i}")).collect();
    keys.extend(('a'..='z').chain('0'..='9').map(String::from));
    let named = [
        "delete",
        "backspace",
        "enter",
        "space",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "\\",
        ",",
        ".",
        ">",
        ":",
        "[",
        "]",
    ];
    keys.extend(named.map(String::from));
    let mut all = Vec::new();
    for held in 0..16 {
        let held: String = ["cmd-", "ctrl-", "alt-", "shift-"]
            .iter()
            .enumerate()
            .filter(|(i, _)| held >> i & 1 == 1)
            .map(|(_, name)| *name)
            .collect();
        all.extend(keys.iter().map(|key| format!("{held}{key}")));
    }
    all
}

/// All work that any key asks for in a window as `make` makes it, also after Enter
/// in a dialog that the key opens.
fn work_of_keys(make: impl Fn() -> Stage) -> Vec<(String, Work)> {
    let state = |stage: &Stage| {
        // A dialog hides the files.
        stage.ui.overlays().is_empty().then(|| {
            let tiles = stage.tile_nodes().into_iter();
            let tiles: Vec<_> = tiles.map(|n| (n.label, n.help, n.selected)).collect();
            (stage.ui.focused(), tiles)
        })
    };
    let (mut all, mut stage) = (Vec::new(), make());
    let first = state(&stage);
    for key in keys() {
        stage.send_key(&key);
        stage.settle();
        if !stage.ui.overlays().is_empty() {
            stage.key("enter");
        }
        let works = works(&mut stage);
        let same = works.is_empty() && state(&stage) == first;
        all.extend(works.into_iter().map(|work| (key.clone(), work)));
        if !same {
            stage = make();
        }
    }
    all
}

fn aims_at_results(work: &Work) -> bool {
    let found = |path: &Path| {
        let mut hits = hits().into_iter();
        hits.any(|hit| Path::new(&hit.parent).join(hit.name) == path)
    };
    let all = |files: &Selected| {
        let folder = Path::new(&files.folder);
        !files.names.is_empty() && files.names.iter().all(|name| found(&folder.join(name)))
    };
    match work {
        Work::Copy { files, .. }
        | Work::Send { files, .. }
        | Work::Permit { files, .. }
        | Work::Tag { files, .. }
        | Work::Extract(files)
        | Work::Trash(files)
        | Work::Delete(files) => all(files),
        Work::Compress { files, .. } => all(files) && !files.folder.is_empty(),
        Work::Rename { folder, names } => names.iter().all(|(old, new)| {
            let [old, new] = [old, new].map(|name| Path::new(folder).join(name));
            found(&old) && old.parent() == new.parent()
        }),
        Work::Undo(_) | Work::Redo | Work::FindFolder { .. } => true,
        work => is_harmless(work),
    }
}

#[test]
fn a_key_changes_results_only_where_they_were_found() {
    type Choose = fn(&mut Stage);
    let choices: [(&str, Choose, bool); 6] = [
        ("nothing", |_| {}, false),
        ("one file", |s| select(s, "b.txt", "home/Work"), true),
        ("a folder", |s| s.click("Plans"), true),
        (
            "all",
            |s| {
                s.key_with("a", COMMAND);
            },
            true,
        ),
        (
            "Quick View",
            |s| {
                select(s, "b.txt", "home/Work");
                s.key("f3");
            },
            false,
        ),
        (
            "a search that goes on",
            |s| {
                let ticket = begin(s, "z");
                bring(s, ticket, hits());
                select(s, "b.txt", "home/Photos");
            },
            true,
        ),
    ];
    for (what, choose, changes) in choices {
        let works = work_of_keys(|| {
            let mut stage = results(Mode::List);
            choose(&mut stage);
            stage
        });
        for (key, work) in &works {
            assert!(aims_at_results(work), "{key} with {what}: {work:?}");
        }
        if changes {
            let trash = |work: &Work| matches!(work, Work::Trash(_));
            let copy = |work: &Work| matches!(work, Work::Copy { moves: false, .. });
            assert!(works.iter().any(|(_, work)| trash(work)), "{what}");
            assert!(works.iter().any(|(_, work)| copy(work)), "{what}");
        }
    }
}

#[test]
fn a_key_that_puts_files_somewhere_says_that_results_take_none() {
    let mut stage = results(Mode::List);
    select(&mut stage, "b.txt", "home/Work");
    let option = KeyModifiers {
        option: true,
        ..COMMAND
    };
    let plain = KeyModifiers::default();
    for (key, held) in [
        ("f7", plain),
        ("v", COMMAND),
        ("v", option),
        ("n", COMMAND_SHIFT),
    ] {
        stage.key("down");
        stage.key("up");
        assert!(!stage.has_text(NOT_HERE));
        stage.key_with(key, held);
        assert!(stage.has_text(NOT_HERE), "{key}");
        assert!(stage.ui.overlays().is_empty(), "{key}");
        assert_eq!(works(&mut stage), [], "{key}");
    }
}

#[test]
fn results_are_dragged_to_the_folders_in_sight() {
    for mode in [Mode::List, Mode::Grid] {
        for shift in [false, true] {
            let mut stage = results(mode);
            let from = tile(&stage, "b.txt", "home/Photos").bounds.center();
            let plans = inside("/home/Work/.old", "Plans");
            let goals = [
                (stage.button("My work"), Place::At("/home/Work/".into())),
                (stage.tile("Plans"), plans),
                (crumb(&stage), Place::At("/home".into())),
            ];
            for (goal, to) in goals {
                let at = goal.bounds.center();
                drag(&mut stage, from, at);
                if shift {
                    stage.ui.set_modifiers(SHIFT);
                    stage.settle();
                }
                assert!(framed(&stage).is_some(), "{to:?}");
                assert!(label(&stage).is_some(), "{to:?}");
                let_go(&mut stage, at);
                stage.ui.set_modifiers(KeyModifiers::default());
                assert_eq!(asked(&mut stage), put(&["/home/Photos/b.txt"], to, shift));
                assert_eq!(places(&stage), ["In home/Photos"]);
            }
        }
    }
}

#[test]
fn results_of_many_folders_are_dragged_together() {
    let mut stage = results(Mode::List);
    let from = tile(&stage, "b.txt", "home/Photos").bounds.center();
    stage.click_at(from);
    stage.ui.set_modifiers(COMMAND);
    let other = tile(&stage, "a.jpg", "home/Work").bounds.center();
    stage.click_at(other);
    stage.ui.set_modifiers(KeyModifiers::default());
    stage.settle();
    let to = stage.tile("Plans").bounds.center();
    drag(&mut stage, from, to);
    let_go(&mut stage, to);
    let both = ["/home/Work/a.jpg", "/home/Photos/b.txt"];
    let plans = inside("/home/Work/.old", "Plans");
    assert_eq!(asked(&mut stage), put(&both, plans, false));
}

#[test]
fn results_are_dragged_to_other_applications() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = results(mode);
        let from = tile(&stage, "b.txt", "home/Work").bounds.center();
        drag(&mut stage, from, OUTSIDE);
        let one = [PathBuf::from("/home/Work/b.txt")];
        assert_eq!(stage.ui.take_files_out().as_deref(), Some(&one[..]));
        stage.ui.files_out_ended();
        stage.settle();

        stage.key_with("a", COMMAND);
        drag(&mut stage, from, OUTSIDE);
        let all = stage.ui.take_files_out().expect("they go out");
        assert!(all.len() > 1 && all.contains(&one[0]), "{all:?}");
        assert!(all.iter().all(|file| file.starts_with("/home")), "{all:?}");
        stage.ui.files_out_ended();
        stage.settle();
        assert_eq!(places(&stage).len(), all.len(), "they stay selected");
        assert_eq!(asked(&mut stage), None);
    }
}

#[test]
fn results_offer_no_new_folder_wherever_the_toolbar_is() {
    use oryn_ui::ToolbarPlace::{Bottom, Left, Right, Top};
    let mut stage = results(Mode::List);
    let new = |stage: &Stage| stage.node(Role::Button, "New folder").is_some();
    for toolbar in [Left, Bottom, Right, Top] {
        let settings = Settings {
            toolbar,
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        stage.settle();
        assert!(!new(&stage), "{toolbar:?}");
        stage.key_with("\\", COMMAND);
        stage.key("tab");
        assert!(new(&stage), "{toolbar:?}: a folder is active");
        stage.key("tab");
        assert!(!new(&stage), "{toolbar:?}");
        stage.key_with("\\", COMMAND);
    }
}

#[test]
fn a_result_is_compared_where_it_was_found() {
    let mut stage = results(Mode::List);
    stage.key_with("\\", COMMAND);
    let at = tile(&stage, "b.txt", "home/Work").bounds.center();
    stage.click_at(at);
    let right = stage.tiles_in(&stage.side("right"));
    let file = right.iter().find(|n| n.label == "c.pdf").expect("a file");
    stage.press_with(PointerButton::Secondary, file.bounds.center());
    let item = stage.node(Role::MenuItem, "Compare files");
    stage.click_at(item.expect("the item").bounds.center());
    let place = |parent: &str, name: &str| Place::Inside {
        parent: parent.into(),
        name: name.into(),
    };
    let both = [place("/home/Work", "b.txt"), place("/home", "c.pdf")];
    assert_eq!(stage.window.next_work(), Some(Work::Compare(both)));
}

#[test]
fn results_go_to_the_folder_of_the_pane_beside() {
    let mut stage = results(Mode::List);
    stage.key_with("\\", COMMAND);
    let from = tile(&stage, "b.txt", "home/Photos").bounds.center();
    let right = stage.tiles_in(&stage.side("right"));
    let folder = right.iter().find(|n| n.label == "Work").expect("a folder");
    let list = stage.side("right").bounds;
    let goals = [
        (folder.bounds.center(), inside("/home", "Work")),
        (
            point(list.x + 60., list.bottom() - 60.),
            Place::At("/home".into()),
        ),
    ];
    for (at, to) in goals {
        drag(&mut stage, from, at);
        let_go(&mut stage, at);
        assert_eq!(asked(&mut stage), put(&["/home/Photos/b.txt"], to, false));
    }
}

fn crumb(stage: &Stage) -> AccessNode {
    let tree = stage.ui.access_tree().into_iter();
    let crumbs = tree.filter(|n| n.role == Role::Button && n.label == "home");
    let crumb = crumbs.max_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
    crumb.expect("the path")
}

fn beside(stage: &Stage, files: &AccessNode) -> [Point; 2] {
    let tiles = stage.tiles_in(files);
    let file = tiles.iter().find(|n| n.label == "a.jpg").expect("it");
    let area = files.bounds;
    [
        file.bounds.center(),
        point(area.x + 60., area.bottom() - 60.),
    ]
}

#[test]
fn files_of_other_applications_do_not_go_into_results() {
    let files = vec![PathBuf::from("/other/x.txt")];
    let mut stage = results(Mode::List);
    for at in beside(&stage, &stage.files()) {
        stage.ui.files_over(at, &files);
        stage.settle();
        assert_eq!(framed(&stage), None);
        stage.ui.files_drop(at, files.clone());
        stage.settle();
        assert_eq!(asked(&mut stage), None);
    }
    let at = stage.tile("Plans").bounds.center();
    stage.ui.files_over(at, &files);
    stage.ui.files_drop(at, files.clone());
    stage.settle();
    let plans = inside("/home/Work/.old", "Plans");
    assert_eq!(asked(&mut stage), put(&["/other/x.txt"], plans, false));
    let at = stage.button("My work").bounds.center();
    stage.ui.files_over(at, &files);
    stage.ui.files_drop(at, files.clone());
    stage.settle();
    let work = Place::At("/home/Work/".into());
    assert_eq!(asked(&mut stage), put(&["/other/x.txt"], work, false));
    stage.key_with("\\", COMMAND);
    let right = stage.side("right").bounds;
    let at = point(right.x + 60., right.bottom() - 60.);
    stage.ui.files_over(at, &files);
    stage.ui.files_drop(at, files);
    stage.settle();
    let home = Place::At("/home".into());
    assert_eq!(asked(&mut stage), put(&["/other/x.txt"], home, false));
}

#[test]
fn files_of_a_folder_do_not_go_into_results_beside_it() {
    let mut stage = results(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    let right = stage.tiles_in(&stage.side("right"));
    let file = right.iter().find(|n| n.label == "c.pdf").expect("a file");
    let from = file.bounds.center();
    for to in beside(&stage, &stage.side("left")) {
        drag(&mut stage, from, to);
        assert_eq!(framed(&stage), None);
        assert_eq!(label(&stage), None);
        let_go(&mut stage, to);
        assert_eq!(asked(&mut stage), None);
    }
    let to = stage.button("My work").bounds.center();
    drag(&mut stage, from, to);
    let_go(&mut stage, to);
    let work = Place::At("/home/Work/".into());
    assert_eq!(asked(&mut stage), put(&["/home/c.pdf"], work, false));
}

#[test]
fn a_drag_that_goes_on_over_results_leaves_them_alone() {
    // The results come to the front while the button is down on a file of the
    // folder, which has a file of the same name.
    let start = |far: bool| {
        let mut stage = results(Mode::List);
        stage.click("home");
        stage.key_with("a", COMMAND);
        let from = stage.middle("b.txt");
        if far {
            drag(&mut stage, from, point(from.x + 9., from.y + 9.));
        } else {
            stage.press(from);
            stage.settle();
        }
        stage.key_with("w", COMMAND);
        assert_eq!(stage.tiles().len(), 6, "the results are in front");
        (stage, from)
    };
    let (mut stage, from) = start(false);
    let_go(&mut stage, from);
    assert!(stage.selected().is_empty() && asked(&mut stage).is_none());
    let (stage, _) = start(true);
    for to in beside(&stage, &stage.files()) {
        let (mut stage, _) = start(true);
        stage.ui.dispatch(Event::MouseMove { pos: to });
        stage.settle();
        assert_eq!(framed(&stage), None);
        let_go(&mut stage, to);
        assert!(stage.selected().is_empty() && asked(&mut stage).is_none());
    }
    let (mut stage, _) = start(true);
    assert!(stage.ui.dragged().is_some());
    let to = stage.button("My work").bounds.center();
    stage.ui.dispatch(Event::MouseMove { pos: to });
    let_go(&mut stage, to);
    assert_eq!(asked(&mut stage), None, "it is one of the files");
}

#[test]
fn a_press_with_a_key_selects_the_result_under_it() {
    let mut stage = results(Mode::List);
    for (place, held) in [("home/Photos", COMMAND), ("home/Work", COMMAND)] {
        let at = tile(&stage, "b.txt", place).bounds.center();
        stage.ui.set_modifiers(held);
        stage.click_at(at);
        stage.ui.set_modifiers(KeyModifiers::default());
        stage.settle();
    }
    let mut both = places(&stage);
    both.sort();
    assert_eq!(both, ["In home/Photos", "In home/Work"]);
}

#[test]
fn the_buttons_and_the_menu_change_results() {
    let trash = if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    };
    let labels = |stage: &Stage, role| -> Vec<String> {
        let tree = stage.ui.access_tree().into_iter();
        tree.filter(|n| n.role == role).map(|n| n.label).collect()
    };
    let mut stage = results(Mode::List);
    for sidebar in [true, false] {
        if !sidebar {
            stage.click("Hide sidebar");
        }
        stage.click("Plans");
        let outcome = Outcome {
            words: "Moved 1 item".into(),
            undo: Some(1),
            ..Outcome::default()
        };
        stage.window.worked(&mut stage.ui, outcome);
        stage.settle();
        let buttons = labels(&stage, Role::Button);
        for offered in ["Show in Folder", "Rename", trash, "Undo"] {
            assert!(buttons.contains(&offered.into()), "{offered}");
        }
        assert!(!buttons.contains(&"New folder".into()));
    }
    stage.click("Undo");
    assert_eq!(works(&mut stage), [Work::Undo(Some(1))]);
    let menu = |stage: &mut Stage, at| {
        stage.press_with(PointerButton::Secondary, at);
        let items = labels(stage, Role::MenuItem);
        stage.key("escape");
        items
    };
    let has = |items: &[String], label: &str| items.iter().any(|item| item == label);
    let folder = stage.tile("Plans").bounds.center();
    let items = menu(&mut stage, folder);
    assert_eq!(items[..3], ["Open", "Quick View", "Show in Folder"]);
    assert!(has(&items, "Add to Favourites"));
    let file = stage.tile(".env").bounds.center();
    let items = menu(&mut stage, file);
    let changes = [
        "Copy the path",
        "Copy to…",
        "Move to…",
        "Copy",
        "Rename",
        "Properties",
    ];
    for change in changes {
        assert!(has(&items, change), "{change}");
    }
    assert!(!has(&items, "Add to Favourites") && !has(&items, "Paste"));
    stage.key_with("a", COMMAND);
    let items = menu(&mut stage, file);
    assert!(changes.iter().all(|change| has(&items, change)));
    assert!(!has(&items, "Show in Folder"));
    let files = stage.files().bounds;
    let below = point(files.x + 50., files.bottom() - 20.);
    let beside = [
        "List",
        "Grid",
        "Columns",
        "Select all",
        "Select by a pattern…",
        "Search in all folders below…",
        "Save the search…",
    ];
    assert_eq!(menu(&mut stage, below), beside);
}

fn way(from: &str, to: &str, thrown: bool) -> Went {
    Went {
        from: from.into(),
        to: to.into(),
        thrown,
    }
}

fn after(stage: &mut Stage, went: Vec<Went>) -> LookAgain {
    let outcome = Outcome {
        words: "Done".into(),
        undo: Some(1),
        went,
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.settle();
    stage.window.next_look().expect("it looks again")
}

fn answer(stage: &mut Stage, asked: LookAgain, change: impl Fn(&mut FoundHit)) {
    let mut found = asked.found;
    found.iter_mut().for_each(change);
    (stage.window).looked_again(&mut stage.ui, asked.ticket, found);
    stage.settle();
}

#[test]
fn results_follow_what_is_done_with_the_files() {
    let mut stage = results(Mode::List);
    assert_eq!(stage.window.next_look(), None);
    select(&mut stage, "b.txt", "home/Work");
    let went = vec![way("/home/Work/b.txt", "/home/Work/z.txt", false)];
    let asked = after(&mut stage, went.clone());
    assert_eq!((asked.went.clone(), asked.found.len()), (went, 6));
    assert_eq!(stage.window.next_look(), None, "one look at a time");
    answer(&mut stage, asked, |found| {
        if found.hit.name == "b.txt" && found.hit.parent == "/home/Work" {
            found.hit.name = "z.txt".into();
        }
    });
    assert_eq!(stage.selected(), ["z.txt"], "it stays selected");
    assert_eq!(places(&stage), ["In home/Work"]);
    let went = vec![way("/home/Work/z.txt", "/trash/z.txt", true)];
    let asked = after(&mut stage, went);
    answer(&mut stage, asked, |found| {
        found.there = found.hit.name != "z.txt";
    });
    assert_eq!(stage.tiles().len(), 5);
    assert!(stage.selected().is_empty());
    let asked = after(&mut stage, Vec::new());
    assert_eq!(asked.found.len(), 6, "it is not forgotten");
    answer(&mut stage, asked, |found| found.there = true);
    assert_eq!(stage.tiles().len(), 6, "Undo brings it back");
    let asked = after(&mut stage, Vec::new());
    answer(&mut stage, asked, |found| found.there = false);
    assert!(stage.tiles().is_empty());
    assert!(stage.has_text("Nothing is left of what was found"));
}

#[test]
fn results_look_again_when_their_tab_comes_to_the_front() {
    let mut stage = results(Mode::List);
    stage.click("home");
    assert_eq!(stage.window.next_look(), None);
    stage.click("Search: x");
    let asked = stage.window.next_look().expect("it looks again");
    answer(&mut stage, asked, |found| {
        found.there = found.hit.name != ".env";
    });
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn results_in_the_pane_beside_follow_too() {
    let mut stage = results(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    let went = vec![way("/home/Work/.env", "/trash/.env", true)];
    let asked = after(&mut stage, went);
    answer(&mut stage, asked, |found| {
        found.there = found.hit.name != ".env";
    });
    assert_eq!(stage.tiles_in(&stage.side("left")).len(), 5);
    let asked = after(&mut stage, Vec::new());
    stage.key("tab");
    stage.key_with("w", COMMAND);
    answer(&mut stage, asked, |found| found.there = false);
    assert!(!stage.has_text("Nothing is left of what was found"));
}

#[test]
fn a_search_that_goes_on_looks_once_more_at_its_end() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, hits());
    let went = vec![way("/home/Work/b.txt", "/trash/b.txt", true)];
    let asked = after(&mut stage, went);
    let late = vec![hit("/home/Work", "late.txt", 1)];
    bring(&mut stage, ticket, late);
    answer(&mut stage, asked, |found| {
        found.there = found.hit.size != 2000;
    });
    assert_eq!(stage.tiles().len(), 6, "what came meanwhile stays");
    assert_eq!(stage.window.next_look(), None);
    end(&mut stage, ticket, false, 0);
    let asked = stage.window.next_look().expect("it looks again");
    assert_eq!(asked.found.len(), 7);
}

#[test]
fn results_of_many_folders_are_renamed_together() {
    let mut stage = results(Mode::List);
    select(&mut stage, "b.txt", "home/Work");
    stage.ui.set_modifiers(COMMAND);
    let other = tile(&stage, "b.txt", "home/Photos").bounds.center();
    stage.click_at(other);
    stage.ui.set_modifiers(KeyModifiers::default());
    stage.settle();
    stage.key("f2");
    fill(&mut stage, "Find", "b");
    fill(&mut stage, "Replace with", "c");
    stage.key("enter");
    let [Work::Rename { folder, names }] = &works(&mut stage)[..] else {
        panic!("they get other names");
    };
    let mut names = names.clone();
    names.sort();
    let new = |folder: &str| {
        let path = |name: &str| Path::new(folder).join(name).to_string_lossy().into_owned();
        (path("b.txt"), path("c.txt"))
    };
    assert_eq!(folder, "");
    assert_eq!(names, [new("/home/Photos"), new("/home/Work")]);
}

#[test]
fn a_favourite_is_the_folder_that_was_found_or_none() {
    let mut stage = results(Mode::List);
    stage.click("Plans");
    stage.key_with("d", COMMAND);
    let plans = Place::Inside {
        parent: "/home/Work/.old".into(),
        name: "Plans".into(),
    };
    let pin = Work::Pin {
        folder: plans,
        on: true,
    };
    assert_eq!(works(&mut stage), [pin]);
    for file in [true, false] {
        if file {
            stage.click(".env");
        } else {
            stage.key("escape");
        }
        stage.key_with("d", COMMAND);
        assert_eq!(works(&mut stage), []);
        assert!(stage.has_text("Select one folder for the Favourites"));
    }
}

#[test]
fn results_beside_are_no_folder_to_copy_to() {
    let mut stage = results(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    assert_eq!(stage.window.path(), Some("/home"));
    stage.window.visit("/home/Photos");
    stage.settle();
    stage.click("one.jpg");
    stage.key("f5");
    assert_eq!(text(&stage, "Folder"), "/home/Photos", "its own folder");
}

#[test]
fn properties_open_for_the_result_where_it_was_found() {
    let mut stage = results(Mode::List);
    select(&mut stage, "b.txt", "home/Work");
    if cfg!(target_os = "macos") {
        stage.key_with("i", COMMAND);
    } else {
        let held = KeyModifiers {
            option: true,
            ..KeyModifiers::default()
        };
        stage.key_with("enter", held);
    }
    let asked = stage.window.next_examine().expect("it looks at the file");
    assert_eq!(asked.files.folder, "/home/Work");
    assert_eq!(asked.files.names, ["b.txt"]);
}

#[test]
fn new_files_are_not_selected_among_results_of_the_same_name() {
    let mut stage = results(Mode::List);
    for folder in ["/home", "/home/Work", ""] {
        let outcome = Outcome {
            words: "Copied 1 item".into(),
            undo: Some(1),
            made: Some(Selected {
                folder: folder.into(),
                names: vec!["b.txt".into()],
            }),
            ..Outcome::default()
        };
        stage.window.worked(&mut stage.ui, outcome);
        stage.settle();
        assert!(stage.selected().is_empty(), "{folder}");
    }
}

#[test]
fn show_in_folder_selects_the_file_where_it_is_and_the_results_stay() {
    let mut stage = results(Mode::List);
    // The disk changed by now.
    stage.disk[2].1.push("a.jpg".into());
    select(&mut stage, "a.jpg", "home/Photos");
    stage.click("Show in Folder");
    assert_eq!(works(&mut stage), [], "it needs no one to find the folder");
    assert_eq!(tabs(&stage), ["home", "Search: x", "Photos"]);
    assert_eq!(stage.window.path(), Some("/home/Photos"));
    assert_eq!(stage.selected(), ["a.jpg"]);
    assert!(!stage.button("Back").can_press);
    assert!(
        stage.node(Role::Button, "New folder").is_some(),
        "it is a folder"
    );
    stage.key("f8");
    let files = Selected {
        folder: "/home/Photos".into(),
        names: vec!["a.jpg".into()],
    };
    assert_eq!(works(&mut stage), [Work::Trash(files)]);
    stage.click("Search: x");
    assert_eq!(places(&stage), ["In home/Photos"], "as it was left");
}

#[test]
fn a_result_that_has_gone_is_told() {
    let mut stage = results(Mode::List);
    select(&mut stage, "b.txt", "home/Photos");
    stage.click("Show in Folder");
    assert!(stage.has_text("b.txt is not in this folder any more"));
    assert!(stage.selected().is_empty());
    stage.key_with("w", COMMAND);
    // And its folder, which the tab says.
    stage.click("Plans");
    stage.click("Show in Folder");
    assert_eq!(stage.window.path(), Some("/home/Work/.old"));
    assert!(stage.has_text("No such folder") && stage.tiles().is_empty());
}

#[test]
fn one_more_click_does_not_keep_a_folder_from_opening() {
    let mut stage = results(Mode::List);
    let at = stage.tile("Plans").bounds.center();
    stage.disk[2].0 = "/home/Work/.old/Plans";
    stage.double_click("Plans");
    stage.click_at(at);
    stage.key("down");
    assert_eq!(tabs(&stage), ["home", "Search: x", "Plans"]);
}

#[test]
fn every_way_to_a_folder_leaves_the_results_in_their_tab() {
    type Go = fn(&mut Stage);
    let ways: [(&str, Go, &str); 5] = [
        (
            "Enter",
            |s| s.double_click("Plans"),
            "/home/Work/.old/Plans",
        ),
        (
            "the parent",
            |s| s.key_with("up", COMMAND).then_some(()).expect("used"),
            "/home",
        ),
        ("the sidebar", |s| s.click("My work"), "/home/Work/"),
        ("the path", |s| s.click("Disk"), "/"),
        (
            "a typed path",
            |s| {
                s.key_with("l", COMMAND);
                assert_eq!(text(s, "Path"), "/home");
                s.type_text("/home/Work");
                s.key("enter");
            },
            "/home/Work",
        ),
    ];
    for (way, go, path) in ways {
        let mut stage = results(Mode::List);
        assert!(!stage.button("Back").can_press && !stage.button("Forward").can_press);
        go(&mut stage);
        if way == "a typed path" {
            assert_eq!(find(&mut stage, Ok((path, None))), path);
        }
        assert_eq!(went_to(&stage), path, "{way}");
        assert_eq!(tabs(&stage).len(), 3, "{way}");
        assert_eq!(tabs(&stage)[..2], ["home", "Search: x"], "{way}");
        assert_eq!(stage.window.next_work(), None);
    }
    let mut stage = results(Mode::List);
    stage.key_with("t", COMMAND);
    assert_eq!(tabs(&stage), ["home", "Search: x", "home"]);
    assert_eq!(stage.tiles().len(), 5, "the folder that was searched");
}

#[test]
fn a_typed_file_is_selected_in_a_tab_beside_the_results() {
    let mut stage = results(Mode::List);
    stage.key_with("l", COMMAND);
    stage.type_text("/home/Photos/two.jpg");
    stage.key("enter");
    find(&mut stage, Ok(("/home/Photos", Some("two.jpg"))));
    assert_eq!(tabs(&stage).len(), 3);
    assert_eq!(stage.selected(), ["two.jpg"]);
}

#[test]
fn results_are_searched_by_name_and_are_not_read_again() {
    let mut stage = results(Mode::List);
    stage.key_with("f", COMMAND);
    for text in ["b.t", "*.txt"] {
        stage.ui.edit(EditCommand::SelectAll);
        stage.type_text(text);
        assert_eq!(stage.tiles(), ["b.txt", "b.txt"], "{text}");
    }
    stage.key("escape");
    assert_eq!(stage.tiles().len(), 6);
    let watched: Vec<&str> = stage.window.folders().collect();
    assert_eq!(watched, ["/home"], "that of the tab before");
    for path in ["/home", "", "/home/Work"] {
        stage.window.changed(path);
        stage.frame();
        assert_eq!(stage.window.next_list(), None, "{path}");
    }
    // A pane that comes back reads its folders again, but no results.
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    stage.key_with("\\", COMMAND);
    stage.key_with("\\", COMMAND);
    assert_eq!(stage.tiles_in(&stage.side("left")).len(), 6);
}

#[test]
fn hidden_results_stay_whatever_the_folders_show() {
    let mut stage = results(Mode::List);
    press_hidden_key(&mut stage);
    assert!(stage.has_text("Search again to find hidden files or to leave them out"));
    assert!(stage.tiles().contains(&".env".into()));
    assert!(!stage.window.file_view().hidden, "it is for the folders");
    stage.click("Size");
    assert!(stage.tiles().contains(&".env".into()));
}

#[test]
fn the_window_keeps_the_folder_that_was_searched_for_the_next_start() {
    let mut stage = results(Mode::List);
    assert_eq!(stage.window.path(), Some("/home"));
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    let other = stage.window.other().expect("the pane with the results");
    assert_eq!(other.folder.as_deref(), Some("/home"));
}

#[test]
fn another_look_and_two_panes_keep_the_results() {
    let mut stage = Stage::new(Mode::Grid);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, hits());
    select(&mut stage, "b.txt", "home/Work");
    let view = View {
        theme: Theme::Light,
        ..View::default()
    };
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert_eq!(places(&stage), ["In home/Work"]);
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    assert_eq!(stage.window.path(), Some("/home"));
    // It goes on in the pane beside.
    bring(&mut stage, ticket, vec![hit("/home", "last", 1)]);
    let beside = stage.tiles_in(&stage.side("left"));
    assert_eq!(beside.len(), 7);
    assert!(beside.iter().any(|n| n.label == "last"));
    let own = stage.tiles_in(&stage.side("right"));
    assert!(
        own.iter().all(|n| n.help.is_empty()),
        "a folder has no places"
    );
    stage.key("tab");
    end(&mut stage, ticket, false, 0);
    assert_eq!(places(&stage), ["In home/Work"]);
}

/// The titles over the files, from the left.
fn titles(stage: &Stage) -> Vec<String> {
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| {
        let word = n.label.split(' ').next().unwrap_or_default();
        let title = ["Name", "Where", "Modified", "Size"].contains(&word);
        title && n.bounds.y < 130. && n.bounds.w > 0.
    });
    tree.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
    let words = tree.iter().map(|n| n.label.split(' ').next());
    words.flatten().map(String::from).collect()
}

#[test]
fn the_folders_of_results_have_a_column_and_take_the_room_of_the_dates() {
    let mut stage = results(Mode::List);
    let resize = |stage: &mut Stage, width| {
        stage.ui.set_viewport(size(width, 800.), 2.);
        stage.settle();
    };
    let whole = ["Name", "Where", "Modified", "Size"];
    let narrow = ["Name", "Where", "Size"];
    assert_eq!(titles(&stage), whole);
    resize(&mut stage, 1000.);
    stage.key_with("\\", COMMAND);
    assert_eq!(titles(&stage)[..3], narrow);
    let tile = tile(&stage, "b.txt", "home/Work");
    let tree = stage.ui.access_tree();
    let texts: Vec<_> = tree.iter().filter(|n| n.parent == Some(tile.id)).collect();
    assert!(
        texts
            .iter()
            .all(|n| n.bounds.right() <= tile.bounds.right())
    );
    stage.key("tab");
    stage.key_with("\\", COMMAND);
    assert_eq!(
        titles(&stage),
        ["Name", "Modified", "Size"],
        "a folder keeps them"
    );
}

#[test]
fn a_window_with_results_closes_as_any_other() {
    let mut stage = results(Mode::List);
    stage.key_with("w", COMMAND);
    assert!(stage.closes_the_window());
}
