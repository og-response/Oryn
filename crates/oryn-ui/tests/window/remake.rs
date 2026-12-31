use organza::{AccessNode, AccessValue, EditCommand, Motion, Role};
use oryn_ui::{Mode, PictureFormat, Remake, Selected, Work};

use crate::history::says;
use crate::stage::{COMMAND, Stage};

const ITEM: &str = "Resize and convert…";
const STRIP: &str = "Remove the place and the camera data";

fn stage() -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |all| {
        *all = ["Trip/", "a.jpg", "b.PNG", "c.txt"]
            .map(String::from)
            .into();
    });
    stage
}

fn is_open(stage: &Stage) -> bool {
    let title = "Resize and convert 2 pictures";
    stage.node(Role::Dialog, title).is_some()
}

fn asked(stage: &mut Stage) {
    stage.click("a.jpg");
    stage.click_with("b.PNG", COMMAND);
    stage.pick("a.jpg", ITEM);
    assert!(is_open(stage));
}

fn tick_box(stage: &Stage, start: &str) -> AccessNode {
    let mut tree = stage.ui.access_tree().into_iter();
    let found = tree.find(|n| n.role == Role::CheckBox && n.label.starts_with(start));
    found.expect("the box")
}

fn tick(stage: &mut Stage, start: &str) {
    let middle = tick_box(stage, start).bounds.center();
    stage.click_at(middle);
}

fn work(how: Remake) -> Option<Work> {
    Some(Work::Remake {
        files: Selected {
            folder: "/home".into(),
            names: vec!["a.jpg".into(), "b.PNG".into()],
        },
        how,
    })
}

#[test]
fn pictures_get_the_size_and_the_format_that_are_chosen() {
    let mut stage = stage();
    asked(&mut stage);
    assert!(stage.is_on("1920") && stage.is_on("As it is") && stage.is_on("85%"));
    assert_eq!(tick_box(&stage, STRIP).value, AccessValue::Toggled(true));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), work(Remake::default()));
    assert!(!is_open(&stage));

    asked(&mut stage);
    stage.click("2560");
    assert!(stage.is_on("2560") && !stage.is_on("1920"));
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text("800x600");
    assert!(!stage.is_on("2560"));
    stage.click("WebP");
    stage.click("95%");
    tick(&mut stage, STRIP);
    tick(&mut stage, "Replace the originals");
    stage.click("Resize and convert");
    let how = Remake {
        fit: Some((800, 600)),
        format: Some(PictureFormat::WebP),
        quality: 95,
        strip: false,
        replace: true,
    };
    assert_eq!(stage.window.next_work(), work(how));
}

#[test]
fn a_wrong_size_and_a_change_of_nothing_are_not_done() {
    let mut stage = stage();
    asked(&mut stage);
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text("some");
    assert!(stage.has_text("Type a size such as 1920 or 1920×1080."));
    stage.key("enter");
    assert!(is_open(&stage) && stage.window.next_work().is_none());
    stage.ui.edit(EditCommand::SelectAll);
    stage.ui.edit(EditCommand::Delete(Motion::Left));
    stage.settle();
    assert!(!stage.has_text("Nothing would change."));
    tick(&mut stage, STRIP);
    assert!(stage.has_text("Nothing would change."));
}

#[test]
fn only_pictures_are_offered_to_it() {
    let mut stage = stage();
    for (name, offered) in [("Trip", false), ("a.jpg", true), ("c.txt", false)] {
        let items = stage.menu_of(name);
        stage.key("escape");
        assert_eq!(items.contains(&ITEM.into()), offered, "{name}");
    }
    let keys = [("oryn::ResizePictures".to_string(), vec!["f9".to_string()])];
    (stage.window).set_shortcuts(&mut stage.ui, keys.into(), None);
    stage.click("c.txt");
    stage.key("f9");
    assert!(says(&stage, "Select pictures of one folder"));
}
