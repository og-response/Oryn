//! Drives the window as a person does, with a mouse, a keyboard or a screen
//! reader, and checks what a screen reader is told.

use std::time::{Duration, Instant};

use organza::text::FakeText;
use organza::{
    AccessNode, AccessValue, App, EditCommand, Event, FrameInfo, Image, Key, KeyModifiers, Point,
    PointerButton, Role, Ui, div, point, size,
};
use organza_files::{Entry, ListingBuilder};
use oryn_ui::{
    Crumb, Folder, Mode, Place, PlaceGroup, PlaceKind, SidebarPlace, Theme, View, Window,
};

const SHIFT: KeyModifiers = KeyModifiers {
    shift: true,
    control: false,
    option: false,
    command: false,
};
const COMMAND: KeyModifiers = KeyModifiers {
    shift: false,
    control: false,
    option: false,
    command: true,
};

/// The folders of the pretended disk: a path and the names in it. A name that
/// ends in "/" is a folder.
type Disk = Vec<(&'static str, Vec<String>)>;

struct Stage {
    ui: Ui,
    window: Window,
    disk: Disk,
    time: Instant,
}

fn disk() -> Disk {
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    vec![
        ("/", names(&["home/"])),
        (
            "/home",
            names(&["Photos/", "Work/", "b.txt", "a.jpg", "c.pdf"]),
        ),
        ("/home/Photos", names(&["one.jpg", "two.jpg"])),
        ("/home/Work", names(&[])),
        (
            "/many",
            (0..1000).map(|i| format!("file {i}.txt")).collect(),
        ),
    ]
}

fn folder(path: &str, names: &[String]) -> Folder {
    let mut found = ListingBuilder::default();
    for (i, name) in names.iter().enumerate() {
        let (folder, name) = (name.ends_with('/'), name.trim_end_matches('/'));
        let size = 1000 * (i as u64 + 1);
        found.push(Entry {
            name,
            folder,
            size,
            modified: 1_000_000 * i as i64,
            ..Entry::default()
        });
    }
    let mut trail = vec![Crumb {
        label: "Disk".into(),
        path: "/".into(),
    }];
    let mut at = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        at = format!("{at}/{part}");
        trail.push(Crumb {
            label: part.into(),
            path: at.clone(),
        });
    }
    Folder {
        trail,
        entries: found.build(),
        now: 0,
    }
}

impl Stage {
    fn new(mode: Mode) -> Stage {
        Stage::with(
            View {
                mode,
                ..View::default()
            },
            "/home",
        )
    }

    fn with(view: View, path: &str) -> Stage {
        let mut ui = Ui::new(
            Box::new(FakeText::default()),
            size(1200., 800.),
            2.,
            div().size_full(),
        );
        let home = SidebarPlace {
            kind: PlaceKind::Home,
            label: "Home".into(),
            path: "/home".into(),
            note: String::new(),
        };
        let places = vec![PlaceGroup {
            title: String::new(),
            places: vec![home],
        }];
        let mut window = Window::new(&mut ui, places, view);
        window.visit(path);
        let mut stage = Stage {
            ui,
            window,
            disk: disk(),
            time: Instant::now(),
        };
        stage.settle();
        stage
    }

    fn frame(&mut self) {
        self.time += Duration::from_millis(16);
        self.ui.advance_to(self.time);
        self.window.frame(
            &mut self.ui,
            &FrameInfo {
                frame: 0,
                time: self.time,
            },
        );
        self.ui.prepare();
    }

    /// Runs frames until every folder that was asked for is listed.
    fn settle(&mut self) {
        self.frame();
        while let Some(request) = self.window.next_list() {
            let path = match request.place {
                Place::At(path) => path,
                Place::Inside { parent, name } => {
                    format!("{}/{name}", parent.trim_end_matches('/'))
                }
            };
            let listed = self.disk.iter().find(|(p, _)| *p == path);
            let listed = listed.map(|(path, names)| folder(path, names));
            self.window.listed(
                &mut self.ui,
                request.ticket,
                listed.ok_or("No such folder".into()),
            );
            self.frame();
        }
    }

