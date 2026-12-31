//! Quick View, with the keyboard and the mouse.

use std::time::Duration;

use organza::{AccessNode, AccessValue, Image, Role, point, size};
use oryn_ui::{
    Contents, Line, Mode, ReadRequest, Settings, TitleBar, Tone, ToolbarPlace, Way, Work,
};

use crate::search::{begin, bring, end, hit, is_harmless, places, results, select, tabs, works};
use crate::stage::{COMMAND, SHIFT, Stage};

fn lines(texts: &[&str]) -> Contents {
    let line = |(index, text): (usize, &&str)| Line {
        mark: (index + 1).to_string(),
        parts: vec![(Tone::Plain, text.to_string())],
    };
    Contents::Lines {
        lines: texts.iter().enumerate().map(line).collect(),
        cut: None,
        bytes: false,
    }
}

fn bytes() -> Contents {
    let line = Line {
        mark: "00000000".into(),
        parts: vec![(Tone::Plain, "ff 00".into()), (Tone::Sign, "..".into())],
    };
    Contents::Lines {
        lines: vec![line],
        cut: None,
        bytes: true,
    }
}

fn page(source: &str) -> Contents {
    Contents::Page {
        source: source.into(),
        cut: None,
    }
}

/// A picture of this size in the file that fits the room as `width` by `height`.
fn picture(size: (u32, u32), width: u32, height: u32) -> Contents {
    let pixels = vec![255; (width * height * 4) as usize];
    let image = Image::new(width, height, pixels).expect("a picture");
    Contents::Picture { image, size }
}

impl Stage {
    /// Quick View with the file, which the host has yet to read.
    fn quick(&mut self, file: &str) -> ReadRequest {
        self.click(file);
        self.key("f3");
        assert!(self.view().is_some(), "Quick View is not open");
        self.asked()
    }

    fn view(&self) -> Option<AccessNode> {
        self.node(Role::Dialog, "Quick View")
    }

    fn asked(&mut self) -> ReadRequest {
        self.window.next_read().expect("a file to read")
    }

    fn answer(&mut self, ticket: u32, contents: Result<Contents, &str>) {
        let contents = contents.map_err(String::from);
        self.window.read(&mut self.ui, ticket, contents);
        // A line has its height after the first, and the rest fits in by the second.
        self.frame();
        self.frame();
    }

    /// The name of the file in Quick View.
    fn title(&self) -> String {
        let view = self.view().expect("Quick View").id;
        let tree = self.ui.access_tree().into_iter();
        let mut titles = tree.filter(|n| n.role == Role::Heading && self.is_in(n, view));
        titles.next().expect("a name").label
    }

    fn is_in(&self, node: &AccessNode, view: organza::NodeId) -> bool {
        let mut up = Some(node.id);
        while let Some(id) = up {
            if id == view {
                return true;
            }
            up = self.ui.parent(id);
        }
        false
    }

    /// Whether the words are in what Quick View shows.
    fn shows(&self, words: &str) -> bool {
        let view = self.view().expect("Quick View").id;
        let mut tree = self.ui.access_tree().into_iter();
        tree.any(|n| n.label.contains(words) && self.is_in(&n, view))
    }

    /// Whether a way of the file is chosen, if there is a button for it.
    fn way(&self, label: &str) -> Option<bool> {
        let button = self.node(Role::Button, label)?;
        Some(button.value == AccessValue::Toggled(true))
    }

    fn focused(&self) -> Option<String> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.focused).map(|n| n.label)
    }
}

