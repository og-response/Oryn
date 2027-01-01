//! The pictures of files, in the grid and in the details.

use organza::{Event, Role, point};
use oryn_ui::Mode;

use crate::stage::{COMMAND, Stage, picture};

#[test]
fn pictures_are_asked_for_only_when_they_are_in_view() {
    let mut stage = Stage::at(Mode::Grid, "/home/Photos");
    let mut asked = Vec::new();
    while let Some(request) = stage.window.next_picture() {
        assert_eq!(request.folder, "/home/Photos".into());
        assert_eq!(
            (request.width, request.height),
            (224, 152),
            "in pixels, not in points"
        );
        asked.push(request);
    }
    let names: Vec<_> = asked.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(names, ["one.jpg", "two.jpg"]);
    stage
        .window
        .pictured(&mut stage.ui, asked[0].ticket, picture());
    assert!(
        stage.window.next_picture().is_none(),
        "none is asked for twice"
    );
}

#[test]
fn a_change_leaves_the_pictures_of_the_other_files_and_what_the_window_said() {
    let mut stage = Stage::at(Mode::Grid, "/home/Photos");
    assert_eq!(stage.make_pictures().len(), 2);
    stage.window.visit("/nowhere");
    stage.settle();
    assert!(stage.has_text("No such folder"));
    stage.change("/home/Photos", |names| names.push("three.jpg".into()));
    assert_eq!(stage.tiles(), ["one.jpg", "three.jpg", "two.jpg"]);
    assert_eq!(stage.make_pictures(), ["three.jpg 224x152"]);
    assert!(stage.has_text("No such folder"), "it is not read yet");
}

#[test]
fn another_view_keeps_the_preview_and_the_list_has_no_other_pictures() {
    let mut stage = Stage::new(Mode::Grid);
    stage.click("a.jpg");
    assert_eq!(stage.make_pictures(), ["a.jpg 454x302", "a.jpg 224x152"]);
    assert_eq!(stage.pictures(), 2);
    stage.key_with("1", COMMAND);
    assert!(stage.make_pictures().is_empty());
    assert_eq!(stage.pictures(), 1);
    stage.key_with("2", COMMAND);
    assert_eq!(stage.make_pictures(), ["a.jpg 224x152"]);
    assert_eq!(stage.pictures(), 2);
}

#[test]
fn a_preview_is_made_only_while_the_details_have_room() {
    let mut stage = Stage::new(Mode::List);
    stage.ui.set_viewport(organza::size(900., 700.), 2.);
    stage.settle();
    stage.click("a.jpg");
    assert!(stage.make_pictures().is_empty());
    stage.click("Hide sidebar");
    assert_eq!(stage.make_pictures(), ["a.jpg 454x302"]);
    stage.click("Show sidebar");
    stage.click("Work");
    stage.click("a.jpg");
    assert!(stage.make_pictures().is_empty());
}

#[test]
fn a_preview_for_the_screen_before_is_not_shown_after_another_view() {
    let mut stage = Stage::new(Mode::Grid);
    stage.click("a.jpg");
    let asked = stage.window.next_picture().expect("the preview");
    stage.ui.set_viewport(stage.ui.viewport(), 1.);
    // Both come before the next frame.
    stage.send_key("cmd-1");
    let ui = &mut stage.ui;
    stage.window.pictured(ui, asked.ticket, picture());
    assert_eq!(stage.pictures(), 0);
    assert_eq!(stage.make_pictures(), ["a.jpg 227x151"]);
    assert_eq!(stage.pictures(), 1);
}

#[test]
fn another_screen_gets_pictures_in_its_own_pixels() {
    let mut stage = Stage::at(Mode::Grid, "/home/Photos");
    stage.click("one.jpg");
    let sharp = ["one.jpg 454x302", "one.jpg 224x152", "two.jpg 224x152"];
    assert_eq!(stage.make_pictures(), sharp);
    stage.ui.set_viewport(stage.ui.viewport(), 1.);
    stage.settle();
    assert_eq!(stage.pictures(), 3, "they stay until the others come");
    let plain = ["one.jpg 227x151", "one.jpg 112x76", "two.jpg 112x76"];
    assert_eq!(stage.make_pictures(), plain);
    assert_eq!(stage.pictures(), 3);
}

#[test]
fn a_drag_of_the_slider_has_few_pictures_made_again() {
    let mut stage = Stage::at(Mode::Grid, "/home/Photos");
    stage.make_pictures();
    stage.key_with("2", COMMAND);
    assert!(stage.make_pictures().is_empty(), "it was the grid before");
    stage.open_view_panel();
    let slider = stage.node(Role::Slider, "Icon size").expect("the slider");
    let (left, y) = (slider.bounds.x, slider.bounds.center().y);
    stage.press(point(left, y));
    let mut made = 0;
    for x in 0..=slider.bounds.w as i32 {
        let pos = point(left + x as f32, y);
        stage.ui.dispatch(Event::MouseMove { pos });
        stage.settle();
        made += stage.make_pictures().len();
        assert_eq!(stage.pictures(), 2);
    }
    assert!(stage.window.file_view().icon > 210.);
    assert_eq!(made, 2 * 6, "from 64 to 220 points in steps of 28");
}

#[test]
fn a_folder_that_keeps_changing_has_each_picture_made_once() {
    let mut stage = Stage::at(Mode::Grid, "/home/Photos");
    let asked: Vec<_> = std::iter::from_fn(|| stage.window.next_picture()).collect();
    for i in 0..5 {
        stage.change("/home/Photos", |names| names.push(format!("part {i}")));
        assert!(stage.window.next_picture().is_none(), "they are being made");
    }
    for request in asked {
        let window = &mut stage.window;
        window.pictured(&mut stage.ui, request.ticket, picture());
    }
    stage.frame();
    assert_eq!(stage.pictures(), 2);
}

#[test]
fn a_folder_and_a_file_out_of_view_have_no_picture_made() {
    let mut stage = Stage::at(Mode::Grid, "/home/Photos");
    stage.key_with("f", COMMAND);
    stage.type_text("nothing");
    assert!(stage.make_pictures().is_empty());
    stage.key("escape");
    stage.change("/home/Photos", |names| names.push("shots.png/".into()));
    stage.click("shots.png");
    assert_eq!(
        stage.make_pictures(),
        ["one.jpg 224x152", "two.jpg 224x152"]
    );
}

#[test]
fn closing_a_tab_behind_leaves_the_pictures_in_front() {
    let mut stage = Stage::at(Mode::Grid, "/home/Work");
    stage.key_with("t", COMMAND);
    stage.window.visit("/home/Photos");
    stage.settle();
    assert_eq!(stage.make_pictures().len(), 2);
    stage.click("Close Work");
    assert!(stage.make_pictures().is_empty());
    assert_eq!(stage.pictures(), 2);
}
