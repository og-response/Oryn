//! The files of a folder: selecting, sorting, finding, and the keyboard.

use organza::{AccessValue, EditCommand, PointerButton, Role, point};
use oryn_ui::Mode;

use crate::stage::{COMMAND, SHIFT, Stage};

#[test]
fn a_folder_shows_its_folders_first_and_then_its_files_by_name() {
    for mode in [Mode::List, Mode::Grid] {
        let stage = Stage::new(mode);
        assert_eq!(stage.tiles(), ["Photos", "Work", "a.jpg", "b.txt", "c.pdf"]);
        assert!(stage.has_text("5 items"));
    }
}

#[test]
fn a_click_selects_one_file_command_adds_and_shift_takes_a_range() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Work");
    assert_eq!(stage.selected(), ["Work"]);
    stage.click_with("b.txt", COMMAND);
    assert_eq!(stage.selected(), ["Work", "b.txt"]);
    assert!(
        stage.has_text("2 of 5 selected, 3 KB"),
        "a folder has no size"
    );
    stage.click_with("Work", COMMAND);
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.click("Photos");
    stage.click_with("a.jpg", SHIFT);
    assert_eq!(stage.selected(), ["Photos", "Work", "a.jpg"]);
    let below = stage.middle("c.pdf") + point(0., 200.);
    stage.click_at(below);
    assert!(
        stage.selected().is_empty(),
        "a press on no file clears the selection"
    );
}

#[test]
fn the_arrow_keys_move_the_selection_and_return_opens_a_folder() {
    let mut stage = Stage::new(Mode::List);
    stage.key("down");
    assert_eq!(stage.selected(), ["Photos"]);
    stage.key("down");
    stage.key_with("down", SHIFT);
    assert_eq!(stage.selected(), ["Work", "a.jpg"]);
    stage.key("end");
    assert_eq!(stage.selected(), ["c.pdf"]);
    stage.key("down");
    assert_eq!(
        stage.selected(),
        ["c.pdf"],
        "there is nothing below the last file"
    );
    stage.key("home");
    stage.key("enter");
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn the_arrow_keys_of_the_grid_go_in_both_directions() {
    let mut stage = Stage::new(Mode::Grid);
    stage.key("right");
    stage.key("right");
    assert_eq!(stage.selected(), ["Work"]);
    stage.key("left");
    assert_eq!(stage.selected(), ["Photos"]);
    stage.key_with("a", COMMAND);
    assert_eq!(stage.selected().len(), 5);
    stage.key("escape");
    assert!(stage.selected().is_empty());
}

#[test]
fn a_large_folder_has_nodes_only_for_the_files_near_the_view() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::at(mode, "/many");
        let before = stage.tiles();
        assert!(before.len() < 80, "{} tiles are nodes", before.len());
        assert_eq!(before[0], "file 0.txt");
        stage.scroll(9000.);
        let after = stage.tiles();
        assert_eq!(after.len(), before.len());
        assert!(!after.contains(&before[0]));
        stage.key("end");
        assert_eq!(
            stage.tiles().last().map(String::as_str),
            Some("file 999.txt")
        );
        assert_eq!(stage.selected(), ["file 999.txt"]);
        let (last, files) = (
            stage.tile("file 999.txt").bounds,
            stage.ui.viewport().h - 44.,
        );
        assert!(
            last.y + last.h <= files,
            "the last file is in view, above the status row"
        );
    }
}

#[test]
fn a_selection_out_of_view_is_still_there_when_it_comes_back() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.click("file 3.txt");
    stage.scroll(5000.);
    assert!(stage.selected().is_empty(), "no other file looks selected");
    assert!(stage.has_text("1 of 1,000 selected, 4 KB"));
    stage.scroll(-5000.);
    assert_eq!(stage.selected(), ["file 3.txt"]);
}

#[test]
fn a_column_sorts_and_a_second_click_turns_it_round() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Size");
    let files = |stage: &Stage| stage.tiles()[2..].to_vec();
    assert_eq!(files(&stage), ["b.txt", "a.jpg", "c.pdf"]);
    stage.click("Size");
    assert_eq!(files(&stage), ["c.pdf", "a.jpg", "b.txt"]);
}

#[test]
fn the_search_field_takes_a_pattern_for_the_whole_name() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        stage.key_with("f", COMMAND);
        stage.type_text("*.TXT");
        assert_eq!(stage.tiles(), ["b.txt"]);
        stage.key("enter");
        stage.key_with("a", COMMAND);
        assert!(stage.has_text("1 of 1 selected, 3 KB"));
        stage.key_with("f", COMMAND);
        stage.ui.edit(EditCommand::SelectAll);
        stage.type_text("?.t");
        assert!(stage.tiles().is_empty());
        assert!(stage.has_text("Nothing here matches “?.t”"));
        stage.key("escape");
        assert_eq!(stage.tiles().len(), 5);
    }
}

