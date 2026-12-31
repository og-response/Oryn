//! Coloured tags on the files.

use std::path::Path;
use std::time::Duration;

use organza::style::Display;
use organza::{AccessValue, Color, Event, KeyModifiers, PointerButton, Rect, Role, point, rgb};
use organza_files::SortKey;
use oryn_ui::{
    Crumb, FileView, Folder, Mode, OtherPane, Outcome, Place, PlaceGroup, PlaceKind, Selected,
    SidebarPlace, Tag, Tags, Work,
};

use crate::search::{begin, bring, end, hit, tabs};
use crate::stage::{COMMAND, Stage, folder};

const COLORS: [(&str, u32); 5] = [
    ("Red", 0xff0000),
    ("Green", 0x00ff00),
    ("Blue", 0x0000ff),
    ("Gray", 0x888888),
    ("Later", 0x123456),
];

/// The tags with these files, each with its folder and its name.
fn tags(files: &[(&str, &str, &[&str])]) -> Tags {
    let files = files.iter().map(|(folder, name, tags)| {
        let path = Path::new(folder).join(name).to_string_lossy().into_owned();
        let tags: Vec<String> = tags.iter().map(|tag| tag.to_string()).collect();
        (path, tags)
    });
    let files: Vec<_> = files.collect();
    let list = COLORS.map(|(name, color)| Tag {
        name: name.into(),
        color,
    });
    Tags::new(list.into(), files.iter().map(|(p, t)| (&p[..], &t[..])))
}

impl Stage {
    fn set_tags(&mut self, files: &[(&str, &str, &[&str])]) {
        self.window.set_tags(&mut self.ui, tags(files));
        self.frame();
    }

    /// The colours of the dots on a file, from the left to the right.
    fn dots(&self, name: &str) -> Vec<Color> {
        let dots = self.places_of_dots(name).into_iter();
        dots.map(|(_, color)| color).collect()
    }

    fn places_of_dots(&self, name: &str) -> Vec<(Rect, Color)> {
        let (mut dots, mut nodes) = (Vec::new(), vec![self.tile(name).id]);
        while let Some(node) = nodes.pop() {
            let style = self.ui.style(node).expect("a node");
            if style.display == Display::None {
                continue;
            }
            let bounds = self.ui.bounds(node).expect("it is laid out");
            let paint = self.ui.paint(node).expect("a node");
            if (bounds.w, bounds.h) == (8., 8.) && paint.bg.is_visible() {
                dots.push((bounds, paint.bg));
            }
            nodes.extend(self.ui.children(node));
        }
        dots.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        dots
    }

    /// The box of the name that is written on a file.
    fn box_of_name(&self, name: &str) -> Rect {
        let mut nodes = vec![self.tile(name).id];
        while let Some(node) = nodes.pop() {
            if self.ui.text(node) == Some(name) {
                return self.ui.bounds(node).expect("it is laid out");
            }
            nodes.extend(self.ui.children(node));
        }
        panic!("no name {name}");
    }
}

impl Stage {
    /// Opens the panel of the tags from the menu of a file.
    fn open_tags(&mut self, name: &str) {
        self.press_with(PointerButton::Secondary, self.middle(name));
        self.choose("Tags…");
    }

    fn choose(&mut self, item: &str) {
        let item = self.node(Role::MenuItem, item).expect("the item");
        self.click_at(item.bounds.center());
    }

    /// The tags in the panel: "+" before one that all files have, and "~" before
    /// one that only some have.
    fn ticks(&self) -> String {
        let mut rows = self.ui.access_tree();
        rows.retain(|n| n.role == Role::CheckBox);
        let rows = rows.into_iter().map(|row| match row.value {
            AccessValue::Toggled(true) => format!("+{}", row.label),
            _ if row.help == "Only some of the files have it" => format!("~{}", row.label),
            _ => row.label,
        });
        rows.collect::<Vec<_>>().join(" ")
    }