    fn node(&self, role: Role, label: &str) -> Option<AccessNode> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.role == role && n.label == label)
    }

    fn button(&self, label: &str) -> AccessNode {
        self.node(Role::Button, label)
            .unwrap_or_else(|| panic!("no button {label:?}"))
    }

    fn has_text(&self, words: &str) -> bool {
        self.ui.access_tree().iter().any(|n| n.label == words)
    }

    /// The labels of the tiles, from the first to the last on the screen.
    fn tiles(&self) -> Vec<String> {
        self.tile_nodes().into_iter().map(|n| n.label).collect()
    }

    fn tile_nodes(&self) -> Vec<AccessNode> {
        let files = self.node(Role::List, "Files").expect("the files");
        let mut tiles: Vec<_> = self.ui.access_tree();
        tiles.retain(|n| n.parent == Some(files.id) && n.role == Role::ListItem);
        tiles.sort_by(|a, b| {
            (a.bounds.y, a.bounds.x)
                .partial_cmp(&(b.bounds.y, b.bounds.x))
                .expect("no NaN")
        });
        tiles
    }

    fn selected(&self) -> Vec<String> {
        let mut tiles = self.tile_nodes();
        tiles.retain(|n| n.selected);
        tiles.into_iter().map(|n| n.label).collect()
    }

    fn tile(&self, name: &str) -> AccessNode {
        self.node(Role::ListItem, name)
            .unwrap_or_else(|| panic!("no file {name:?}"))
    }

    /// The middle of a file or a button.
    fn middle(&self, label: &str) -> Point {
        let tile = self.node(Role::ListItem, label);
        let at = tile.unwrap_or_else(|| self.button(label)).bounds;
        point(at.x + at.w / 2., at.y + at.h / 2.)
    }

    fn click_at(&mut self, pos: Point) {
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::MouseDown { pos });
        self.ui.dispatch(Event::MouseUp { pos });
        self.settle();
    }

    fn click(&mut self, label: &str) {
        // Apart from the last click, so that the two are not a double click.
        self.time += Duration::from_secs(2);
        self.frame();
        self.click_at(self.middle(label));
    }

    fn click_with(&mut self, label: &str, held: KeyModifiers) {
        self.ui.set_modifiers(held);
        self.click(label);
        self.ui.set_modifiers(KeyModifiers::default());
    }

    fn double_click(&mut self, label: &str) {
        let at = self.middle(label);
        self.click(label);
        self.click_at(at);
    }

    fn press_with(&mut self, button: PointerButton, pos: Point) {
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::ButtonDown { pos, button });
        self.settle();
    }

    fn key_with(&mut self, name: &str, held: KeyModifiers) -> bool {
        let key = Key {
            name: name.into(),
            shift: held.shift,
            command: held.command,
            ..Key::default()
        };
        let used = organza::press(&mut self.ui, &mut self.window, &[], &key);
        self.settle();
        used
    }

    fn key(&mut self, name: &str) {
        self.key_with(name, KeyModifiers::default());
    }

    fn type_text(&mut self, text: &str) {
        self.ui.edit(EditCommand::Insert(text.into()));
        self.settle();
    }

    /// Turns the wheel. More than zero goes down.
    fn scroll(&mut self, by: f32) {
        let files = self.node(Role::List, "Files").expect("the files").bounds;
        let pos = point(files.x + 20., files.y.max(0.) + 200.);
        self.ui.dispatch(Event::Scroll {
            pos,
            delta: point(0., by),
        });
        self.settle();
    }
}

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
fn a_double_click_opens_a_folder_and_selects_nothing_in_it() {
    let mut stage = Stage::new(Mode::Grid);
    stage.double_click("Photos");
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
    assert!(stage.selected().is_empty());
}

