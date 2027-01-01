use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use organza::{AccessNode, Point, PointerButton, Rect, Role, point, size};
use oryn_ui::{Crumb, FileView, Folder, Mode, Outcome, Place, Theme, View, Work};

use crate::drag::{asked, drag, framed, inside, label, let_go, put};
use crate::stage::{COMMAND, SHIFT, Stage, folder};

const DEEP: &str = "/home/Work/2026/May/Bills";

fn deep(path: &str) -> Stage {
    let mut stage = Stage::at(Mode::Columns, "/home");
    let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    stage.disk.retain(|(path, _)| *path != "/home/Work");
    stage.disk.extend([
        ("/home/Work", names(&["2026/", "notes.txt"])),
        ("/home/Work/2026", names(&["April/", "May/"])),
        ("/home/Work/2026/April", names(&["old.txt"])),
        (
            "/home/Work/2026/May",
            names(&["Bills/", "Ideas/", "plan.jpg"]),
        ),
        (DEEP, names(&["one.pdf", "two.pdf", "three.pdf"])),
        ("/home/Work/2026/May/Ideas", names(&[])),
    ]);
    stage.window.visit(path);
    stage.settle();
    stage.settle();
    stage
}

fn without_details(stage: &mut Stage) {
    let view = View {
        details: false,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
}

fn columns(stage: &Stage) -> Vec<AccessNode> {
    let mut lists = stage.ui.access_tree();
    lists.retain(|n| n.role == Role::List);
    lists.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
    lists
}

fn names(stage: &Stage) -> Vec<String> {
    columns(stage).into_iter().map(|n| n.label).collect()
}

fn column(stage: &Stage, name: &str) -> AccessNode {
    let mut lists = columns(stage).into_iter();
    lists.find(|n| n.label == name).expect("the column")
}

fn tiles(stage: &Stage, name: &str) -> Vec<String> {
    let tiles = stage.tiles_in(&column(stage, name));
    tiles.into_iter().map(|n| n.label).collect()
}

fn selected(stage: &Stage, name: &str) -> Vec<String> {
    let mut tiles = stage.tiles_in(&column(stage, name));
    tiles.retain(|n| n.selected);
    tiles.into_iter().map(|n| n.label).collect()
}

fn below(stage: &Stage, name: &str) -> Point {
    let list = column(stage, name).bounds;
    point(list.x + 60., list.y + 500.)
}

fn focused(stage: &Stage) -> String {
    let node = stage.ui.focused().expect("a focus");
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.id == node).expect("it is shown").label
}

fn wait(stage: &mut Stage, time: Duration) {
    stage.time += time;
    stage.settle();
}

fn files_area(stage: &Stage) -> Rect {
    let window = stage.ui.viewport();
    let sidebar = stage.node(Role::Group, "Places");
    let left = sidebar.map_or(0., |n| n.bounds.right());
    Rect::new(left, 0., window.w - left, window.h)
}

fn is_whole(stage: &Stage, part: Rect) -> bool {
    let area = files_area(stage);
    part.x >= area.x - 1. && part.right() <= area.right() + 1.
}

#[test]
fn every_folder_on_the_way_has_a_column_and_leads_to_the_next() {
    let mut stage = deep("/home/Work/2026");
    without_details(&mut stage);
    assert_eq!(names(&stage), ["Disk", "home", "Work", "2026"]);
    assert_eq!(tiles(&stage, "Work"), ["2026", "notes.txt"]);
    assert_eq!(selected(&stage, "Disk"), ["home"]);
    assert_eq!(selected(&stage, "home"), ["Work"]);
    assert_eq!(selected(&stage, "Work"), ["2026"]);
    assert!(selected(&stage, "2026").is_empty());
    assert_eq!(focused(&stage), "2026");
    let widths = columns(&stage).into_iter().map(|n| n.bounds.w);
    assert!(widths.into_iter().all(|w| w > 200. && w < 241.));
}

