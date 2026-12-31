use organza::{Event, Role, point};
use oryn_ui::{Mode, Place, Setting, Settings, Spring, Work};

use crate::drag::{asked, drag, inside, label, let_go, put};
use crate::stage::{SHIFT, Stage};

const SOON: u64 = 600;
const DELAY: u64 = 720;

fn hold_over(stage: &mut Stage, file: &str, folder: &str) -> organza::Point {
    let (from, to) = (stage.middle(file), stage.middle(folder));
    drag(stage, from, to);
    to
}

fn go(stage: &mut Stage, pos: organza::Point) {
    stage.ui.dispatch(Event::MouseMove { pos });
    stage.settle();
}

#[test]
fn a_folder_opens_under_the_files_and_takes_them() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        hold_over(&mut stage, "b.txt", "Photos");
        stage.wait(SOON);
        assert_eq!(stage.window.path(), Some("/home"), "not yet");
        assert!(stage.ui.next_wake().is_some());
        stage.wait(DELAY);
        assert_eq!(stage.window.path(), Some("/home/Photos"));
        assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
        let files = stage.files().bounds;
        let free = point(files.center().x, files.bottom() - 20.);
        go(&mut stage, free);
        assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Photos"));
        stage.ui.set_modifiers(SHIFT);
        let_go(&mut stage, free);
        let there = Place::At("/home/Photos".into());
        assert_eq!(asked(&mut stage), put(&["/home/b.txt"], there, true));
        assert_eq!(label(&stage), None);
    }
}

#[test]
fn the_way_back_opens_too_and_another_folder_is_next() {
    let mut stage = Stage::new(Mode::List);
    hold_over(&mut stage, "b.txt", "Photos");
    stage.wait(DELAY);
    let home = stage.button("home").bounds.center();
    go(&mut stage, home);
    assert_eq!(label(&stage), None, "it is from there");
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home"));
    let work = stage.middle("Work");
    go(&mut stage, work);
    let_go(&mut stage, work);
    let right = put(&["/home/b.txt"], inside("/home", "Work"), false);
    assert_eq!(asked(&mut stage), right);
}

#[test]
fn a_place_in_the_sidebar_opens_once() {
    let mut stage = Stage::at(Mode::List, "/home/Photos");
    let place = stage.button("Home").bounds.center();
    let from = stage.middle("one.jpg");
    drag(&mut stage, from, place);
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home"));
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home"));
}

#[test]
fn a_folder_does_not_open_for_itself_nor_when_it_is_turned_off() {
    let mut stage = Stage::new(Mode::List);
    let at = stage.middle("Photos");
    drag(&mut stage, at, point(at.x + 9., at.y));
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home"));
    let_go(&mut stage, at);

    let spring = Spring::Never;
    stage.window.set_settings(
        &mut stage.ui,
        Settings {
            spring,
            ..Settings::default()
        },
        None,
    );
    hold_over(&mut stage, "b.txt", "Photos");
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home"));
}

#[test]
fn files_of_another_application_open_a_folder_too() {
    let mut stage = Stage::new(Mode::List);
    let to = stage.middle("Photos");
    let files = ["/else/x.txt".into()];
    stage.ui.files_over(to, &files);
    stage.settle();
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home/Photos"));
}

#[test]
fn in_columns_the_folder_opens_beside_the_files() {
    let mut stage = Stage::new(Mode::Columns);
    hold_over(&mut stage, "b.txt", "Photos");
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home/Photos"));
    let to = stage.middle("one.jpg");
    go(&mut stage, to);
    assert_eq!(label(&stage).as_deref(), Some("Copy b.txt to Photos"));
    let_go(&mut stage, to);
    let there = Place::At("/home/Photos".into());
    assert_eq!(asked(&mut stage), put(&["/home/b.txt"], there, false));
}

#[test]
fn a_press_beside_the_files_drags_nothing() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    let files = stage.files().bounds;
    let free = point(files.center().x, files.bottom() - 20.);
    let to = stage.middle("Photos");
    drag(&mut stage, free, to);
    stage.wait(DELAY);
    assert_eq!(stage.window.path(), Some("/home"));
    let_go(&mut stage, to);
    assert_eq!(asked(&mut stage), None);
}

#[test]
fn how_long_it_takes_is_a_setting() {
    let mut stage = Stage::new(Mode::List);
    stage.show_settings(Settings::default());
    stage.show_section("Files");
    let menu = stage.node(Role::PopUpButton, "Open folders while dragging");
    stage.click_at(menu.expect("the menu").bounds.center());
    let item = stage.node(Role::MenuItem, "After 1.2 seconds");
    stage.click_at(item.expect("the item").bounds.center());
    let set = Some(Work::Set(Setting::Spring(Spring::Long)));
    assert_eq!(asked(&mut stage), set);
}
