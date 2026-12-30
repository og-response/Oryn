//! Coloured tags on the files.

use std::path::Path;

use organza::style::Display;
use organza::{Color, rgb};
use organza_files::SortKey;
use oryn_ui::{FileView, Mode, OtherPane, Tag, Tags};

use crate::stage::Stage;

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
        let (mut dots, mut nodes) = (Vec::new(), vec![self.tile(name).id]);
        while let Some(node) = nodes.pop() {
            let style = self.ui.style(node).expect("a node");
            if style.display == Display::None {
                continue;
            }
            let bounds = self.ui.bounds(node).expect("it is laid out");
            let paint = self.ui.paint(node).expect("a node");
            if (bounds.w, bounds.h) == (8., 8.) && paint.bg.is_visible() {
                dots.push((bounds.x, paint.bg));
            }
            nodes.extend(self.ui.children(node));
        }
        dots.sort_by(|a, b| a.0.total_cmp(&b.0));
        dots.into_iter().map(|(_, color)| color).collect()
    }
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
        organza::KeyModifiers {
            shift: cfg!(target_os = "macos"),
            ..crate::stage::COMMAND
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