#[test]
fn the_key_and_the_panel_show_columns_and_the_list_comes_back() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Photos");
    stage.key_with("3", COMMAND);
    stage.settle();
    assert_eq!(stage.window.file_view().mode, Mode::Columns);
    assert_eq!(names(&stage), ["Disk", "home", "Photos"]);
    assert!(stage.node(Role::Button, "Modified").is_none(), "no titles");
    stage.key_with("1", COMMAND);
    assert_eq!(names(&stage), ["Files"]);
    assert_eq!(stage.selected(), ["Photos"]);
    stage.open_view_panel();
    stage.click("Columns");
    assert_eq!(stage.window.file_view().mode, Mode::Columns);
    assert!(stage.has_text("Row height") && !stage.has_text("Icon size"));
}

#[test]
fn the_arrows_go_to_the_column_before_and_to_the_next_one() {
    let mut stage = deep("/home/Work");
    stage.key("down");
    stage.settle();
    assert_eq!(selected(&stage, "Work"), ["2026"]);
    assert_eq!(tiles(&stage, "2026"), ["April", "May"], "it is shown");
    assert_eq!(stage.window.path(), Some("/home/Work"), "but not entered");
    stage.key("right");
    assert_eq!(stage.window.path(), Some("/home/Work/2026"));
    assert_eq!(selected(&stage, "2026"), ["April"]);
    wait(&mut stage, Duration::from_millis(100));
    assert_eq!(tiles(&stage, "April"), ["old.txt"]);
    assert_eq!(focused(&stage), "2026");
    stage.key("left");
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert_eq!(selected(&stage, "Work"), ["2026"]);
    assert!(selected(&stage, "2026").is_empty());
    assert_eq!(names(&stage).last().map(String::as_str), Some("2026"));
    stage.key("left");
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(names(&stage), ["Disk", "home", "Work"]);
    stage.key("left");
    stage.key("left");
    assert_eq!(stage.window.path(), Some("/"), "there is none before");
    stage.click("Back");
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(selected(&stage, "home"), ["Work"]);
}

#[test]
fn right_on_a_file_stays_and_so_does_an_arrow_with_shift() {
    let mut stage = deep("/home");
    stage.click("b.txt");
    stage.key("right");
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(selected(&stage, "home"), ["b.txt"]);
    stage.click("Photos");
    stage.key_with("right", SHIFT);
    stage.key_with("left", SHIFT);
    assert_eq!(stage.window.path(), Some("/home"));
}

#[test]
fn right_goes_into_a_folder_before_its_column_has_come() {
    let mut stage = deep("/home");
    stage.click("a.jpg");
    stage.send_key("up");
    stage.send_key("right");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert_eq!(names(&stage), ["Disk", "home", "Work"]);
    assert_eq!(selected(&stage, "home"), ["Work"]);
}

#[test]
fn a_press_in_another_column_goes_there_and_selects() {
    let mut stage = deep(DEEP);
    without_details(&mut stage);
    stage.click("one.pdf");
    stage.click("April");
    assert_eq!(stage.window.path(), Some("/home/Work/2026"));
    assert_eq!(selected(&stage, "2026"), ["April"]);
    assert_eq!(names(&stage).last().map(String::as_str), Some("April"));
    assert!(!names(&stage).contains(&"Bills".to_string()));
    stage.click("old.txt");
    assert_eq!(stage.window.path(), Some("/home/Work/2026/April"));
    assert_eq!(selected(&stage, "April"), ["old.txt"]);
    let beside = below(&stage, "Work");
    stage.click_at(beside);
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert!(selected(&stage, "Work").is_empty());
    assert_eq!(names(&stage).last().map(String::as_str), Some("Work"));
}

#[test]
fn several_files_are_selected_in_one_column_and_show_no_other() {
    let mut stage = deep("/home/Work/2026");
    stage.click("April");
    stage.key_with("down", SHIFT);
    assert_eq!(selected(&stage, "2026"), ["April", "May"]);
    assert_eq!(names(&stage).last().map(String::as_str), Some("2026"));
    stage.click_with("April", COMMAND);
    stage.settle();
    assert_eq!(names(&stage).last().map(String::as_str), Some("May"));
    stage.key_with("a", COMMAND);
    assert_eq!(selected(&stage, "2026"), ["April", "May"]);
}