#[test]
fn the_same_key_opens_and_closes_it_and_the_keyboard_comes_back() {
    let mut stage = Stage::new(Mode::List);
    stage.key("f3");
    assert!(stage.view().is_none(), "nothing is selected");
    stage.click("b.txt");
    for (open, close) in [("f3", "f3"), ("cmd-y", "cmd-y"), ("f3", "escape")] {
        assert!(stage.send_key(open));
        stage.settle();
        assert_eq!(stage.focused().as_deref(), Some("Quick View"), "{open}");
        assert_eq!(stage.title(), "b.txt");
        assert!(stage.shows("Plain text, 3 KB"));
        assert!(stage.send_key(close));
        stage.settle();
        assert!(stage.view().is_none(), "{close}");
        assert_eq!(stage.focused().as_deref(), Some("Files"));
        assert_eq!(stage.selected(), ["b.txt"]);
    }
    stage.key("f3");
    stage.click("Close");
    assert!(stage.view().is_none());
    stage.key("f3");
    let view = stage.view().expect("Quick View").bounds;
    stage.click_at(view.center());
    assert!(stage.view().is_some(), "a press in it");
    stage.click_at(point(view.x - 10., view.center().y));
    assert!(stage.view().is_none(), "a press beside it");
}

#[test]
fn the_arrows_go_to_the_next_file_and_select_it() {
    let mut stage = Stage::new(Mode::List);
    let names = ["Photos", "Work", "a.jpg", "b.txt", "c.pdf"];
    assert_eq!(stage.tiles(), names);
    stage.click("Photos");
    stage.key("f3");
    for (forward, back) in [("right", "left"), ("down", "up")] {
        for name in &names[1..] {
            stage.key(forward);
            assert_eq!(stage.title(), *name, "{forward}");
        }
        stage.key(forward);
        assert_eq!(stage.title(), "c.pdf", "it is the last");
        for name in names[..4].iter().rev() {
            stage.key(back);
            assert_eq!(stage.title(), *name, "{back}");
        }
        stage.key(back);
        assert_eq!(stage.title(), "Photos", "it is the first");
    }
    stage.key("right");
    stage.key("escape");
    assert_eq!(stage.selected(), ["Work"]);
}

#[test]
fn the_newest_file_is_asked_for_and_an_answer_that_is_late_is_not_shown() {
    let mut stage = Stage::new(Mode::List);
    let first = stage.quick("a.jpg");
    assert_eq!((first.folder.as_str(), first.way), ("/home", Way::Whole));
    assert!(stage.window.next_read().is_none(), "it is asked for once");
    stage.key("right");
    stage.key("right");
    let last = stage.asked();
    assert_eq!(last.file, "c.pdf", "b.txt was passed");
    stage.answer(first.ticket, Ok(lines(&["of the first"])));
    assert!(!stage.shows("of the first"));
    stage.answer(last.ticket, Ok(lines(&["of the last"])));
    assert!(stage.shows("of the last"));
    stage.key("left");
    assert!(!stage.shows("of the last"));
    let late = stage.asked();
    stage.key("escape");
    stage.answer(late.ticket, Ok(lines(&["late"])));
    assert!(!stage.has_text("late"));
}

#[test]
fn with_several_files_the_arrows_go_through_these_and_leave_them_selected() {
    let mut stage = Stage::new(Mode::List);
    stage.click("Photos");
    stage.click_with("a.jpg", COMMAND);
    stage.click_with("c.pdf", COMMAND);
    stage.key("f3");
    assert_eq!(stage.title(), "c.pdf", "the one of the cursor");
    for (key, name) in [
        ("right", "c.pdf"),
        ("left", "a.jpg"),
        ("up", "Photos"),
        ("left", "Photos"),
        ("down", "a.jpg"),
    ] {
        stage.key(key);
        assert_eq!(stage.title(), name, "{key}");
    }
    stage.key("escape");
    assert_eq!(stage.selected(), ["Photos", "a.jpg", "c.pdf"]);
}

