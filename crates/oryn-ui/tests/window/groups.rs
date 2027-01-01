use organza::{AccessValue, Role};
use oryn_ui::Mode;

use crate::stage::Stage;

const NAMES: [&str; 6] = [
    "Отпуск.JPG",
    "clip.mp4",
    "letter.pdf",
    "main.rs",
    "notes",
    "photo.png",
];

fn stage(mode: Mode) -> Stage {
    let mut stage = Stage::new(mode);
    stage
        .disk
        .push(("/mixed", NAMES.map(String::from).to_vec()));
    stage.window.visit("/mixed");
    stage.settle();
    stage
}

fn run(stage: &mut Stage, command: &str) {
    stage.send_key("cmd-shift-p");
    stage.settle();
    stage.type_text(command);
    stage.settle();
    stage.key("enter");
    stage.settle();
}

fn turn_on(stage: &mut Stage) {
    run(stage, "buttons for types");
    assert!(stage.node(Role::Group, "Show only these types").is_some());
}

fn turn(stage: &mut Stage, label: &str) -> Vec<String> {
    stage.click(label);
    stage.settle();
    let mut tiles = stage.tiles();
    tiles.sort();
    tiles
}

#[test]
fn a_type_leaves_only_its_files_and_another_adds_its_own() {
    let mut stage = stage(Mode::List);
    assert!(stage.node(Role::Button, "Pictures").is_none());
    turn_on(&mut stage);
    assert_eq!(turn(&mut stage, "Videos"), ["clip.mp4"]);
    assert_eq!(stage.button("Videos").value, AccessValue::Toggled(true));
    let both = ["clip.mp4", "photo.png", "Отпуск.JPG"];
    assert_eq!(turn(&mut stage, "Pictures"), both);
    turn(&mut stage, "Videos");
    assert_eq!(turn(&mut stage, "Pictures").len(), NAMES.len());
}

#[test]
fn a_type_that_is_not_here_is_told_and_hiding_the_buttons_shows_all() {
    let mut stage = stage(Mode::Grid);
    turn_on(&mut stage);
    assert!(turn(&mut stage, "Archives").is_empty());
    assert!(stage.has_text("No files of these types are here"));
    run(&mut stage, "buttons for types");
    assert!(stage.node(Role::Button, "Archives").is_none());
    assert_eq!(stage.tiles().len(), NAMES.len());
}

#[test]
fn a_type_and_a_text_both_have_to_fit_and_nothing_out_of_sight_is_selected() {
    let mut stage = stage(Mode::List);
    turn_on(&mut stage);
    stage.click("letter.pdf");
    stage.settle();
    turn(&mut stage, "Pictures");
    assert!(stage.selected().is_empty());
    stage.send_key("cmd-f");
    stage.type_text("от");
    stage.settle();
    stage.settle();
    assert_eq!(stage.tiles(), ["photo.png", "Отпуск.JPG"][1..]);
}

#[test]
fn a_new_file_keeps_to_the_types_and_another_folder_starts_with_all() {
    let mut stage = stage(Mode::List);
    turn_on(&mut stage);
    turn(&mut stage, "Documents");
    stage.change("/mixed", |names| {
        names.extend(["new.docx".into(), "new.zip".into()]);
    });
    stage.settle();
    assert_eq!(stage.tiles(), ["letter.pdf", "new.docx"]);
    stage.window.visit("/home");
    stage.settle();
    assert_eq!(stage.button("Documents").value, AccessValue::Toggled(false));
    assert!(!stage.tiles().is_empty());
}

#[test]
fn the_view_panel_has_the_choice() {
    let mut stage = stage(Mode::List);
    stage.open_view_panel();
    let choice = stage.node(Role::Group, "Buttons for types").unwrap();
    stage.click_at(organza::Point {
        x: choice.bounds.x + choice.bounds.w - 12.,
        y: choice.bounds.y + choice.bounds.h / 2.,
    });
    stage.settle();
    assert!(stage.window.file_view().groups);
}

#[test]
fn in_a_narrow_pane_every_button_is_in_reach_and_the_other_pane_has_none() {
    let mut stage = stage(Mode::List);
    run(&mut stage, "two panes or one");
    turn_on(&mut stage);
    let pane = stage.files().bounds;
    for label in [
        "Folders",
        "Pictures",
        "Videos",
        "Sound",
        "Documents",
        "Archives",
    ] {
        let tree = stage.ui.access_tree().into_iter();
        let named = tree.filter(|n| n.role == Role::Button && n.label == label);
        let buttons: Vec<_> = named.collect();
        assert_eq!(buttons.len(), 1, "{label}");
        let bounds = buttons[0].bounds;
        assert!(bounds.x + bounds.w <= pane.x + pane.w, "{label}");
        assert!(bounds.y + bounds.h <= pane.y, "{label}");
    }
}