#[test]
fn enter_a_double_click_and_the_path_use_the_column_that_is_there() {
    let mut stage = deep("/home/Work");
    stage.click("2026");
    stage.key("enter");
    assert_eq!(stage.window.path(), Some("/home/Work/2026"));
    wait(&mut stage, Duration::from_secs(1));
    let at = stage.middle("May");
    stage.click("May");
    stage.click_at(at);
    assert_eq!(stage.window.path(), Some("/home/Work/2026/May"));
    assert_eq!(selected(&stage, "2026"), ["May"]);
    let crumb = stage.button("Work");
    stage.click_at(crumb.bounds.center());
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert_eq!(selected(&stage, "Work"), ["2026"]);
    assert_eq!(tiles(&stage, "2026"), ["April", "May"]);
}

#[test]
fn a_deep_path_shows_its_end_and_lists_only_what_is_in_sight() {
    let mut stage = Stage::at(Mode::Columns, "/home/Photos");
    stage.ui.set_viewport(size(700., 800.), 2.);
    stage.settle();
    let mut stage = deep(DEEP);
    stage.ui.set_viewport(size(700., 800.), 2.);
    stage.window.visit("/home");
    stage.settle();
    stage.window.visit(DEEP);
    stage.settle();
    assert!(is_whole(&stage, column(&stage, "Bills").bounds));
    let listed: Vec<&str> = stage.window.folders().collect();
    assert!(listed.contains(&"/home/Work/2026/May"));
    assert!(!listed.contains(&"/home/Work"), "{listed:?}");
    for _ in 0..4 {
        stage.key("left");
        stage.settle();
    }
    assert_eq!(stage.window.path(), Some("/home"));
    assert!(is_whole(&stage, column(&stage, "home").bounds));
    assert_eq!(selected(&stage, "home"), ["Work"]);
}

#[test]
fn the_details_of_a_file_are_the_last_column_when_the_side_panel_is_closed() {
    let mut stage = deep("/home/Work/2026/May");
    stage.click("plan.jpg");
    let side = stage.node(Role::Group, "Details").expect("the side panel");
    assert!(side.bounds.right() > stage.ui.viewport().w - 10.);
    without_details(&mut stage);
    let facts = stage.node(Role::Group, "Details").expect("a column");
    assert!(facts.bounds.x >= column(&stage, "May").bounds.right());
    assert!(stage.node(Role::Heading, "plan.jpg").is_some());
    assert_eq!(stage.make_pictures().len(), 1);
    assert_eq!(stage.pictures(), 1);
    stage.change("/home", |names| names.push("z.txt".into()));
    assert_eq!(stage.pictures(), 1, "no other column has one");
    stage.click("Ideas");
    assert!(stage.node(Role::Group, "Details").is_none());
    assert_eq!(stage.pictures(), 0, "its memory is free");
    assert_eq!(names(&stage).last().map(String::as_str), Some("Ideas"));
    assert!(stage.has_text("This folder is empty"));
}

#[test]
fn the_details_stay_in_sight_and_follow_the_file_in_a_narrow_pane() {
    let mut stage = deep("/home/Work/2026/May");
    stage.ui.set_viewport(size(900., 800.), 2.);
    stage.settle();
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.key("end");
    stage.settle();
    assert_eq!(selected(&stage, "May, files on the left"), ["plan.jpg"]);
    let facts = stage.node(Role::Group, "Details").expect("a column").bounds;
    let pane = stage.node(Role::Group, "The left pane, active");
    let pane = pane.expect("the pane").bounds;
    assert!(facts.x >= pane.x && facts.right() <= pane.right() + 1.);
    let before = |stage: &Stage| {
        let tree = stage.ui.access_tree();
        let title = tree.into_iter().find(|n| n.role == Role::Heading);
        title.map(|n| n.label)
    };
    assert_eq!(before(&stage).as_deref(), Some("plan.jpg"));
    stage.change("/home/Work/2026/May", |names| {
        names.retain(|name| name != "plan.jpg")
    });
    assert!(stage.node(Role::Group, "Details").is_none());
}