#[test]
fn a_text_shows_only_the_lines_in_view_and_the_keys_scroll_it() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let texts: Vec<String> = (1..=20_000).map(|n| format!("line {n}.")).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let Contents::Lines { lines, .. } = lines(&texts) else {
        unreachable!();
    };
    let contents = Contents::Lines {
        lines,
        cut: Some(1 << 20),
        bytes: false,
    };
    let before = stage.ui.access_tree().len();
    stage.answer(request.ticket, Ok(contents));
    assert!(stage.shows("line 1.") && !stage.shows("line 100."));
    assert!(stage.ui.access_tree().len() < before + 300);
    assert!(stage.shows("This is the beginning: the first 1.0 MB of 3 KB"));
    stage.key("end");
    stage.frame();
    assert!(stage.shows("line 20000.") && !stage.shows("line 1."));
    stage.key("home");
    stage.frame();
    assert!(stage.shows("line 1."));
    stage.key("pagedown");
    stage.frame();
    assert!(!stage.shows("line 1.") && stage.shows("line 60."));
    stage.key("pageup");
    stage.frame();
    assert!(stage.shows("line 1."));
    stage.key("right");
    assert!(!stage.shows("This is the beginning"));
}

#[test]
fn an_empty_file_and_one_that_cannot_be_read_say_so() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    stage.answer(request.ticket, Ok(lines(&[])));
    assert!(stage.shows("This file is empty"));
    stage.key("right");
    let request = stage.asked();
    stage.answer(request.ticket, Err("Access is denied."));
    assert!(stage.shows("Access is denied.") && !stage.shows("This file is empty"));
}

#[test]
fn a_file_that_takes_long_says_that_it_is_read() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    stage.frame();
    assert!(!stage.shows("Reading"), "most files are here sooner");
    assert!(stage.ui.next_wake().is_some(), "the frame that says it");
    stage.time += Duration::from_millis(400);
    stage.frame();
    assert!(stage.shows("Reading…"));
    stage.answer(request.ticket, Ok(lines(&["here"])));
    assert!(stage.shows("here") && !stage.shows("Reading"));
}

#[test]
fn a_page_has_a_source_and_every_file_has_its_bytes() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    assert_eq!(stage.way("Source"), None);
    stage.answer(request.ticket, Ok(page("# One\n\n**two**")));
    assert!(stage.shows("One") && !stage.shows("# One"));
    assert_eq!(
        (stage.way("Source"), stage.way("Bytes")),
        (Some(false), Some(false))
    );
    for key in ["r", "cmd-r"] {
        assert!(stage.send_key(key));
        stage.settle();
        assert_eq!(stage.way("Source"), Some(true));
        let request = stage.asked();
        assert_eq!(request.way, Way::Source);
        stage.answer(request.ticket, Ok(lines(&["# One", "", "**two**"])));
        assert!(stage.shows("# One"));
        assert!(stage.send_key(key));
        stage.settle();
        let request = stage.asked();
        assert_eq!(request.way, Way::Whole);
        stage.answer(request.ticket, Ok(page("# One\n\n**two**")));
        assert_eq!(stage.way("Source"), Some(false));
    }
    stage.key("tab");
    let request = stage.asked();
    assert_eq!(request.way, Way::Bytes);
    stage.answer(request.ticket, Ok(bytes()));
    assert!(stage.shows("ff 00") && stage.shows("00000000"));
    assert_eq!(
        (stage.way("Source"), stage.way("Bytes")),
        (Some(false), Some(true))
    );
    stage.click("Source");
    assert_eq!(stage.asked().way, Way::Source);
}

#[test]
fn a_file_without_text_starts_with_its_bytes_and_has_no_other_way() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("c.pdf");
    stage.answer(request.ticket, Ok(bytes()));
    assert_eq!((stage.way("Source"), stage.way("Bytes")), (None, None));
    stage.key("tab");
    stage.key("r");
    assert!(stage.window.next_read().is_none());
    assert!(stage.shows("ff 00"));
    stage.key_with("tab", SHIFT);
    assert_eq!(stage.focused().as_deref(), Some("Close"));
}