#[test]
fn back_and_forward_go_through_the_folders_and_select_where_one_came_from() {
    let mut stage = Stage::new(Mode::List);
    assert!(!stage.button("Back").can_press, "there is no way back yet");
    stage.double_click("Work");
    stage.click("Back");
    assert_eq!(stage.selected(), ["Work"]);
    stage.click("Forward");
    assert!(stage.has_text("This folder is empty"));
    stage.press_with(PointerButton::Back, point(700., 400.));
    assert_eq!(stage.selected(), ["Work"]);
    stage.double_click("Photos");
    assert!(!stage.button("Forward").can_press, "another way was taken");
}

#[test]
fn the_way_up_selects_the_folder_it_came_from() {
    let mut stage = Stage::with(
        View {
            mode: Mode::List,
            ..View::default()
        },
        "/home/Photos",
    );
    stage.key_with("up", COMMAND);
    assert_eq!(stage.selected(), ["Photos"]);
    stage.click("Disk");
    assert_eq!(stage.selected(), ["home"]);
}

#[test]
fn a_folder_that_does_not_open_leaves_the_window_where_it_is_and_says_why() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/gone");
    stage.settle();
    assert!(stage.has_text("No such folder"));
    assert_eq!(stage.tiles().len(), 5);
    assert!(!stage.button("Back").can_press);
    stage.click("Work");
    assert!(!stage.has_text("No such folder"));
}

#[test]
fn an_answer_that_was_overtaken_by_another_is_not_shown() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("/home/Photos");
    let slow = stage.window.next_list().expect("asked");
    stage.window.visit("/home/Work");
    stage.settle();
    let late = folder("/home/Photos", &["one.jpg".into()]);
    stage.window.listed(&mut stage.ui, slow.ticket, Ok(late));
    stage.settle();
    assert!(stage.has_text("This folder is empty"));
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
        let mut stage = Stage::with(
            View {
                mode,
                ..View::default()
            },
            "/many",
        );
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
    let mut stage = Stage::with(
        View {
            mode: Mode::List,
            ..View::default()
        },
        "/many",
    );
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
fn the_search_field_filters_and_escape_brings_all_files_back() {
    let mut stage = Stage::new(Mode::Grid);
    assert!(stage.key_with("f", COMMAND));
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
}