    fn click_tag(&mut self, name: &str) {
        let row = self.node(Role::CheckBox, name).expect("the tag");
        self.click_at(row.bounds.center());
    }

    fn has_tags_panel(&self) -> bool {
        self.node(Role::Dialog, "Tags").is_some()
    }
}

fn tag(names: &[&str], tag: &str, on: bool) -> Option<Work> {
    Some(Work::Tag {
        files: Selected {
            folder: "/home".into(),
            names: names.iter().map(|name| name.to_string()).collect(),
        },
        tag: tag.into(),
        on,
    })
}

fn colors(names: &[&str]) -> Vec<Color> {
    let color = |name| COLORS.iter().find(|(n, _)| n == name).expect("a tag").1;
    names.iter().map(|name| rgb(color(name))).collect()
}

#[test]
fn a_file_shows_the_colours_of_its_tags_after_its_name() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        assert_eq!(stage.dots("a.jpg"), []);
        stage.set_tags(&[
            ("/home", "a.jpg", &["Blue", "Red"]),
            ("/home", "Work", &["Green"]),
            ("/home/Photos", "b.txt", &["Gray"]),
        ]);
        assert_eq!(stage.dots("a.jpg"), colors(&["Blue", "Red"]));
        assert_eq!(stage.dots("Work"), colors(&["Green"]));
        assert_eq!(stage.dots("b.txt"), [], "it is one of another folder");
        let help = |stage: &Stage, name| stage.tile(name).help;
        assert_eq!(help(&stage, "a.jpg"), "Tags: Blue, Red");
        assert_eq!(help(&stage, "b.txt"), "");

        stage.set_tags(&[("/home", "a.jpg", &["Gray"])]);
        assert_eq!(stage.dots("a.jpg"), colors(&["Gray"]));
        assert_eq!(stage.dots("Work"), []);
        assert_eq!(help(&stage, "Work"), "");
    }
}

/// The middle of small letters is lower than that of their line, where dots look as
/// if they hang.
#[test]
fn the_dots_are_at_the_middle_of_the_small_letters_of_the_name() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        stage.set_tags(&[("/home", "a.jpg", &["Blue", "Red"])]);
        let name = stage.box_of_name("a.jpg").center().y;
        let dots = stage.places_of_dots("a.jpg").into_iter();
        let lower: Vec<f32> = dots.map(|(dot, _)| dot.center().y - name).collect();
        assert_eq!(lower, [2., 2.], "{mode:?}");
    }
}

#[test]
fn the_grid_leaves_room_for_the_name_beside_many_tags() {
    let all = COLORS.map(|(name, _)| name);
    for (mode, shown) in [(Mode::List, 5), (Mode::Grid, 4)] {
        let mut stage = Stage::new(mode);
        stage.set_tags(&[("/home", "a.jpg", &all)]);
        assert_eq!(stage.dots("a.jpg"), colors(&all[..shown]));
        let help = stage.tile("a.jpg").help;
        assert!(help.ends_with("Gray, Later"), "{help}");
    }
}

#[test]
fn the_tags_go_with_their_file_when_the_tiles_show_others() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.set_tags(&[
        ("/many", "file 1.txt", &["Red"]),
        ("/many", "file 999.txt", &["Blue", "Green"]),
    ]);
    assert_eq!(stage.dots("file 1.txt"), colors(&["Red"]));
    stage.key("end");
    assert_eq!(stage.dots("file 999.txt"), colors(&["Blue", "Green"]));
    assert_eq!(stage.dots("file 998.txt"), []);
    stage.key("home");
    assert_eq!(stage.dots("file 1.txt"), colors(&["Red"]));
    assert_eq!(stage.dots("file 2.txt"), []);
}

