use organza::{EditCommand, KeyModifiers, Role};
use oryn_ui::Mode;

use crate::stage::Stage;

const KEYS: [&str; 4] = match cfg!(target_os = "macos") {
    true => ["cmd-alt-s", "cmd-alt-shift-s", "cmd-alt-e", "cmd-alt-i"],
    false => ["alt-s", "alt-d", "alt-e", "alt-i"],
};

fn stage(mode: Mode) -> Stage {
    let mut stage = Stage::new(mode);
    stage.change("/home", |all| {
        *all = ["Art.png/", "a.PNG", "b.txt", "c.png", "d.tar.gz", "e"]
            .map(String::from)
            .into();
    });
    stage
}

fn files(stage: &Stage) -> Vec<String> {
    let tree = stage.ui.access_tree().into_iter();
    let items = tree.filter(|n| n.role == Role::ListItem && n.selected && n.label != "home");
    items.map(|n| n.label).collect()
}

fn press(stage: &mut Stage, key: &str) {
    let key: organza::Key = key.parse().expect("a key");
    stage.key_with(&key.name, key.modifiers());
    stage.settle();
}

fn mask(stage: &mut Stage, words: &str) {
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text(words);
}

fn says(stage: &Stage, words: &str) -> bool {
    stage.node(Role::Status, words).is_some()
}

#[test]
fn files_that_are_not_side_by_side_are_marked_with_the_keys() {
    for (mode, key) in [
        (Mode::List, "space"),
        (Mode::Grid, "space"),
        (Mode::Columns, "space"),
    ] {
        let mut stage = stage(mode);
        stage.click("a.PNG");
        stage.key(key);
        assert_eq!(files(&stage), ["a.PNG"]);
        assert!(says(&stage, "b.txt, not selected"));
        stage.key(if mode == Mode::Grid { "right" } else { "down" });
        assert_eq!(files(&stage), ["a.PNG"]);
        stage.key(key);
        assert_eq!(files(&stage), ["a.PNG", "c.png"]);
        stage.key_with(
            "end",
            KeyModifiers {
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(files(&stage), ["a.PNG", "c.png", "d.tar.gz", "e"]);
        assert!(says(&stage, "e, selected"));
        stage.key("escape");
        stage.key("home");
        assert_eq!(files(&stage), ["Art.png"]);
    }
}

#[test]
fn the_first_key_marks_the_first_file_and_the_last_file_can_be_unmarked() {
    let mut stage = stage(Mode::List);
    stage.key("space");
    assert_eq!(stage.selected(), ["Art.png"]);
    stage.key("end");
    stage.key("space");
    assert_eq!(stage.selected(), ["Art.png", "e"]);
    stage.key("space");
    assert_eq!(stage.selected(), ["Art.png"]);
    stage.change("/home", |all| all.push("b.new".into()));
    stage.window.changed("/home");
    stage.settle();
    stage.key("up");
    assert_eq!(stage.selected(), ["Art.png"]);
}

#[test]
fn a_pattern_selects_and_deselects_what_is_shown() {
    let mut stage = stage(Mode::List);
    stage.click("b.txt");
    press(&mut stage, KEYS[0]);
    assert!(stage.node(Role::Dialog, "Select by a pattern").is_some());
    assert!(stage.has_text("1 item fits"));
    mask(&mut stage, "x*");
    assert!(stage.has_text("0 items fit"));
    stage.key("enter");
    assert!(stage.node(Role::Dialog, "Select by a pattern").is_some());
    mask(&mut stage, " *.png ");
    assert!(stage.has_text("3 items fit"));
    stage.key("enter");
    assert_eq!(stage.selected(), ["Art.png", "a.PNG", "b.txt", "c.png"]);
    press(&mut stage, KEYS[1]);
    mask(&mut stage, "a");
    assert!(stage.has_text("2 items fit"));
    stage.click("Deselect");
    assert_eq!(stage.selected(), ["b.txt", "c.png"]);
    press(&mut stage, KEYS[1]);
    mask(&mut stage, "");
    assert!(stage.has_text("0 items fit"));
    stage.key("escape");
    assert_eq!(stage.selected(), ["b.txt", "c.png"]);
}

#[test]
fn what_the_filter_leaves_out_is_never_selected() {
    let mut stage = stage(Mode::List);
    press(&mut stage, "cmd-f");
    stage.type_text("a");
    stage.key("enter");
    press(&mut stage, KEYS[3]);
    assert_eq!(stage.selected(), ["a.PNG", "d.tar.gz"]);
    press(&mut stage, KEYS[0]);
    mask(&mut stage, "*");
    assert!(stage.has_text("3 items fit"));
}

#[test]
fn the_same_extension_selects_files_and_no_folders() {
    let mut stage = stage(Mode::List);
    for name in ["Art.png", "e"] {
        stage.click(name);
        press(&mut stage, KEYS[2]);
        assert_eq!(stage.selected(), [name]);
    }
    stage.click("c.png");
    press(&mut stage, KEYS[2]);
    assert_eq!(stage.selected(), ["a.PNG", "c.png"]);
    press(&mut stage, KEYS[3]);
    assert_eq!(stage.selected(), ["Art.png", "b.txt", "d.tar.gz", "e"]);
}

#[test]
fn a_space_in_the_search_is_a_space() {
    let mut stage = stage(Mode::List);
    stage.click("b.txt");
    press(&mut stage, "cmd-f");
    assert!(!stage.key_with("space", KeyModifiers::default()));
    assert_eq!(stage.selected(), ["b.txt"]);
}
