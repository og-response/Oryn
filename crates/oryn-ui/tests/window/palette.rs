use organza::{AccessNode, Role, size};
use oryn_ui::{FoundPath, Mode, OwnCommand, RunAt, ShortcutChange, Tag, Tags, Work};

use super::search::{results, works};
use super::stage::{COMMAND, Stage};

const ALL: &str = "All commands";

fn open(stage: &mut Stage) {
    stage.key_with("p", COMMAND);
    assert!(stage.node(Role::Dialog, ALL).is_some());
}

fn is_open(stage: &Stage) -> bool {
    stage.node(Role::Dialog, ALL).is_some()
}

fn rows(stage: &Stage) -> Vec<AccessNode> {
    let list = [ALL, "Folders that you use often"].into_iter();
    let list = list
        .filter_map(|label| stage.node(Role::List, label))
        .next();
    let list = list.expect("the list").id;
    let mut rows = stage.ui.access_tree();
    rows.retain(|n| n.parent == Some(list) && n.role == Role::ListItem);
    rows
}

fn names(stage: &Stage) -> Vec<String> {
    rows(stage).into_iter().map(|row| row.label).collect()
}

fn offers(stage: &mut Stage) -> Vec<String> {
    open(stage);
    let names = names(stage);
    stage.key("escape");
    assert!(!is_open(stage));
    names
}

fn lists(names: &[String], wanted: &[&str]) -> Vec<bool> {
    let has = |name: &&str| names.iter().any(|own| own == name);
    wanted.iter().map(has).collect()
}

fn retype(stage: &mut Stage, text: &str) {
    stage.ui.edit(organza::EditCommand::SelectAll);
    stage.type_text(text);
}

fn chosen(stage: &Stage) -> String {
    let mut rows = rows(stage);
    rows.retain(|row| row.selected);
    assert_eq!(rows.len(), 1);
    rows.remove(0).label
}

fn says(stage: &Stage) -> Vec<String> {
    let mut nodes = stage.ui.access_tree();
    nodes.retain(|n| n.role == Role::Status);
    nodes.into_iter().map(|n| n.label).collect()
}

fn programs(stage: &mut Stage) {
    let zip = OwnCommand {
        name: "Zip it".into(),
        line: "zip -r a.zip %s".into(),
    };
    (stage.window).set_own_commands(&mut stage.ui, vec![zip], None);
    stage.settle();
}

#[test]
fn typing_and_enter_do_a_command() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    open(&mut stage);
    assert_eq!(chosen(&stage), names(&stage)[0]);
    stage.type_text("REN");
    assert_eq!(names(&stage)[0], "Rename");
    let row = &rows(&stage)[0];
    assert_eq!((row.help.as_str(), row.selected), ("F2", true));
    assert!(says(&stage).contains(&"Rename, F2".into()));
    stage.key("enter");
    assert!(!is_open(&stage));
    assert!(stage.node(Role::Dialog, "Rename").is_some());
}

#[test]
fn the_arrows_go_round_and_the_mouse_works_too() {
    let mut stage = Stage::new(Mode::List);
    open(&mut stage);
    let all = names(&stage);
    stage.key("up");
    assert_eq!(chosen(&stage), *all.last().unwrap());
    let list = stage.node(Role::Dialog, ALL).unwrap().bounds;
    let last = rows(&stage).pop().unwrap().bounds;
    assert!(last.bottom() <= list.bottom(), "it is in view");
    stage.key("down");
    stage.key("down");
    assert_eq!(chosen(&stage), all[1]);
    stage.key("pagedown");
    assert_eq!(chosen(&stage), all[11]);
    stage.key("pageup");
    stage.key("pageup");
    assert_eq!(chosen(&stage), all[0]);
    stage.type_text("show as a grid");
    let row = rows(&stage)[0].bounds.center();
    stage.click_at(row);
    assert!(!is_open(&stage));
    assert_eq!(stage.window.file_view().mode, Mode::Grid);

    open(&mut stage);
    stage.type_text("show as columns");
    stage.key("enter");
    assert_eq!(stage.window.file_view().mode, Mode::Columns);
}

#[test]
fn it_closes_and_gives_the_keyboard_back() {
    let mut stage = Stage::new(Mode::List);
    let files = Some(stage.files().id);
    for close in ["escape", "key", "press"] {
        open(&mut stage);
        assert_ne!(stage.ui.focused(), files);
        match close {
            "key" => drop(stage.key_with("p", COMMAND)),
            "press" => stage.click_at(organza::point(5., 700.)),
            key => stage.key(key),
        }
        assert!(!is_open(&stage), "{close}");
        assert_eq!(stage.ui.focused(), files, "{close}");
    }
    stage.key_with("l", COMMAND);
    open(&mut stage);
    stage.key("escape");
    assert_eq!(stage.ui.focused(), files, "a typed path ends");
    stage.click(ALL);
    assert!(is_open(&stage));
}