#[test]
fn a_hidden_file_says_that_it_is_hidden_and_its_tags() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| names.push(".secret".into()));
    stage.key_with(
        if cfg!(target_os = "macos") { "." } else { "h" },
        KeyModifiers {
            shift: cfg!(target_os = "macos"),
            ..COMMAND
        },
    );
    assert_eq!(stage.tile(".secret").help, "Hidden");
    stage.set_tags(&[("/home", ".secret", &["Red"])]);
    assert_eq!(stage.tile(".secret").help, "Hidden. Tags: Red");
}

#[test]
fn both_panes_show_the_tags_and_a_hidden_one_does_when_it_comes_back() {
    let mut stage = Stage::new(Mode::List);
    let other = |shown| OtherPane {
        shown,
        right: true,
        files: FileView {
            mode: Mode::List,
            sort: organza_files::Sort {
                key: SortKey::Name,
                descending: true,
            },
            ..FileView::default()
        },
        folder: Some("/home/Photos".into()),
    };
    stage.window.open_other(&mut stage.ui, other(true));
    stage.settle();
    let help = |stage: &Stage| {
        let tiles = stage.tiles_in(&stage.side("right"));
        tiles.into_iter().map(|t| t.help).collect::<Vec<_>>()
    };
    stage.set_tags(&[("/home/Photos", "two.jpg", &["Red"])]);
    assert_eq!(help(&stage), ["Tags: Red", ""]);
    stage.click("Two panes");
    stage.set_tags(&[("/home/Photos", "one.jpg", &["Green"])]);
    stage.click("Two panes");
    assert_eq!(help(&stage), ["", "Tags: Green"]);
}

#[test]
fn the_menu_of_the_files_gives_them_tags_and_takes_them_away() {
    let mut stage = Stage::new(Mode::List);
    stage.set_tags(&[("/home", "a.jpg", &["Red"])]);
    stage.open_tags("a.jpg");
    assert_eq!(stage.ticks(), "+Red Green Blue Gray Later");
    stage.click_tag("Blue");
    assert_eq!(stage.window.next_work(), tag(&["a.jpg"], "Blue", true));
    // The host has kept it. The panel stays for the next one.
    stage.set_tags(&[("/home", "a.jpg", &["Red", "Blue"])]);
    assert_eq!(stage.ticks(), "+Red Green +Blue Gray Later");
    stage.click_tag("Red");
    assert_eq!(stage.window.next_work(), tag(&["a.jpg"], "Red", false));
    stage.set_tags(&[("/home", "a.jpg", &["Blue"])]);
    assert_eq!(stage.ticks(), "Red Green +Blue Gray Later");
    stage.key("escape");
    assert!(!stage.has_tags_panel());
    assert_eq!(stage.selected(), ["a.jpg"]);
    assert!(stage.files().focused, "the files have the keys again");
}

#[test]
fn a_tag_that_only_some_of_the_files_have_goes_to_all_of_them() {
    let mut stage = Stage::new(Mode::Grid);
    stage.set_tags(&[
        ("/home", "a.jpg", &["Red", "Gray"]),
        ("/home", "b.txt", &["Gray"]),
    ]);
    stage.click("a.jpg");
    stage.click_with("b.txt", COMMAND);
    stage.open_tags("b.txt");
    assert_eq!(stage.ticks(), "~Red Green Blue +Gray Later");
    stage.click_tag("Red");
    let both = ["a.jpg", "b.txt"];
    assert_eq!(stage.window.next_work(), tag(&both, "Red", true));
    stage.click_tag("Gray");
    assert_eq!(stage.window.next_work(), tag(&both, "Gray", false));
}