#[test]
fn a_right_click_selects_the_file_under_it_and_opens_the_menu() {
    let mut stage = Stage::new(Mode::List);
    let at = stage.middle("Photos");
    stage.press_with(PointerButton::Secondary, at);
    assert!(stage.node(Role::Menu, "Selected files").is_some());
    let trash = stage
        .node(Role::MenuItem, "Move to Trash")
        .expect("the item");
    assert!(!trash.can_press, "it has no function yet");
    assert!(trash.disabled);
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
fn the_view_panel_changes_the_view_and_says_which_one_is_on() {
    let mut stage = Stage::new(Mode::Grid);
    let button = stage
        .node(Role::PopUpButton, "View: Grid")
        .expect("the button")
        .bounds;
    stage.click_at(point(button.x + 5., button.y + 5.));
    assert_eq!(stage.button("Grid").value, AccessValue::Toggled(true));
    assert!(
        !stage.button("Gallery").can_press,
        "Gallery is not built yet"
    );
    stage.click("List");
    assert_eq!(stage.window.view().mode, Mode::List);
    assert_eq!(stage.button("List").value, AccessValue::Toggled(true));
    assert!(
        stage.node(Role::Group, "Row height").is_some(),
        "the list has its own options"
    );
    stage.click("Roomy");
    stage.key("escape");
    assert!(stage.node(Role::PopUpButton, "View: List").is_some());
    let rows = stage.tile_nodes();
    assert_eq!(rows[0].bounds.h, 42.);
}

#[test]
fn a_second_click_on_the_view_button_closes_its_panel() {
    let mut stage = Stage::new(Mode::Grid);
    let button = stage
        .node(Role::PopUpButton, "View: Grid")
        .expect("the button")
        .bounds;
    let at = point(button.x + 5., button.y + 5.);
    stage.click_at(at);
    assert!(stage.node(Role::Button, "List").is_some());
    stage.click_at(at);
    assert!(stage.node(Role::Button, "List").is_none());
}

#[test]
fn another_window_size_closes_the_menu_and_fits_the_files_in() {
    let mut stage = Stage::with(View::default(), "/many");
    let (at, before) = (stage.middle("file 0.txt"), stage.tiles().len());
    stage.press_with(PointerButton::Secondary, at);
    stage.ui.set_viewport(size(900., 500.), 2.);
    stage.settle();
    assert!(stage.node(Role::Menu, "Selected files").is_none());
    let tiles = stage.tile_nodes();
    assert!(tiles.len() < before);
    let files = stage.node(Role::List, "Files").expect("the files").bounds;
    let right = tiles
        .iter()
        .map(|n| n.bounds.x + n.bounds.w)
        .fold(0., f32::max);
    assert!(right <= files.x + files.w, "no tile is cut off at the side");
}

#[test]
fn a_narrow_window_leaves_room_for_the_files_and_a_wide_one_gets_everything_back() {
    let mut stage = Stage::new(Mode::List);
    let shown =
        |stage: &Stage| ["Places", "Details"].map(|label| stage.node(Role::Group, label).is_some());
    let wide = stage.ui.viewport();
    for (width, expected) in [
        (900., [true, false]),
        (600., [false, false]),
        (wide.w, [true, true]),
    ] {
        stage.ui.set_viewport(size(width, 700.), 2.);
        stage.settle();
        assert_eq!(shown(&stage), expected, "at {width}");
        let files = stage.node(Role::List, "Files").expect("the files").bounds;
        assert!(files.w >= 470., "at {width} the files have {}", files.w);
    }
}

#[test]
fn a_tab_keeps_its_folder_its_selection_and_its_place() {
    let mut stage = Stage::with(
        View {
            mode: Mode::List,
            ..View::default()
        },
        "/many",
    );
    stage.scroll(900.);
    let seen = stage.tiles();
    stage.click(&seen[10]);
    stage.key_with("t", COMMAND);
    stage.window.visit("/home");
    stage.settle();
    assert_eq!(stage.tiles().len(), 5);
    stage.click("many");
    assert_eq!(stage.tiles(), seen);
    assert_eq!(stage.selected(), [seen[10].clone()]);
    stage.click("Close home");
    assert!(
        stage.node(Role::Button, "Close many").is_none(),
        "the last tab stays"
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
    stage.click("Details");
    assert!(stage.node(Role::Group, "Details").is_none());
}

#[test]
fn pictures_are_asked_for_only_when_they_are_in_view() {
    let mut stage = Stage::with(View::default(), "/home/Photos");
    let mut asked = Vec::new();
    while let Some(request) = stage.window.next_picture() {
        assert_eq!(request.folder, "/home/Photos");
        assert_eq!(
            (request.width, request.height),
            (224, 152),
            "in pixels, not in points"
        );
        asked.push(request);
    }
    let names: Vec<_> = asked.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(names, ["one.jpg", "two.jpg"]);
    let picture = Image::new(224, 152, vec![255; 224 * 152 * 4]);
    stage
        .window
        .pictured(&mut stage.ui, asked[0].ticket, picture);
    assert!(
        stage.window.next_picture().is_none(),
        "none is asked for twice"
    );
}

#[test]
fn what_changes_in_a_folder_is_shown_and_the_rest_stays_as_it_was() {
    let mut stage = Stage::with(
        View {
            mode: Mode::List,
            ..View::default()
        },
        "/many",
    );
    stage.scroll(900.);
    let seen = stage.tiles();
    stage.click(&seen[10]);
    stage.click_with(&seen[12], COMMAND);
    let many = stage.disk.iter_mut().find(|(path, _)| *path == "/many");
    let many = &mut many.expect("it is there").1;
    many.retain(|name| *name != seen[12]);
    many.push("a new one.txt".into());
    let folders: Vec<_> = stage.window.folders().map(String::from).collect();
    assert_eq!(folders, ["/many"]);
    stage.window.changed("/home");
    assert!(stage.window.next_list().is_none(), "it is not open");
    stage.window.changed("/many");
    stage.settle();
    assert_eq!(stage.selected(), [seen[10].clone()]);
    assert!(stage.has_text("1 of 1,000 selected, 38 KB"));
    let now = stage.tiles();
    assert!(!now.contains(&seen[12]));
    assert_eq!(now[1..11], seen[..10], "it did not scroll");

    stage.disk.retain(|(path, _)| *path != "/many");
    stage.window.changed("/many");
    stage.settle();
    assert!(stage.tiles().is_empty());
    assert!(stage.has_text("This folder cannot be read any more"));
    assert!(stage.has_text("No such folder"));
}

#[test]
fn a_change_leaves_the_pictures_of_the_other_files_and_what_the_window_said() {
    let mut stage = Stage::with(View::default(), "/home/Photos");
    let asked: Vec<_> = std::iter::from_fn(|| stage.window.next_picture()).collect();
    assert_eq!(asked.len(), 2);
    for request in asked {
        let picture = Image::new(1, 1, vec![255; 4]);
        stage
            .window
            .pictured(&mut stage.ui, request.ticket, picture);
    }
    stage.window.visit("/nowhere");
    stage.settle();
    assert!(stage.has_text("No such folder"));
    let photos = stage
        .disk
        .iter_mut()
        .find(|(path, _)| *path == "/home/Photos");
    photos.expect("it is there").1.push("three.jpg".into());
    stage.window.changed("/home/Photos");
    stage.settle();
    assert_eq!(stage.tiles(), ["one.jpg", "three.jpg", "two.jpg"]);
    let asked: Vec<_> = std::iter::from_fn(|| stage.window.next_picture()).collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].file, "three.jpg");
    assert!(stage.has_text("No such folder"), "it is not read yet");
}