#[test]
fn the_search_field_filters_and_escape_brings_all_files_back() {
    let mut stage = Stage::new(Mode::Grid);
    assert!(stage.send_key("cmd-f"));
    stage.type_text("JPG");
    assert_eq!(stage.tiles(), ["a.jpg"]);
    stage.type_text("x");
    assert!(stage.tiles().is_empty());
    assert!(stage.has_text("Nothing here matches “JPGx”"));
    stage.key("escape");
    assert_eq!(stage.tiles().len(), 5);
    stage.key("right");
    assert_eq!(
        stage.selected(),
        ["Photos"],
        "the files have the keyboard again"
    );

    // What is typed after Escape is not in the search, with no frame between.
    stage.send_key("cmd-f");
    stage.type_text("JPG");
    stage.send_key("escape");
    stage.ui.edit(EditCommand::Insert("x".into()));
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn a_right_click_selects_the_file_under_it_and_opens_the_menu() {
    let mut stage = Stage::new(Mode::List);
    let at = stage.middle("Photos");
    stage.press_with(PointerButton::Secondary, at);
    assert!(stage.node(Role::Menu, "Selected files").is_some());
    let open = stage.node(Role::MenuItem, "Open").expect("the item").bounds;
    stage.click_at(point(open.x + 10., open.y + 10.));
    assert!(stage.node(Role::Menu, "Selected files").is_none());
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn a_right_click_on_one_of_several_selected_files_keeps_them() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    stage.click_with("b.txt", SHIFT);
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    stage.key("escape");
    assert_eq!(
        stage.selected(),
        ["a.jpg", "b.txt"],
        "Escape closed the menu and nothing else"
    );
}

#[test]
fn the_details_show_one_file_or_the_sum_of_several() {
    let mut stage = Stage::new(Mode::List);
    assert!(stage.has_text("Select a file to see its preview, size and dates."));
    stage.click("c.pdf");
    assert!(stage.node(Role::Heading, "c.pdf").is_some());
    assert!(stage.has_text("5 KB"));
    stage.click_with("b.txt", COMMAND);
    assert!(stage.has_text("2 items selected"));
    assert!(stage.has_text("8 KB in total"));
    stage.click("Photos");
    stage.click_with("Work", COMMAND);
    assert!(stage.has_text("2 items selected"));
    assert!(!stage.has_text("– in total"), "folders have no size");
    stage.click("Details");
    assert!(stage.node(Role::Group, "Details").is_none());
}

#[test]
fn a_screen_reader_can_select_and_open_without_a_mouse() {
    let mut stage = Stage::new(Mode::Grid);
    let photos = stage.tile("Photos");
    assert!(stage.ui.access_press(photos.id));
    stage.settle();
    assert_eq!(stage.selected(), ["Photos"]);
    let open = stage.button("Open");
    assert!(stage.ui.access_press(open.id));
    stage.settle();
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn a_row_takes_a_press_on_the_line_below_it_and_beside_it() {
    let mut stage = Stage::new(Mode::List);
    let work = stage.tile("Work").bounds;
    let line = point(work.x + 50., work.bottom() + 0.5);
    for at in [line, point(work.x - 4., work.y + 10.)] {
        stage.key("escape");
        stage.click_at(at);
        assert_eq!(stage.selected(), ["Work"], "at {at:?}");
    }
}

#[test]
fn a_click_on_a_control_leaves_the_keyboard_with_the_files() {
    let opens = |stage: &mut Stage, what: &str| {
        stage.key("enter");
        assert!(stage.has_text("This folder is empty"), "after {what}");
    };
    for control in ["Size", "Details", "Hide sidebar"] {
        let mut stage = Stage::new(Mode::List);
        stage.click("Work");
        stage.click(control);
        opens(&mut stage, control);
    }
    let mut stage = Stage::new(Mode::List);
    stage.click("Work");
    let button = stage.view_button();
    stage.click_at(button);
    stage.click_at(button);
    opens(&mut stage, "the View panel");

    // The search has the keyboard when it is clicked.
    let nodes = stage.ui.access_tree();
    let search = nodes.iter().find(|n| n.label == "Search");
    stage.click_at(search.expect("the search").bounds.center());
    assert!(stage.ui.focused_input().is_some());

    // Someone without a mouse goes on with the control.
    let mut stage = Stage::new(Mode::List);
    let size = stage.button("Size").id;
    stage.ui.focus_visible(size);
    stage.key("space");
    stage.key("space");
    assert!(stage.window.file_view().sort.descending);
}

#[test]
fn return_in_the_search_goes_on_with_the_files() {
    let mut stage = Stage::new(Mode::List);
    let enter = |stage: &mut Stage| {
        // The text system of a window takes the key and sends this.
        stage.ui.edit(EditCommand::Enter);
        stage.settle();
    };
    stage.click("a.jpg");
    stage.key_with("f", COMMAND);
    enter(&mut stage);
    assert_eq!(stage.selected(), ["a.jpg"], "nothing was searched for");
    stage.key("down");
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.key_with("f", COMMAND);
    stage.type_text("pdf");
    enter(&mut stage);
    assert_eq!(stage.selected(), ["c.pdf"]);
}

#[test]
fn the_files_get_no_keys_behind_a_menu_or_the_view_panel() {
    let unheard = |key: &str, open: fn(&mut Stage)| {
        let mut stage = Stage::new(Mode::List);
        stage.click("Work");
        open(&mut stage);
        assert!(stage.send_key(key), "no menu of the system gets {key}");
        stage.key("escape");
        assert_eq!(stage.selected(), ["Work"], "after {key}");
        assert!(stage.window.folders().eq(["/home"]), "after {key}");
    };
    let menu = |stage: &mut Stage| {
        let at = stage.middle("Work");
        stage.press_with(PointerButton::Secondary, at);
    };
    for key in ["down", "end", "cmd-a", "cmd-up", "cmd-t"] {
        unheard(key, menu);
        unheard(key, Stage::open_view_panel);
    }
    // In the menu it is the key of "Open".
    unheard("enter", Stage::open_view_panel);
}

#[test]
fn the_selected_file_stays_in_view_in_another_order_or_view() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.scroll(9000.);
    let name = stage.tiles()[5].clone();
    stage.click(&name);
    for title in ["Name", "Size", "Modified"] {
        stage.click(title);
        assert!(stage.in_view(&name), "after a click on {title}");
    }
    for view in ["2", "1"] {
        stage.key_with(view, COMMAND);
        assert!(stage.in_view(&name), "after Command-{view}");
    }
    for height in ["Compact", "Roomy"] {
        stage.open_view_panel();
        stage.click(height);
        stage.key("escape");
        assert!(stage.in_view(&name), "with {height} rows");
    }
    stage.key_with("2", COMMAND);
    for share in [0.9, 0.1] {
        stage.open_view_panel();
        let slider = stage.node(Role::Slider, "Icon size").expect("the slider");
        let (left, y) = (slider.bounds.x, slider.bounds.center().y);
        stage.click_at(point(left + slider.bounds.w * share, y));
        stage.key("escape");
        assert!(stage.in_view(&name), "with the slider at {share}");
    }
}

#[test]
fn another_order_or_view_does_not_scroll_to_a_file_the_user_did_not_choose() {
    let all = |stage: &mut Stage| {
        stage.key_with("a", COMMAND);
    };
    let gone = |stage: &mut Stage| {
        stage.key("end");
        stage.change("/many", |names| names.retain(|name| name != "file 999.txt"));
        stage.scroll(-90000.);
    };
    let ways: [fn(&mut Stage); 3] = [
        |stage| {
            stage.key_with("1", COMMAND);
        },
        |stage| stage.click("Size"),
        |stage| {
            stage.open_view_panel();
            let slider = stage.node(Role::Slider, "Icon size").expect("the slider");
            stage.click_at(slider.bounds.center());
            stage.key("escape");
        },
    ];
    for (i, way) in ways.into_iter().enumerate() {
        for choose in [&all as &dyn Fn(&mut Stage), &gone] {
            let mode = if i == 1 { Mode::List } else { Mode::Grid };
            let mut stage = Stage::at(mode, "/many");
            choose(&mut stage);
            assert_eq!(stage.tiles()[0], "file 0.txt");
            way(&mut stage);
            assert_eq!(stage.tiles()[0], "file 0.txt", "way {i}");
        }
    }
}

#[test]
fn more_or_less_room_keeps_the_selected_file_in_view_if_it_was() {
    let mut stage = Stage::at(Mode::Grid, "/many");
    stage.scroll(9000.);
    let name = stage.tiles()[5].clone();
    stage.click(&name);
    for control in ["Hide sidebar", "Details", "Details", "Show sidebar"] {
        stage.click(control);
        assert!(stage.in_view(&name), "after {control}");
    }
    for width in [1300., 900., 700., 1440.] {
        stage.ui.set_viewport(organza::size(width, 700.), 2.);
        stage.settle();
        assert!(stage.in_view(&name), "in a window {width} wide");
    }
    stage.scroll(5000.);
    let first = stage.tiles()[0].clone();
    stage.ui.set_viewport(organza::size(1440., 690.), 2.);
    stage.settle();
    assert_eq!(stage.tiles()[0], first, "the user had scrolled on");
}

#[test]
fn a_screen_reader_hears_the_order_and_the_open_place() {
    let mut stage = Stage::new(Mode::List);
    let told = |stage: &Stage, title: &str| {
        let button = stage.button(title);
        (button.value == AccessValue::Toggled(true), button.help)
    };
    assert_eq!(told(&stage, "Name"), (true, "Ascending".into()));
    assert_eq!(told(&stage, "Size"), (false, String::new()));
    stage.click("Size");
    stage.click("Size");
    assert_eq!(told(&stage, "Size"), (true, "Descending".into()));
    assert_eq!(told(&stage, "Name"), (false, String::new()));
    assert!(told(&stage, "Home").0);
    stage.double_click("Work");
    assert!(!told(&stage, "Home").0);
}