#[test]
fn the_panel_of_the_tags_follows_the_files() {
    let mut stage = Stage::new(Mode::List);
    stage.set_tags(&[("/home", "a.jpg", &["Red"])]);
    stage.click("a.jpg");
    stage.click_with("b.txt", COMMAND);
    stage.open_tags("b.txt");
    assert_eq!(stage.ticks(), "~Red Green Blue Gray Later");
    stage.change("/home", |names| names.retain(|name| name != "b.txt"));
    assert_eq!(stage.ticks(), "+Red Green Blue Gray Later");
    stage.change("/home", |names| names.retain(|name| name != "a.jpg"));
    assert!(!stage.has_tags_panel(), "there are no files for it");
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_panel_shows_the_tags_that_another_oryn_has_made() {
    let mut stage = Stage::new(Mode::List);
    stage.set_tags(&[]);
    stage.open_tags("a.jpg");
    let mine = Tag {
        name: "Mine".into(),
        color: 0x112233,
    };
    let tags = Tags::new(vec![mine], []);
    stage.window.set_tags(&mut stage.ui, tags);
    stage.frame();
    assert_eq!(stage.ticks(), "Mine");
}

#[test]
fn the_keyboard_goes_through_the_tags() {
    let mut stage = Stage::new(Mode::List);
    stage.set_tags(&[]);
    stage.open_tags("a.jpg");
    for key in ["down", "down", "down", "up", "space"] {
        stage.key(key);
    }
    assert_eq!(stage.window.next_work(), tag(&["a.jpg"], "Green", true));
}

#[test]
fn the_panel_stays_in_the_window_and_a_press_beside_it_closes_it() {
    let mut stage = Stage::at(Mode::List, "/many");
    stage.set_tags(&[]);
    let edge = point(880., 740.);
    stage.press_with(PointerButton::Secondary, edge);
    stage.choose("Tags…");
    let panel = stage.node(Role::Dialog, "Tags").expect("the panel").bounds;
    assert_eq!((panel.x, panel.bottom()), (880., 792.));
    stage.click_at(point(panel.x - 20., panel.y));
    assert!(!stage.has_tags_panel());
}

#[test]
fn without_tags_the_menu_has_no_item_for_them() {
    let mut stage = Stage::new(Mode::List);
    stage.press_with(PointerButton::Secondary, stage.middle("a.jpg"));
    assert!(stage.node(Role::MenuItem, "Rename").is_some());
    assert!(stage.node(Role::MenuItem, "Tags…").is_none());
}

/// A list of files from many folders, each with its folder and its names.
fn many(files: &[(&str, &[&str])]) -> Folder {
    let trail = vec![Crumb {
        label: "Red".into(),
        path: "tag:Red".into(),
    }];
    let folders = files.iter().map(|(path, names)| {
        let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        (path.to_string(), folder(path, &names).entries)
    });
    Folder::of_many(trail, folders.collect(), 0)
}

impl Stage {
    /// Answers for the list of the files with a tag.
    pub fn list_tag(&mut self, files: &[(&str, &[&str])]) {
        let request = self.window.next_list().expect("it asks for the files");
        assert_eq!(request.place, Place::At("tag:Red".into()));
        self.window
            .listed(&mut self.ui, request.ticket, Ok(many(files)));
        self.frame();
        self.frame();
    }

    /// The window with the files that are red.
    pub fn red(files: &[(&str, &[&str])]) -> Stage {
        let mut stage = Stage::new(Mode::List);
        stage.window.visit("tag:Red");
        stage.frame();
        stage.list_tag(files);
        stage
    }

    /// The words in the rows that start like this, from the top to the bottom.
    fn words_in_rows(&self, start: &str) -> Vec<String> {
        let (mut words, mut nodes) = (Vec::new(), Vec::new());
        nodes.extend(self.tile_nodes().iter().map(|n| n.id));
        while let Some(node) = nodes.pop() {
            let style = self.ui.style(node).expect("a node");
            if style.display == Display::None {
                continue;
            }
            let text = self.ui.text(node).filter(|text| text.starts_with(start));
            let y = self.ui.bounds(node).expect("it is laid out").y;
            words.extend(text.map(|text| (y, text.to_string())));
            nodes.extend(self.ui.children(node));
        }
        words.sort_by(|a, b| a.0.total_cmp(&b.0));
        words.into_iter().map(|(_, text)| text).collect()
    }

    /// Clicks the tile at this place in the list, as names may be there twice.
    fn click_tile(&mut self, index: usize, held: KeyModifiers) {
        // Apart from the last click, so that the two are not a double click.
        self.time += Duration::from_secs(2);
        self.frame();
        let tile = self.tile_nodes()[index].bounds.center();
        self.ui.set_modifiers(held);
        self.click_at(tile);
        self.ui.set_modifiers(KeyModifiers::default());
    }
}

#[test]
fn a_file_in_the_list_of_a_tag_gets_its_new_name_in_its_own_folder() {
    let mut stage = Stage::red(&[("/x", &["a.txt", "b.txt"]), ("/y", &["a.txt"])]);
    assert_eq!(stage.tiles(), ["a.txt", "a.txt", "b.txt"]);
    stage.click_tile(1, KeyModifiers::default());
    stage.key("f2");
    // This name is free there.
    stage.type_text("b");
    stage.key("enter");
    let work = Work::Rename {
        folder: "/y".into(),
        names: vec![("a.txt".into(), "b.txt".into())],
    };
    assert_eq!(stage.window.next_work(), Some(work));
    let outcome = Outcome {
        words: "Renamed a.txt to b.txt".into(),
        made: Some(Selected {
            folder: "/y".into(),
            names: vec!["b.txt".into()],
        }),
        ..Outcome::default()
    };
    stage.window.worked(&mut stage.ui, outcome);
    stage.frame();
    stage.list_tag(&[("/x", &["a.txt", "b.txt"]), ("/y", &["b.txt"])]);
    let selected: Vec<bool> = stage.tile_nodes().iter().map(|n| n.selected).collect();
    assert_eq!(selected, [false, false, true]);
}

#[test]
fn files_of_several_folders_go_together_but_get_no_names_together() {
    let mut stage = Stage::red(&[("/x", &["a.txt"]), ("/y", &["a.txt", "c.txt"])]);
    stage.click_tile(0, KeyModifiers::default());
    stage.click_tile(1, COMMAND);
    stage.key("f2");
    assert!(stage.has_text("Only files of one folder can be renamed together"));
    assert_eq!(stage.window.next_work(), None);

    stage.key("f8");
    let Some(Work::Trash(files)) = stage.window.next_work() else {
        panic!("the files go to the trash");
    };
    let path = |folder| Path::new(folder).join("a.txt");
    let path = |folder| path(folder).to_string_lossy().into_owned();
    assert_eq!(
        (&files.folder[..], files.names),
        ("", vec![path("/x"), path("/y")])
    );
}

#[test]
fn nothing_is_put_into_the_list_of_a_tag() {
    let mut stage = Stage::red(&[("/x", &["a.txt"])]);
    for (key, held) in [("f7", KeyModifiers::default()), ("v", COMMAND)] {
        stage.window.say(&mut stage.ui, "");
        stage.key_with(key, held);
        assert!(stage.has_text("Files cannot be put here"), "{key}");
        assert_eq!(stage.window.next_work(), None);
        assert_eq!(stage.node(Role::Dialog, "New folder"), None);
    }
    stage.key_with("d", COMMAND);
    assert_eq!(stage.window.next_work(), None, "it is no Favourite");
    stage.press_with(PointerButton::Secondary, point(700., 600.));
    assert!(stage.node(Role::MenuItem, "Select all").is_some());
    for item in ["New folder", "Paste", "Add to Favourites"] {
        assert!(stage.node(Role::MenuItem, item).is_none(), "{item}");
    }
}

#[test]
fn the_list_of_a_tag_says_where_each_file_is() {
    let files: [(&str, &[&str]); 2] = [("/x/deep", &["a.txt"]), ("/y", &["a.txt"])];
    let mut stage = Stage::red(&files);
    assert_eq!(stage.words_in_rows("/"), ["/x/deep", "/y"]);
    assert!(stage.has_text("Where"));
    stage.set_tags(&[("/x/deep", "a.txt", &["Red"])]);
    stage.list_tag(&files);
    let help: Vec<String> = stage.tile_nodes().into_iter().map(|n| n.help).collect();
    assert_eq!(help, ["Tags: Red. In /x/deep", "In /y"]);

    stage.window.visit("/home");
    stage.settle();
    assert_eq!(stage.words_in_rows("/"), [""; 0], "all are in one folder");
    assert!(!stage.has_text("Where"));
    assert_eq!(stage.tile("a.jpg").help, "");
}

#[test]
fn a_search_does_not_start_in_the_list_of_a_tag() {
    let mut stage = Stage::red(&[("/x", &["a.txt"])]);
    let held = KeyModifiers {
        shift: true,
        ..COMMAND
    };
    stage.key_with("f", held);
    assert!(stage.has_text("Open a folder to search in it"));
    assert_eq!(stage.window.next_work(), None);
    assert!(stage.node(Role::Button, "New folder").is_none());
}

#[test]
fn the_results_of_a_search_show_the_tags_of_each_file() {
    for mode in [Mode::List, Mode::Grid] {
        let mut stage = Stage::new(mode);
        let ticket = begin(&mut stage, "b");
        let hits = ["/home/Photos", "/home/Work"].map(|folder| hit(folder, "b.txt", 1));
        bring(&mut stage, ticket, hits.into());
        end(&mut stage, ticket, false, 0);
        stage.set_tags(&[("/home/Work", "b.txt", &["Red"])]);
        let help = stage.tile_nodes().into_iter().map(|n| n.help);
        let help: Vec<String> = help.map(|help| help.replace('\\', "/")).collect();
        assert_eq!(help, ["In home/Photos", "Tags: Red. In home/Work"]);
    }
}

#[test]
fn an_empty_list_of_a_tag_says_so() {
    let stage = Stage::red(&[]);
    assert!(stage.has_text("No files have this tag"));
    let stage = Stage::red(&[("/x", &[".secret"])]);
    assert!(stage.has_text("All files with this tag are hidden"));
}

#[test]
fn a_click_on_a_tag_in_the_sidebar_lists_its_files() {
    let mut stage = Stage::new(Mode::List);
    let tag = |(name, color): (&str, u32)| SidebarPlace {
        kind: PlaceKind::Tag(color),
        label: name.into(),
        path: format!("tag:{name}"),
        note: String::new(),
        room: None,
        pinned: false,
    };
    let group = PlaceGroup {
        title: "Tags".into(),
        places: COLORS[..2].iter().copied().map(tag).collect(),
    };
    stage.window.set_places(&mut stage.ui, vec![group]);
    stage.frame();
    let red = stage.button("Red").bounds.center();
    stage.press(red);
    stage.ui.dispatch(Event::MouseUp { pos: red });
    stage.frame();
    stage.list_tag(&[("/x", &["a.txt"]), ("/y", &["b.txt"])]);
    assert_eq!(stage.tiles(), ["a.txt", "b.txt"]);
    assert_eq!(stage.window.path(), Some("tag:Red"));
    // The tabs have the name too, but come later.
    let mut tree = stage.ui.access_tree().into_iter();
    let mut on = |name| tree.find(|n| n.label == name).expect("the place").value;
    assert_eq!(on("Red"), AccessValue::Toggled(true));
    assert_eq!(on("Green"), AccessValue::Toggled(false));

    stage.click("Back");
    assert_eq!(stage.window.path(), Some("/home"));

    // Results stay in their tab.
    stage.settle();
    begin(&mut stage, "x");
    stage.press(red);
    stage.ui.dispatch(Event::MouseUp { pos: red });
    stage.frame();
    stage.list_tag(&[("/x", &["a.txt"])]);
    assert_eq!(tabs(&stage), ["home", "Search: x", "Red"]);
}
