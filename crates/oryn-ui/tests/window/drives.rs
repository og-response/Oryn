use organza::{AccessValue, Paint, Role};
use oryn_ui::{Disk, Mode, PlaceGroup, PlaceKind, SidebarPlace, Theme, View};

use crate::stage::Stage;

const GB: u64 = 1_000_000_000;

fn drives(rooms: &[(&str, Option<(u64, u64)>)]) -> Vec<PlaceGroup> {
    let place = |&(name, room): &(&str, Option<(u64, u64)>)| SidebarPlace {
        kind: PlaceKind::Disk,
        label: name.into(),
        path: format!("/{name}").into(),
        note: String::new(),
        room: room.map(|(free, total)| Disk {
            free: free * GB,
            total: total * GB,
        }),
        pinned: false,
    };
    vec![PlaceGroup {
        title: "Disks and servers".into(),
        places: rooms.iter().map(place).collect(),
    }]
}

impl Stage {
    fn show_drives(&mut self, rooms: &[(&str, Option<(u64, u64)>)]) {
        self.window.set_places(&mut self.ui, drives(rooms));
        self.frame();
    }

    fn meter(&self, drive: &str) -> (f32, Paint) {
        let row = self.button(drive).id;
        let block = self.ui.children(row)[1];
        let track = self.ui.children(block)[0];
        let bar = self.ui.children(track)[0];
        let width = |node| self.ui.bounds(node).expect("it is laid out").w;
        let paint = self.ui.paint(bar).expect("a bar").clone();
        (width(bar) / width(track), paint)
    }
}

#[test]
fn a_drive_shows_how_full_it_is() {
    let mut stage = Stage::new(Mode::List);
    stage.show_drives(&[
        ("C", Some((50, 200))),
        ("T", Some((10, 100))),
        ("N", None),
        ("Odd", Some((5, 0))),
        ("Disc", Some((0, 5))),
    ]);
    assert_eq!(stage.button("Disc").help, "0 KB free of 5.0 GB");
    assert_eq!(stage.button("C").help, "50 GB free of 200 GB");
    assert_eq!(stage.button("T").help, "10 GB free of 100 GB");
    assert_eq!(stage.button("N").help, "");
    let ((used, calm), (nearly, full)) = (stage.meter("C"), stage.meter("T"));
    assert!((used - 0.75).abs() < 0.02, "{used}");
    assert!((nearly - 0.9).abs() < 0.02, "{nearly}");
    assert_ne!(calm.bg, full.bg);
    let height = |name| stage.button(name).bounds.h;
    assert_eq!(height("N"), 30.);
    assert!(height("C") > 45.);
}

#[test]
fn another_room_changes_the_bar_and_leaves_the_places_alone() {
    let mut stage = Stage::new(Mode::List);
    stage.show_drives(&[("C", Some((50, 200))), ("T", None)]);
    let (disk, other) = (stage.button("C").id, stage.button("T").id);
    stage.ui.focus(disk);
    stage.show_drives(&[("C", Some((150, 200))), ("T", Some((1, 2)))]);
    assert_eq!(stage.button("C").id, disk);
    assert_eq!(stage.button("T").id, other);
    assert_eq!(stage.ui.focused(), Some(disk));
    assert_eq!(stage.button("C").help, "150 GB free of 200 GB");
    assert_eq!(stage.button("T").help, "1.0 GB free of 2.0 GB");
    assert!((stage.meter("C").0 - 0.25).abs() < 0.02);
    stage.show_drives(&[("C", None), ("T", Some((1, 2)))]);
    assert_eq!(stage.button("C").bounds.h, 30.);
}

#[test]
fn a_drive_that_goes_or_gets_another_name_is_shown_anew() {
    let mut stage = Stage::new(Mode::List);
    stage.show_drives(&[("C", Some((50, 200))), ("T", Some((1, 2)))]);
    stage.show_drives(&[("C", Some((50, 200)))]);
    assert!(stage.node(Role::Button, "T").is_none());
    stage.show_drives(&[("D", Some((60, 200)))]);
    assert!(stage.node(Role::Button, "C").is_none());
    assert_eq!(stage.button("D").help, "60 GB free of 200 GB");
    assert_eq!(stage.button("D").value, AccessValue::Toggled(false));
}

#[test]
fn a_new_theme_keeps_the_bars() {
    let mut stage = Stage::new(Mode::List);
    stage.show_drives(&[("C", Some((50, 200)))]);
    let dark = stage.meter("C").1.bg;
    let light = View {
        theme: Theme::Light,
        ..View::default()
    };
    stage.window.set_view(&mut stage.ui, light);
    stage.frame();
    assert!((stage.meter("C").0 - 0.75).abs() < 0.02);
    assert_ne!(stage.meter("C").1.bg, dark);
}