#[test]
fn only_what_can_be_done_now_is_listed() {
    let one = ["Rename", "Move to…", "Delete permanently…", "Tags…"];
    let mut stage = Stage::new(Mode::List);
    programs(&mut stage);
    let red = Tag {
        name: "Red".into(),
        color: 0,
    };
    let tags = Tags::new(vec![red], []);
    stage.window.set_tags(&mut stage.ui, tags);
    let nothing = offers(&mut stage);
    assert_eq!(lists(&nothing, &one), [false; 4]);
    let folder = ["New folder", "Paste", "Zip it", "Two panes or one"];
    assert_eq!(lists(&nothing, &folder), [true; 4]);
    let not = ["Back", "Close this tab", "Go to the other pane", ALL];
    assert_eq!(lists(&nothing, &not), [false; 4]);
    stage.click("b.txt");
    let some = offers(&mut stage);
    assert_eq!(lists(&some, &one), [true; 4]);
    assert_eq!(lists(&some, &["Extract here", "Compare files"]), [false; 2]);
    stage.key_with("\\", COMMAND);
    stage.settle();
    let two = offers(&mut stage);
    assert_eq!(lists(&two, &["Go to the other pane"]), [true]);
    stage.ui.set_viewport(size(640., 420.), 2.);
    stage.settle();
    let small = offers(&mut stage);
    assert_eq!(lists(&small, &["Go to the other pane"]), [false]);
    assert_eq!(lists(&small, &["Show or hide the details"]), [false]);
}

#[test]
fn results_of_a_search_offer_what_changes_files_but_nothing_for_a_folder() {
    let mut stage = results(Mode::List);
    programs(&mut stage);
    stage.key_with("a", COMMAND);
    let names = offers(&mut stage);
    let not = ["Paste", "New folder", "Zip it", "Show in Folder"];
    assert_eq!(lists(&names, &not), [false; 4]);
    let all = [
        "Open",
        "Quick View",
        "Rename",
        "Move to…",
        "Copy",
        "Undo",
        "Redo",
        "Delete permanently…",
    ];
    assert_eq!(lists(&names, &all), [true; 8]);
    stage.key("home");
    let names = offers(&mut stage);
    assert_eq!(lists(&names, &["Show in Folder"]), [true]);
}

#[test]
fn it_fits_the_smallest_window() {
    let mut stage = Stage::new(Mode::List);
    stage.ui.set_viewport(size(640., 420.), 2.);
    stage.settle();
    open(&mut stage);
    let panel = stage.node(Role::Dialog, ALL).unwrap().bounds;
    assert!(panel.x >= 20. && panel.right() <= 620.);
    assert!(panel.y >= 20. && panel.bottom() <= 400., "{panel:?}");
    stage.key("up");
    let last = rows(&stage).pop().unwrap().bounds;
    assert!(last.y > panel.y && last.bottom() <= panel.bottom());
}

