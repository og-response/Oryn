use organza::{AccessValue, Role};
use organza_files::SortKey;
use oryn_ui::{Mode, Outcome, Went};

use crate::stage::Stage;

fn go(stage: &mut Stage, path: &str) -> Mode {
    stage.window.visit(path);
    stage.settle();
    shown(stage)
}

fn shown(stage: &mut Stage) -> Mode {
    stage.open_view_panel();
    let on = |mode: &str| stage.button(mode).value == AccessValue::Toggled(true);
    let mode = match (on("List"), on("Grid")) {
        (true, _) => Mode::List,
        (_, true) => Mode::Grid,
        _ => Mode::Columns,
    };
    stage.key("escape");
    stage.settle();
    mode
}

fn choose(stage: &mut Stage, choices: &[&str]) {
    stage.open_view_panel();
    choices.iter().for_each(|choice| stage.click(choice));
    stage.key("escape");
    stage.settle();
}

#[test]
fn a_folder_keeps_its_own_view_and_goes_back_to_that_of_all() {
    let mut stage = Stage::new(Mode::List);
    choose(&mut stage, &["This folder", "Grid", "Date"]);
    assert_eq!(stage.window.file_view().mode, Mode::List);
    assert_eq!(go(&mut stage, "/home/Work"), Mode::List);
    assert_eq!(go(&mut stage, "/home"), Mode::Grid);
    let own = stage.window.folder_views().all();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].1.sort.key, SortKey::Modified);
    choose(&mut stage, &["All folders"]);
    assert_eq!(shown(&mut stage), Mode::List);
    assert!(stage.window.folder_views().all().is_empty());
}

#[test]
fn a_view_for_all_folders_leaves_those_with_their_own() {
    let mut stage = Stage::new(Mode::List);
    choose(&mut stage, &["This folder"]);
    go(&mut stage, "/home/Work");
    choose(&mut stage, &["Grid"]);
    assert_eq!(go(&mut stage, "/many"), Mode::Grid);
    assert_eq!(go(&mut stage, "/home"), Mode::List);
}

#[test]
fn each_tab_shows_its_folder_as_it_is_kept() {
    let mut stage = Stage::new(Mode::List);
    choose(&mut stage, &["This folder", "Grid"]);
    stage.send_key("cmd-t");
    stage.settle();
    assert_eq!(go(&mut stage, "/home/Work"), Mode::List);
    stage.send_key("cmd-w");
    stage.settle();
    assert_eq!(shown(&mut stage), Mode::Grid);
}

#[test]
fn a_folder_that_moves_takes_its_view_along() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "/home/Work");
    choose(&mut stage, &["This folder"]);
    let went = Went {
        from: "/home/Work".into(),
        to: "/home/Job".into(),
        thrown: false,
    };
    let outcome = Outcome {
        went: vec![went],
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    let own = stage.window.folder_views().all();
    assert_eq!(own[0].0, std::path::Path::new("/home/Job"));
}

#[test]
fn what_was_kept_is_there_in_a_new_window_and_the_command_lets_it_go() {
    let mut stage = Stage::new(Mode::List);
    choose(&mut stage, &["This folder", "Grid"]);
    let kept = stage.window.folder_views();
    let mut next = Stage::new(Mode::List);
    next.window.set_folder_views(kept);
    go(&mut next, "/home/Work");
    assert_eq!(go(&mut next, "/home"), Mode::Grid);
    next.send_key("cmd-shift-p");
    next.settle();
    next.type_text("keep a view for this");
    next.settle();
    next.key("enter");
    next.settle();
    assert_eq!(shown(&mut next), Mode::List);
    assert!(next.node(Role::Group, "View for").is_none());
}