#[test]
fn the_strip_waits_for_the_second_click_of_a_double_click() {
    let mut stage = deep("/home/Work/2026/May");
    without_details(&mut stage);
    stage.ui.set_viewport(size(760., 800.), 2.);
    stage.settle();
    wait(&mut stage, Duration::from_secs(1));
    let at = stage.middle("Bills");
    stage.click("Bills");
    assert_eq!(stage.middle("Bills"), at, "it is still under the pointer");
    wait(&mut stage, Duration::from_secs(1));
    assert!(is_whole(&stage, column(&stage, "Bills").bounds));
    assert_ne!(stage.middle("Bills"), at);
}

#[test]
fn files_go_to_the_folder_or_the_column_they_are_let_go_on() {
    let mut stage = deep("/home/Work/2026/May");
    without_details(&mut stage);
    let (from, to) = (stage.middle("plan.jpg"), stage.middle("April"));
    drag(&mut stage, from, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy plan.jpg to April"));
    assert_eq!(framed(&stage), Some(stage.tile("April").bounds));
    let_go(&mut stage, to);
    let file = "/home/Work/2026/May/plan.jpg";
    let april = inside("/home/Work/2026", "April");
    assert_eq!(asked(&mut stage), put(&[file], april, false));

    let (from, to) = (stage.middle("plan.jpg"), below(&stage, "Work"));
    drag(&mut stage, from, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy plan.jpg to Work"));
    let frame = framed(&stage).expect("a frame");
    assert!(frame.contains(to) && frame.w < 242., "only the column");
    let_go(&mut stage, to);
    let work = Place::At("/home/Work".into());
    assert_eq!(asked(&mut stage), put(&[file], work, false));

    let (from, to) = (stage.middle("plan.jpg"), stage.middle("notes.txt"));
    drag(&mut stage, from, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy plan.jpg to Work"));
    assert_ne!(framed(&stage), Some(stage.tile("notes.txt").bounds));
    let_go(&mut stage, to);
    let work = Place::At("/home/Work".into());
    assert_eq!(asked(&mut stage), put(&[file], work, false));
}

#[test]
fn a_file_is_dragged_from_a_column_that_is_not_the_last() {
    let mut stage = deep("/home/Work/2026");
    without_details(&mut stage);
    let (from, to) = (stage.middle("notes.txt"), stage.middle("Photos"));
    drag(&mut stage, from, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy notes.txt to Photos"));
    let_go(&mut stage, to);
    let file = put(&["/home/Work/notes.txt"], inside("/home", "Photos"), false);
    assert_eq!(asked(&mut stage), file);
    assert_eq!(stage.window.path(), Some("/home/Work"));
}

#[test]
fn files_of_another_program_land_in_the_column_under_the_pointer() {
    let mut stage = deep("/home/Work/2026");
    without_details(&mut stage);
    let pos = below(&stage, "home");
    let files = vec![PathBuf::from("/tmp/x")];
    assert!(stage.ui.files_over(pos, &files));
    stage.settle();
    assert!(framed(&stage).is_some_and(|frame| frame.contains(pos)));
    assert!(stage.ui.files_drop(pos, files));
    stage.settle();
    let home = Place::At("/home".into());
    assert_eq!(asked(&mut stage), put(&["/tmp/x"], home, false));
}

#[test]
fn the_menu_works_on_the_files_of_its_own_column() {
    let mut stage = deep("/home/Work/2026");
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    assert_eq!(stage.window.path(), Some("/home"));
    let mut items = stage.ui.access_tree().into_iter();
    let bin = if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    };
    let trash = items.find(|n| n.role == Role::MenuItem && n.label.contains(bin));
    stage.click_at(trash.expect("the item").bounds.center());
    match stage.window.next_work() {
        Some(Work::Trash(files)) => {
            assert_eq!(
                (files.folder, files.names),
                ("/home".into(), vec!["b.txt".to_string()])
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_folder_that_goes_takes_its_column_with_it() {
    let mut stage = deep("/home/Work");
    stage.click("2026");
    assert_eq!(names(&stage).last().map(String::as_str), Some("2026"));
    stage.change("/home/Work", |names| names.retain(|name| name != "2026/"));
    assert_eq!(names(&stage), ["Disk", "home", "Work"]);

    let mut stage = deep("/home/Work/2026");
    stage
        .disk
        .retain(|(path, _)| !path.starts_with("/home/Work"));
    stage.window.changed("/home/Work/2026");
    stage.window.changed("/home/Work");
    stage.change("/home", |names| names.retain(|name| name != "Work/"));
    assert_eq!(tiles(&stage, "home"), ["Photos", "a.jpg", "b.txt", "c.pdf"]);
    assert!(stage.has_text("This folder cannot be read"));
    let gone = column(&stage, "Work").bounds;
    stage.click_at(point(gone.x + 60., gone.y + 400.));
    assert_eq!(
        stage.window.path(),
        Some("/home/Work/2026"),
        "it is no goal"
    );
    stage.key("left");
    assert!(
        stage.has_text("No such folder"),
        "the row at the bottom says why"
    );
    stage.click("b.txt");
    assert_eq!(names(&stage), ["Disk", "home"]);
}

#[test]
fn a_folder_that_cannot_be_read_says_so_until_it_can() {
    let mut stage = deep("/home/Work");
    let secret = "/home/Work/2026";
    let at = stage.disk.iter().position(|(path, _)| *path == secret);
    let kept = stage.disk.remove(at.expect("the folder"));
    stage.click("2026");
    assert!(stage.has_text("This folder cannot be read"));
    stage.disk.push(kept);
    stage.window.changed(secret);
    stage.settle();
    assert_eq!(tiles(&stage, "2026"), ["April", "May"]);
    stage.key("right");
    assert_eq!(stage.window.path(), Some(secret));
    assert_eq!(names(&stage), ["Disk", "home", "Work", "2026", "April"]);
}

#[test]
fn a_column_beside_the_active_one_shows_what_changes_in_it() {
    let mut stage = deep("/home/Work");
    stage.click("2026");
    stage.change("/home/Work/2026", |names| names.push("June/".into()));
    assert_eq!(tiles(&stage, "2026"), ["April", "June", "May"]);
    stage.change("/home", |names| names.push("z.txt".into()));
    assert!(tiles(&stage, "home").contains(&"z.txt".to_string()));
    assert_eq!(selected(&stage, "home"), ["Work"], "it stays selected");
}

#[test]
fn a_change_while_the_files_are_listed_is_not_lost_with_a_step() {
    let mut stage = deep("/home/Work");
    stage.click("2026");
    let may = stage.disk.iter_mut().find(|(p, _)| *p == "/home/Work");
    may.expect("the folder").1.push("new.txt".into());
    stage.window.changed("/home/Work");
    stage.send_key("right");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work/2026"));
    assert!(tiles(&stage, "Work").contains(&"new.txt".to_string()));
}

#[test]
fn a_change_is_not_lost_while_the_next_folder_is_on_its_way() {
    let mut stage = deep("/home");
    stage.click("a.jpg");
    stage.send_key("up");
    stage.send_key("right");
    let request = stage.window.next_list().expect("the folder below");
    let home = stage.disk.iter_mut().find(|(p, _)| *p == "/home");
    home.expect("the folder").1.push("new.txt".into());
    stage.window.changed("/home");
    let work = folder("/home/Work", &["2026/".into()]);
    let ticket = request.ticket;
    stage.window.listed(&mut stage.ui, ticket, Ok(work));
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert!(tiles(&stage, "home").contains(&"new.txt".to_string()));
}

#[test]
fn a_search_ends_when_another_column_is_entered() {
    let mut stage = deep("/home/Work/2026");
    stage.key_with("f", COMMAND);
    stage.type_text("ma");
    assert_eq!(tiles(&stage, "2026"), ["May"]);
    stage.key("down");
    stage.settle();
    assert_eq!(selected(&stage, "2026"), ["May"]);
    stage.key("right");
    assert_eq!(stage.window.path(), Some("/home/Work/2026/May"));
    assert_eq!(tiles(&stage, "2026"), ["April", "May"]);
    assert_eq!(selected(&stage, "2026"), ["May"]);
    assert_eq!(selected(&stage, "May"), ["Bills"]);
}

#[test]
fn hidden_files_and_the_order_are_the_same_in_every_column() {
    let mut stage = deep("/home/Work");
    stage.change("/home", |names| names.push(".secret".into()));
    stage.change("/home/Work/2026", |names| names.push(".plan".into()));
    stage.click("2026");
    assert!(!tiles(&stage, "home").contains(&".secret".to_string()));
    crate::view::press_hidden_key(&mut stage);
    assert!(tiles(&stage, "home").contains(&".secret".to_string()));
    assert!(tiles(&stage, "2026").contains(&".plan".to_string()));
    stage.open_view_panel();
    stage.click("Name ↑");
    stage.key("escape");
    assert_eq!(tiles(&stage, "2026"), ["May", "April", ".plan"]);
    assert_eq!(tiles(&stage, "Work"), ["2026", "notes.txt"]);
}

#[test]
fn each_pane_has_its_own_columns() {
    let mut stage = deep("/home/Work/2026");
    stage.ui.set_viewport(size(1240., 800.), 2.);
    without_details(&mut stage);
    stage.key_with("\\", COMMAND);
    stage.key_with("1", COMMAND);
    stage.settle();
    assert_eq!(stage.window.file_view().mode, Mode::List);
    let other = stage.window.other().map(|other| other.files.mode);
    assert_eq!(other, Some(Mode::Columns));
    let shown = names(&stage);
    assert_eq!(
        shown.first().map(String::as_str),
        Some("2026, files on the left")
    );
    assert!(shown.contains(&"Work, files on the right".to_string()));
    let work = column(&stage, "Work, files on the right");
    let notes = stage.tiles_in(&work).pop().expect("a file");
    stage.click_at(notes.bounds.center());
    assert!(stage.node(Role::Group, "The right pane, active").is_some());
    assert_eq!(stage.window.path(), Some("/home/Work"));
    stage.key_with("\\", COMMAND);
    stage.settle();
    assert_eq!(names(&stage), ["Disk", "home", "Work"]);
}

#[test]
fn tab_passes_the_columns_beside_the_active_one() {
    let mut stage = deep("/home/Work/2026");
    let own = stage.ui.focused();
    for _ in 0..60 {
        stage.key("tab");
        let label = focused(&stage);
        assert!(
            !["Disk", "home", "Work"].contains(&&label[..]) || {
                stage.node(Role::List, &label).map(|n| n.id) != stage.ui.focused()
            }
        );
        if stage.ui.focused() == own {
            assert_eq!(stage.window.path(), Some("/home/Work/2026"));
            return;
        }
    }
    panic!("it never comes back to the files");
}

#[test]
fn a_screen_reader_enters_the_column_that_it_focuses() {
    let mut stage = deep("/home/Work/2026");
    let home = column(&stage, "home").id;
    stage.ui.focus(home);
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(selected(&stage, "home"), ["Work"]);
}

#[test]
fn a_held_arrow_asks_for_few_of_the_folders_that_it_passes() {
    let mut stage = deep("/home");
    stage.change("/many", |names| {
        *names = (0..100).map(|i| format!("folder {i:02}/")).collect();
    });
    stage.window.visit("/many");
    stage.settle();
    let mut lists = 0;
    for _ in 0..50 {
        stage.send_key("down");
        stage.frame();
        while let Some(request) = stage.window.next_list() {
            lists += 1;
            let folder = folder("/x", &[]);
            stage
                .window
                .listed(&mut stage.ui, request.ticket, Ok(folder));
        }
    }
    assert!((5..=10).contains(&lists), "{lists} in 0.8 seconds");
    stage.frame();
    wait(&mut stage, Duration::from_millis(100));
    assert_eq!(names(&stage).len(), 3, "the last one is asked for");
}

#[test]
fn files_of_many_folders_are_a_list() {
    let mut stage = deep("/home/Work");
    stage.window.visit("tag:Red");
    stage.frame();
    let request = stage.window.next_list().expect("the list of the tag");
    let trail = vec![Crumb {
        label: "Red".into(),
        path: "tag:Red".into(),
    }];
    let listed = Folder {
        parents: ["/home", "/home/Work"]
            .map(|path| Arc::new(path.into()))
            .to_vec(),
        trail,
        ..folder("/", &["Photos/".into(), "notes.txt".into()])
    };
    let ticket = request.ticket;
    stage.window.listed(&mut stage.ui, ticket, Ok(listed));
    stage.settle();
    assert_eq!(names(&stage), ["Files"]);
    for text in ["Where", "Modified", "Size"] {
        assert!(stage.has_text(text), "{text}");
    }
    stage.click("Photos");
    assert_eq!(names(&stage), ["Files"]);
    assert_eq!(stage.window.file_view().mode, Mode::Columns);
    stage.window.visit("/home/Photos");
    stage.settle();
    assert_eq!(names(&stage), ["Disk", "home", "Photos"]);
}

#[test]
fn another_theme_and_other_rows_keep_the_columns() {
    let mut stage = deep("/home/Work/2026");
    let light = View {
        theme: Theme::Light,
        ..View::default()
    };
    stage.window.set_view(&mut stage.ui, light);
    stage.settle();
    assert_eq!(names(&stage), ["Disk", "home", "Work", "2026"]);
    let height = |stage: &Stage| stage.tile("Photos").bounds.h;
    let before = height(&stage);
    stage.open_view_panel();
    stage.click("Roomy");
    stage.key("escape");
    assert!(height(&stage) > before);
    assert_eq!(
        stage.window.file_view(),
        FileView {
            mode: Mode::Columns,
            row: oryn_ui::RowHeight::Roomy,
            ..FileView::default()
        }
    );
}

#[test]
fn an_archive_opens_as_the_next_column() {
    let mut stage = deep("/home/Work");
    stage.change("/home/Work", |names| names.push("old.zip".into()));
    let inner = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    stage.disk.extend([
        ("/home/Work/old.zip", inner(&["in/", "read.me"])),
        ("/home/Work/old.zip/in", inner(&["deep.txt"])),
    ]);
    stage.click("old.zip");
    assert_eq!(names(&stage).last().map(String::as_str), Some("Work"));
    stage.key("right");
    assert_eq!(stage.window.path(), Some("/home/Work/old.zip"));
    assert_eq!(names(&stage), ["Disk", "home", "Work", "old.zip"]);
    assert_eq!(selected(&stage, "Work"), ["old.zip"]);
    stage.click("in");
    assert_eq!(tiles(&stage, "in"), ["deep.txt"]);
    stage.key("left");
    assert_eq!(stage.window.path(), Some("/home/Work"));
}

#[test]
fn new_files_are_selected_in_the_active_column() {
    let mut stage = deep("/home/Work");
    let made = oryn_ui::Selected {
        folder: "/home/Work".into(),
        names: vec!["New/".into()],
    };
    let made = oryn_ui::Selected {
        names: vec!["New".into()],
        ..made
    };
    stage.disk.push(("/home/Work/New", Vec::new()));
    let outcome = Outcome {
        words: "Made".into(),
        made: Some(made),
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.change("/home/Work", |names| names.push("New/".into()));
    assert_eq!(selected(&stage, "Work"), ["New"]);
    assert_eq!(names(&stage).last().map(String::as_str), Some("New"));
}

#[test]
fn the_dates_stand_under_their_title_when_the_list_comes_back_in_another_folder() {
    let mut stage = deep("/home/Work");
    stage.key_with("\\", COMMAND);
    stage.click("2026");
    stage.key("right");
    stage.key_with("1", COMMAND);
    stage.settle();
    let list = column(&stage, "2026, files on the left");
    let mut tree = stage.ui.access_tree().into_iter();
    let title = tree.find(|n| n.label == "Modified" && n.parent == list.parent);
    let file = stage.tiles_in(&list).pop().expect("a file");
    let date = stage.ui.bounds(stage.ui.children(file.id)[1]);
    let left = |bounds: Option<Rect>| bounds.expect("it is laid out").x;
    assert_eq!(left(date), left(title.map(|n| n.bounds)));
}