fn asks_for(stage: &mut Stage) -> (u32, String) {
    match stage.window.next_work() {
        Some(Work::FindFolder {
            ticket,
            path,
            opens: true,
        }) => (ticket, path),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_typed_path_goes_there_or_says_why_not() {
    let mut stage = Stage::new(Mode::List);
    open(&mut stage);
    stage.type_text("~/Wrong");
    assert_eq!(names(&stage), ["Go to ~/Wrong"]);
    stage.key("enter");
    stage.key("enter");
    let (ticket, path) = asks_for(&mut stage);
    assert_eq!(path, "~/Wrong");
    assert_eq!(stage.window.next_work(), None, "it looks already");
    let why = "There is no such folder.";
    stage
        .window
        .found(&mut stage.ui, ticket, Err(why.to_string()));
    stage.settle();
    assert!(is_open(&stage) && stage.has_text(why));
    retype(&mut stage, "~/Work");
    assert!(!says(&stage).contains(&why.into()));
    stage.key("enter");
    let (ticket, _) = asks_for(&mut stage);
    let found = || FoundPath {
        folder: "/home/Work".into(),
        file: None,
    };
    stage.window.found(&mut stage.ui, ticket - 1, Ok(found()));
    assert!(is_open(&stage), "it is an old answer");
    stage.window.found(&mut stage.ui, ticket, Ok(found()));
    stage.settle();
    assert!(!is_open(&stage));
    assert_eq!(stage.window.path(), Some("/home/Work"));
    stage.window.found(&mut stage.ui, ticket, Ok(found()));
}

fn often(stage: &mut Stage, query: &str, most: usize, folders: &[&str]) {
    let query = query.into();
    assert_eq!(
        stage.window.next_work(),
        Some(Work::FindOften { query, most })
    );
    let folders = folders.iter().map(|path| path.to_string()).collect();
    stage.window.found_often(&mut stage.ui, folders);
    stage.settle();
}

#[test]
fn folders_that_are_used_often_are_offered() {
    let mut stage = Stage::new(Mode::List);
    open(&mut stage);
    assert_eq!(stage.window.next_work(), None, "nothing is typed");
    stage.type_text("p");
    stage.type_text("h");
    often(&mut stage, "p", 5, &["/home/Photos", "/home/Plans"]);
    assert_eq!(lists(&names(&stage), &["Photos", "Plans"]), [false; 2]);
    often(&mut stage, "ph", 5, &["/home/Photos"]);
    retype(&mut stage, "photos");
    assert_eq!(names(&stage)[0], "Photos", "it is known already");
    often(&mut stage, "photos", 5, &["/home/Photos"]);
    assert_eq!(rows(&stage)[0].help, "/home/Photos");
    stage.key("enter");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Photos"));
    stage.window.found_often(&mut stage.ui, Vec::new());
}

#[test]
fn a_key_lists_only_the_folders() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("j", COMMAND);
    assert!(stage.has_text("Folders that you open are listed here"));
    often(&mut stage, "", 12, &["/home/Photos", "/home/Work"]);
    assert_eq!(names(&stage), ["Photos", "Work"]);
    stage.type_text("xyz");
    assert!(names(&stage).is_empty() && stage.has_text("Nothing is found"));
    stage.key("down");
    stage.key("enter");
    often(&mut stage, "xyz", 12, &[]);
    stage.key("escape");
    open(&mut stage);
    stage.type_text("forget");
    stage.key("enter");
    assert!(works(&mut stage).contains(&Work::ForgetFolders));
}

#[test]
fn the_tags_open_from_it() {
    let mut stage = Stage::new(Mode::List);
    let red = Tag {
        name: "Red".into(),
        color: 0,
    };
    let tags = Tags::new(vec![red], []);
    stage.window.set_tags(&mut stage.ui, tags);
    stage.click("b.txt");
    open(&mut stage);
    stage.type_text("tags");
    stage.key("enter");
    assert!(stage.node(Role::Dialog, "Tags").is_some());
}

fn run_at(stage: &mut Stage) -> RunAt {
    match works(stage).pop() {
        Some(Work::Run { name, at }) if name == "Zip it" => at,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_own_command_gets_the_files_and_folders() {
    let mut stage = Stage::new(Mode::List);
    programs(&mut stage);
    let run = |stage: &mut Stage| {
        open(stage);
        stage.type_text("zip it");
        assert_eq!(names(stage), ["Zip it"]);
        stage.key("enter");
    };
    run(&mut stage);
    let at = run_at(&mut stage);
    assert_eq!(at.folder, std::path::Path::new("/home"));
    assert_eq!((at.file, at.selected, at.other), (None, Vec::new(), None));
    stage.click("a.jpg");
    stage.click_with("b.txt", COMMAND);
    stage.key_with("\\", COMMAND);
    stage.settle();
    run(&mut stage);
    let at = run_at(&mut stage);
    let paths = |names: &[&str]| -> Vec<std::path::PathBuf> {
        let home = std::path::Path::new("/home");
        names.iter().map(|name| home.join(name)).collect()
    };
    assert_eq!(at.file, paths(&["b.txt"]).pop(), "the one with the cursor");
    assert_eq!(at.selected, paths(&["a.jpg", "b.txt"]));
    assert_eq!(at.other.as_deref(), Some("/home".as_ref()));
}

#[test]
fn a_program_that_runs_can_be_stopped() {
    let mut stage = Stage::new(Mode::List);
    stage.window.set_running(vec![(7, "Long".into())]);
    open(&mut stage);
    assert_eq!(names(&stage)[0], "Stop Long");
    stage.key("enter");
    assert_eq!(works(&mut stage), [Work::StopRun(7)]);
}

#[test]
fn a_key_of_a_command_that_cannot_run_says_why() {
    let mut stage = Stage::new(Mode::List);
    let keys = [("run:Zip it".to_string(), vec!["f9".to_string()])];
    (stage.window).set_shortcuts(&mut stage.ui, keys.into(), None);
    stage.key("f9");
    assert!(stage.has_text("There is no command “Zip it” any more"));
    programs(&mut stage);
    stage.key("f9");
    assert_eq!(run_at(&mut stage).folder, std::path::Path::new("/home"));
}

fn pressed(stage: &mut Stage, name: &str) {
    let label = format!("Shortcut of {name}: ");
    let mut tree = stage.ui.access_tree().into_iter();
    let button = tree.find(|n| n.label.starts_with(&label));
    stage.ui.access_press(button.expect("its button").id);
    stage.settle();
}

fn act(stage: &mut Stage, label: &str) {
    let button = stage.button(label).id;
    stage.ui.access_press(button);
    stage.settle();
}

fn key_of(stage: &Stage, name: &str) -> String {
    let label = format!("Shortcut of {name}: ");
    let mut tree = stage.ui.access_tree().into_iter();
    let key = tree.find_map(|n| n.label.strip_prefix(&label).map(String::from));
    key.expect("its key")
}

fn shortcuts(stage: &mut Stage) {
    open(stage);
    stage.type_text("keyboard sh");
    stage.key("enter");
    assert!(stage.node(Role::Dialog, "Keyboard shortcuts").is_some());
    works(stage);
}

fn keep(stage: &mut Stage, saved: &[(&str, &[&str])]) {
    let keys = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect();
    let saved = saved.iter().map(|(id, own)| (id.to_string(), keys(own)));
    (stage.window).set_shortcuts(&mut stage.ui, saved.collect(), None);
    stage.settle();
}

fn set(id: &str, keys: Option<&[&str]>) -> ShortcutChange {
    let keys = keys.map(|keys| keys.iter().map(|key| key.to_string()).collect());
    (id.into(), keys)
}

#[test]
fn a_press_sets_another_shortcut() {
    let mut stage = Stage::new(Mode::List);
    shortcuts(&mut stage);
    assert_eq!(key_of(&stage, "Rename"), "F2");
    pressed(&mut stage, "Rename");
    assert_eq!(key_of(&stage, "Rename"), "Press the keys");
    stage.key("k");
    stage.key("tab");
    assert_eq!(works(&mut stage), [], "a letter is typed, not pressed");
    stage.key("escape");
    assert_eq!(key_of(&stage, "Rename"), "F2");
    pressed(&mut stage, "Rename");
    stage.key("f12");
    let change = set("oryn::RenameItem", Some(&["f12"]));
    assert_eq!(works(&mut stage), [Work::SetKeys(vec![change])]);
    keep(&mut stage, &[("oryn::RenameItem", &["f12"])]);
    assert_eq!(key_of(&stage, "Rename"), "F12");
    act(&mut stage, "Reset the shortcut of Rename");
    let change = set("oryn::RenameItem", None);
    assert_eq!(works(&mut stage), [Work::SetKeys(vec![change.clone()])]);
    stage.click("Reset all");
    assert_eq!(works(&mut stage), [Work::SetKeys(vec![change])]);
    act(&mut stage, "Remove the shortcut of Rename");
    let change = set("oryn::RenameItem", Some(&[]));
    assert_eq!(works(&mut stage), [Work::SetKeys(vec![change])]);
    keep(&mut stage, &[("oryn::RenameItem", &[])]);
    assert_eq!(key_of(&stage, "Rename"), "None");
    stage.click("Done");
    stage.click("b.txt");
    stage.key("f2");
    assert!(stage.ui.overlays().is_empty(), "it has no key");
}

#[test]
fn a_taken_shortcut_is_told_and_can_be_replaced() {
    let mut stage = Stage::new(Mode::List);
    shortcuts(&mut stage);
    for answer in ["Cancel", "escape", "Replace"] {
        pressed(&mut stage, "Rename");
        stage.key("f3");
        assert!(stage.has_text("F3 is taken by “Quick View”"));
        assert_eq!(works(&mut stage), []);
        match answer {
            "escape" => stage.key(answer),
            label => stage.click(label),
        }
        assert!(stage.node(Role::Dialog, "Keyboard shortcuts").is_some());
    }
    let changes = match works(&mut stage).pop() {
        Some(Work::SetKeys(changes)) => changes,
        other => panic!("{other:?}"),
    };
    assert_eq!(changes[0].0, "oryn::QuickLook");
    assert_eq!(changes[1], set("oryn::RenameItem", Some(&["f3"])));
    let why = "The disk is full";
    (stage.window).set_shortcuts(&mut stage.ui, Default::default(), Some(why));
    stage.settle();
    assert!(stage.has_text(why));
    stage.click("Done");
    (stage.window).set_shortcuts(&mut stage.ui, Default::default(), Some(why));
    stage.settle();
    assert!(stage.has_text(why), "in the row at the bottom");
}

#[test]
fn the_list_of_shortcuts_is_searched_by_name_and_key() {
    let mut stage = Stage::new(Mode::List);
    shortcuts(&mut stage);
    let names = |stage: &Stage| -> Vec<String> {
        let rows = stage.ui.access_tree().into_iter();
        let rows = rows.filter_map(|n| Some(n.label.strip_prefix("Shortcut of ")?.to_string()));
        rows.collect()
    };
    assert!(names(&stage).len() > 40);
    stage.type_text("sort");
    assert_eq!(names(&stage).len(), 3);
    retype(&mut stage, "f7");
    assert_eq!(names(&stage).len(), 2);
}

#[test]
fn other_shortcuts_show_at_once_wherever_a_key_is_named() {
    let mut stage = Stage::new(Mode::List);
    keep(&mut stage, &[("oryn::OpenPalette", &["f11"])]);
    assert!(stage.has_text("F11") || stage.button(ALL).label == ALL);
    stage.key_with("p", COMMAND);
    assert!(!is_open(&stage));
    stage.key("f11");
    assert!(is_open(&stage));
    stage.key("f11");
    keep(&mut stage, &[("oryn::QuickLook", &["f10"])]);
    stage.click("b.txt");
    stage.key("f10");
    assert!(stage.node(Role::Dialog, "Quick View").is_some());
    stage.key("f10");
    assert!(stage.node(Role::Dialog, "Quick View").is_none());
}

#[test]
fn a_shortcut_of_one_letter_does_not_stop_typing() {
    let mut stage = Stage::new(Mode::List);
    keep(&mut stage, &[("oryn::NewTab", &["k"])]);
    stage.key_with("f", COMMAND);
    assert!(!stage.send_key("k"));
    stage.key("escape");
    assert!(stage.send_key("k"));
}

fn commands(stage: &mut Stage) {
    stage.key_with(",", COMMAND);
    works(stage);
    stage.show_section("Programs and keys");
    stage.ui.access_press(stage.button("Your own commands").id);
    stage.settle();
    assert!(stage.node(Role::Dialog, "Your own commands").is_some());
}

#[test]
fn an_own_command_is_added_changed_and_removed() {
    let mut stage = Stage::new(Mode::List);
    commands(&mut stage);
    stage.click("Add a command");
    stage.type_text("Zip it");
    stage.key("enter");
    assert_eq!(works(&mut stage), [], "it has no program");
    stage.key("tab");
    stage.type_text("zip -r a.zip %s");
    stage.click("Save");
    stage.key("enter");
    let zip = OwnCommand {
        name: "Zip it".into(),
        line: "zip -r a.zip %s".into(),
    };
    let put = |before: Option<&str>| Work::PutCommand {
        before: before.map(String::from),
        command: zip.clone(),
    };
    assert_eq!(works(&mut stage), [put(None)], "once");
    let why = "A command named “Zip it” already exists.";
    (stage.window).set_own_commands(&mut stage.ui, Vec::new(), Some(why));
    stage.settle();
    assert!(stage.has_text(why));
    stage.click("Save");
    assert_eq!(works(&mut stage), [put(None)]);
    programs(&mut stage);
    stage.click("Change Zip it");
    stage.key("escape");
    stage.click("Change Zip it");
    stage.click("Save");
    assert_eq!(works(&mut stage), [put(Some("Zip it"))]);
    programs(&mut stage);
    stage.click("Remove Zip it");
    assert_eq!(works(&mut stage), [Work::DropCommand("Zip it".into())]);
    (stage.window).set_own_commands(&mut stage.ui, Vec::new(), Some(why));
    stage.settle();
    assert!(stage.has_text(why));
    stage.click("Done");
    assert!(stage.node(Role::Dialog, "Settings").is_some());
    (stage.window).set_own_commands(&mut stage.ui, Vec::new(), Some(why));
    stage.settle();
}

#[test]
fn the_tools_are_offered_where_they_have_something_to_look_at() {
    let tools = [
        "Checksums…",
        "Find duplicates…",
        "Find empty folders…",
        "Disk space…",
        "Count folder sizes, or stop",
    ];
    let mut stage = Stage::new(Mode::List);
    let in_a_folder = [false, true, true, true, true];
    assert_eq!(lists(&offers(&mut stage), &tools), in_a_folder);
    stage.click("b.txt");
    assert_eq!(lists(&offers(&mut stage), &tools), [true; 5]);
    let mut stage = results(Mode::List);
    assert_eq!(lists(&offers(&mut stage), &tools), [false; 5]);
}