#[test]
fn a_picture_says_its_size_and_its_pixels_go_with_it() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("a.jpg");
    let (width, height) = request.room;
    assert!(
        width > 2000 && height > 1200,
        "the pixels of {width}x{height}"
    );
    let before = stage.pictures();
    stage.answer(request.ticket, Ok(picture((4000, 40), width, 21)));
    assert_eq!(stage.pictures(), before + 1);
    assert!(stage.shows("4000 × 40"));
    assert!(stage.window.next_read().is_none(), "it fits");
    // A larger window has room for more of its pixels.
    stage.ui.set_viewport(size(1500., 900.), 2.);
    stage.settle();
    let request = stage.asked();
    assert!(request.room.0 > width);
    assert_eq!(stage.pictures(), before + 1, "it stays until then");
    stage.answer(request.ticket, Ok(picture((4000, 40), request.room.0, 27)));
    assert_eq!(stage.pictures(), before + 1);
    // One that is whole is not read again.
    stage.key("right");
    let request = stage.asked();
    stage.answer(request.ticket, Ok(picture((40, 40), 40, 40)));
    stage.ui.set_viewport(size(1600., 1000.), 2.);
    stage.settle();
    assert!(stage.window.next_read().is_none());
    stage.key("escape");
    assert_eq!(stage.pictures(), before);
}

#[test]
fn a_file_that_goes_says_so_and_the_arrows_go_on_from_its_place() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    stage.answer(request.ticket, Ok(lines(&["here again"])));
    stage.change("/home", |names| names.retain(|n| n != "b.txt"));
    assert!(stage.shows("b.txt is not here any more") && !stage.shows("here again"));
    for button in ["Source", "Bytes", "Open"] {
        assert_eq!(stage.way(button), None, "{button}");
    }
    stage.key("tab");
    stage.key_with("o", COMMAND);
    assert!(stage.window.next_read().is_none() && stage.window.next_work().is_none());
    stage.key("right");
    assert_eq!(stage.title(), "c.pdf");
    assert!(stage.way("Open").is_some());
    stage.key("escape");
    assert_eq!(stage.selected(), ["c.pdf"]);
}

#[test]
fn a_file_that_comes_back_is_read_again_and_a_folder_in_its_place_is_shown_as_one() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    stage.answer(request.ticket, Ok(lines(&["here again"])));
    let swap = |stage: &mut Stage, from: &'static str, to: &'static str| {
        stage.change("/home", |names| {
            let at = names.iter().position(|n| n == from).expect("its place");
            names[at] = to.into();
        });
    };
    swap(&mut stage, "b.txt", "other.txt");
    assert!(stage.shows("b.txt is not here any more"));
    swap(&mut stage, "other.txt", "b.txt");
    let request = stage.asked();
    assert_eq!((request.file.as_str(), request.way), ("b.txt", Way::Whole));
    stage.answer(request.ticket, Ok(lines(&["here again"])));
    assert!(stage.shows("here again") && stage.way("Open").is_some());
    swap(&mut stage, "b.txt", "other.txt");
    swap(&mut stage, "other.txt", "b.txt/");
    assert!(stage.shows("Folder") && !stage.shows("not here"));
    assert_eq!(stage.way("Bytes"), None);
    assert!(stage.window.next_read().is_none());
}

#[test]
fn a_file_that_changes_is_read_again_and_stays_where_it_was_scrolled_to() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let many = ["a line"; 500];
    stage.answer(request.ticket, Ok(lines(&many)));
    stage.key("pagedown");
    stage.frame();
    let top = |stage: &Stage| {
        let tree = stage.ui.access_tree().into_iter();
        let shown = tree.filter(|n| n.label == "a line");
        shown.map(|n| n.bounds.y).fold(f32::MAX, f32::min)
    };
    let before = top(&stage);
    // Another file changes.
    stage.change("/home", |names| names.push("z.txt".into()));
    assert!(stage.window.next_read().is_none());
    // The size of the file on the pretended disk goes by its place.
    stage.change("/home", |names| names.insert(0, "new.txt".into()));
    let request = stage.asked();
    assert_eq!(request.file, "b.txt");
    assert!(stage.shows("a line"), "it stays until then");
    stage.answer(request.ticket, Ok(lines(&many)));
    assert_eq!(top(&stage), before);
}

