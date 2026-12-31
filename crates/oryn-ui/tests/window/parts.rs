use organza::{EditCommand, Role};
use oryn_ui::{Mode, Work};

use crate::history::says;
use crate::stage::Stage;

fn stage() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |all| {
        *all = ["Films/", "a.mkv.001", "b.mkv"].map(String::from).into();
    });
    stage
}

fn is_open(stage: &Stage) -> bool {
    stage.node(Role::Dialog, "Split b.mkv").is_some()
}

fn size(stage: &mut Stage, words: &str) {
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text(words);
}

#[test]
fn a_file_is_split_into_parts_of_the_size_that_is_typed() {
    let mut stage = stage();
    stage.pick("b.mkv", "Split into parts…");
    assert!(is_open(&stage));
    assert!(stage.is_on("10 MB") && !stage.is_on("FAT32"));
    assert!(stage.has_text("The whole file fits into one part."));
    stage.key("enter");
    assert!(is_open(&stage) && stage.window.next_work().is_none());
    for (typed, words) in [
        ("some", "Type a size such as 700 MB."),
        ("0", "A part needs at least 1 byte."),
        ("2 kB", "2 parts"),
    ] {
        size(&mut stage, typed);
        assert!(stage.has_text(words), "{words}");
    }
    stage.click("FAT32");
    assert!(stage.is_on("FAT32") && !stage.is_on("10 MB"));
    size(&mut stage, "1000");
    assert!(stage.has_text("3 parts"));
    stage.click("Split");
    let file = "/home/b.mkv".into();
    let right = Work::Split { file, size: 1000 };
    assert_eq!(stage.window.next_work(), Some(right));
    assert!(!is_open(&stage));
}

#[test]
fn only_a_first_part_offers_to_join() {
    let mut stage = stage();
    for (name, splits, joins) in [
        ("Films", false, false),
        ("b.mkv", true, false),
        ("a.mkv.001", true, true),
    ] {
        let items = stage.menu_of(name);
        stage.key("escape");
        let has = |item: &str| items.contains(&item.into());
        assert_eq!(has("Split into parts…"), splits, "{name}");
        assert_eq!(has("Join the parts"), joins, "{name}");
    }
    stage.pick("a.mkv.001", "Join the parts");
    let right = Work::Join("/home/a.mkv.001".into());
    assert_eq!(stage.window.next_work(), Some(right));
}

#[test]
fn a_key_that_fits_no_file_says_what_to_select() {
    let mut stage = stage();
    let keys = [("SplitFile", "f9"), ("JoinFiles", "f10")];
    let keys = keys.map(|(id, key)| (format!("oryn::{id}"), vec![key.to_string()]));
    (stage.window).set_shortcuts(&mut stage.ui, keys.into(), None);
    stage.click("Films");
    stage.key("f9");
    assert!(says(&stage, "Select one file to split"));
    stage.click("b.mkv");
    stage.key("f10");
    let words = "Select the first part, the one whose name ends in .001";
    assert!(says(&stage, words) && stage.window.next_work().is_none());
}