#[test]
fn a_change_out_of_sight_draws_nothing() {
    let mut stage = Stage::with(View::default(), "/many");
    stage.window.changed("/many");
    let request = stage.window.next_list().expect("it is read again");
    let mut names = stage.disk.pop().expect("it is the last one").1;
    names[999] = "file 1000.txt".into();
    let again = folder("/many", &names);
    stage
        .window
        .listed(&mut stage.ui, request.ticket, Ok(again));
    let info = FrameInfo {
        frame: 1,
        time: Instant::now(),
    };
    stage.window.frame(&mut stage.ui, &info);
    assert!(!stage.ui.wants_frame());
}

#[test]
fn a_folder_in_a_tab_behind_is_listed_again_only_when_the_tab_is_in_front() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("t", COMMAND);
    stage.window.visit("/many");
    stage.settle();
    stage.disk[1].1.push("d.txt".into());
    stage.window.changed("/home");
    assert!(stage.window.next_list().is_none());
    stage.click("home");
    assert!(stage.tiles().contains(&"d.txt".to_string()));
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
fn every_control_has_a_name() {
    let mut stage = Stage::new(Mode::List);
    stage.click("a.jpg");
    let button = stage
        .node(Role::PopUpButton, "View: List")
        .expect("the button")
        .bounds;
    let check = |stage: &Stage| {
        for node in stage.ui.access_tree() {
            let named = !node.label.is_empty() || node.role == Role::Group && !node.focusable;
            assert!(named, "a {:?} at {:?} has no label", node.role, node.bounds);
        }
    };
    check(&stage);
    stage.click_at(point(button.x + 5., button.y + 5.));
    check(&stage);
}

#[test]
fn another_theme_keeps_the_folder_the_selection_and_the_place() {
    let mut stage = Stage::with(
        View {
            mode: Mode::List,
            ..View::default()
        },
        "/many",
    );
    stage.scroll(900.);
    let seen = stage.tiles();
    stage.click(&seen[10]);
    let view = View {
        theme: Theme::Light,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert_eq!(stage.tiles(), seen);
    assert_eq!(stage.selected(), [seen[10].clone()]);
}

#[test]
fn nothing_asks_for_a_frame_at_rest() {
    let mut stage = Stage::new(Mode::Grid);
    stage.frame();
    assert!(!stage.ui.wants_frame());
}