#[test]
fn it_opens_the_file_or_goes_to_the_folder() {
    let mut stage = Stage::new(Mode::List);
    stage.quick("b.txt");
    stage.click("Open");
    assert!(stage.view().is_none());
    let Some(Work::Open(open)) = stage.window.next_work() else {
        panic!("nothing to open");
    };
    assert_eq!(
        (open.folder.as_str(), open.names),
        ("/home", vec!["b.txt".to_string()])
    );
    stage.click("Photos");
    stage.key("f3");
    assert!(stage.shows("Folder"));
    assert!(stage.window.next_read().is_none(), "a folder is not read");
    stage.key_with("o", COMMAND);
    assert!(stage.view().is_none());
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn it_closes_when_another_folder_opens_behind_it() {
    let mut stage = Stage::new(Mode::List);
    stage.quick("b.txt");
    stage.window.visit("/home/Photos");
    stage.settle();
    assert!(stage.view().is_none());
    assert_eq!(stage.tiles(), ["one.jpg", "two.jpg"]);
}

#[test]
fn it_stands_above_the_window_wherever_the_buttons_of_the_toolbar_are() {
    use ToolbarPlace::{Bottom, Left, Right, Top};
    for toolbar in [Top, Bottom, Left, Right] {
        let mut stage = Stage::with_title_bar(TitleBar::System, Mode::List);
        let settings = Settings {
            toolbar,
            shortcuts: true,
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        stage.settle();
        let asked = stage.quick("b.txt");
        stage.answer(asked.ticket, Ok(lines(&["one"])));
        // In the smaller window the sidebar goes, and the buttons are built again.
        for (width, height) in [(1200., 800.), (640., 420.), (1200., 800.)] {
            stage.ui.set_viewport(size(width, height), 2.);
            stage.settle();
            let view = stage.view().expect("Quick View").bounds;
            let middle = view.center();
            assert_eq!(
                (middle.x, middle.y),
                (width / 2., height / 2.),
                "{toolbar:?}"
            );
            assert!(view.x > 0. && view.y > 0., "{toolbar:?}: {view:?}");
            assert!(stage.shows("one"), "{toolbar:?}");
            assert!(stage.node(Role::Group, "Toolbar").is_none(), "{toolbar:?}");
        }
        stage.key("down");
        assert_eq!(stage.title(), "c.pdf", "{toolbar:?}");
        stage.key("escape");
        assert!(stage.view().is_none());
        assert!(stage.node(Role::Group, "Toolbar").is_some());
        assert_eq!(stage.selected(), ["c.pdf"]);
        assert_eq!(stage.ui.focused(), Some(stage.files().id), "{toolbar:?}");
    }
}

/// The path of the file that is to be read.
fn path(request: &ReadRequest) -> String {
    format!("{}/{}", request.folder, request.file)
}

#[test]
fn each_result_is_read_from_its_own_folder() {
    let mut stage = results(Mode::List);
    stage.click(".env");
    stage.key("f3");
    let mut paths = vec![path(&stage.asked())];
    for _ in 0..4 {
        stage.key("right");
        let request = stage.asked();
        paths.push(path(&request));
        // The same result is selected behind it.
        stage.key("escape");
        assert_eq!(places(&stage), [format!("In {}", &request.folder[1..])]);
        stage.key("f3");
        assert_eq!(path(&stage.asked()), path(&request));
    }
    paths.sort();
    let all = [
        "/home/Photos/a.jpg",
        "/home/Photos/b.txt",
        "/home/Work/.env",
        "/home/Work/a.jpg",
        "/home/Work/b.txt",
    ];
    assert_eq!(paths, all);
}

#[test]
fn quick_view_stays_on_its_result_while_more_come() {
    let mut stage = Stage::new(Mode::List);
    let ticket = begin(&mut stage, "x");
    bring(&mut stage, ticket, vec![hit("/home/Work", "b.txt", 2000)]);
    select(&mut stage, "b.txt", "home/Work");
    stage.key("f3");
    // Some come before the file is read, and some while it is.
    let same = |folder| hit(folder, "b.txt", 9000);
    bring(&mut stage, ticket, vec![same("/home/A"), same("/home/Z")]);
    let request = stage.asked();
    assert_eq!(path(&request), "/home/Work/b.txt");
    let more = vec![hit("/home", "a.txt", 1), hit("/home", "c.txt", 1)];
    bring(&mut stage, ticket, more);
    stage.answer(request.ticket, Ok(lines(&["of Work"])));
    assert!(stage.shows("of Work") && stage.shows("Plain text, 2 KB"));
    bring(&mut stage, ticket, vec![hit("/home", "Folder/", 0)]);
    end(&mut stage, ticket, false, 0);
    assert!(stage.shows("of Work"));
    assert!(stage.window.next_read().is_none(), "it is not read again");
    assert_eq!(stage.focused().as_deref(), Some("Quick View"));
    stage.key("escape");
    assert_eq!(places(&stage), ["In home/Work"]);
    stage.key("f3");
    // From there the arrows go through all that came.
    let mut paths = Vec::new();
    for key in ["left", "right", "right", "right", "right"] {
        stage.key(key);
        paths.push(path(&stage.asked()));
    }
    let all = [
        "/home/a.txt",
        "/home/Work/b.txt",
        "/home/A/b.txt",
        "/home/Z/b.txt",
        "/home/c.txt",
    ];
    assert_eq!(paths, all);
}

#[test]
fn a_result_that_has_gone_says_so_and_the_arrows_go_on() {
    let mut stage = results(Mode::List);
    select(&mut stage, "a.jpg", "home/Work");
    stage.key("f3");
    let request = stage.asked();
    stage.answer(request.ticket, Err("The file is not there."));
    assert!(stage.shows("The file is not there."));
    stage.key("right");
    assert!(!stage.shows("The file is not there."));
    assert_ne!(path(&stage.asked()), path(&request));
}

#[test]
fn a_result_opens_from_its_own_folder_and_a_folder_in_a_tab_beside() {
    for folder in ["home/Work", "home/Photos"] {
        let mut stage = results(Mode::List);
        select(&mut stage, "b.txt", folder);
        stage.key("f3");
        stage.click("Open");
        assert!(stage.view().is_none());
        let works = works(&mut stage);
        let [Work::Open(open)] = &works[..] else {
            panic!("not one to open: {works:?}");
        };
        assert_eq!(open.folder, format!("/{folder}"));
        assert_eq!(open.names, ["b.txt"]);
    }
    let mut stage = results(Mode::List);
    let before = tabs(&stage);
    stage.click("Plans");
    stage.key("f3");
    stage.key_with("o", COMMAND);
    assert!(stage.view().is_none());
    let after = tabs(&stage);
    assert_eq!(after[..2], before[..], "the results stay");
    assert_eq!(after.len(), 3);
}

#[test]
fn no_button_of_quick_view_changes_a_result() {
    let open = || {
        let mut stage = results(Mode::List);
        select(&mut stage, "b.txt", "home/Work");
        stage.key("f3");
        let request = stage.asked();
        stage.answer(request.ticket, Ok(page("# One")));
        stage
    };
    let stage = open();
    let view = stage.view().expect("Quick View").id;
    let mut buttons = stage.ui.access_tree();
    buttons.retain(|n| n.role == Role::Button && stage.is_in(n, view));
    assert_eq!(buttons.len(), 4, "Source, Bytes, Open and Close");
    for button in buttons {
        let mut stage = open();
        stage.click_at(button.bounds.center());
        let works = works(&mut stage);
        assert!(works.iter().all(is_harmless), "{}: {works:?}", button.label);
    }
}
