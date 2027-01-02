use std::path::PathBuf;

use organza::{AccessValue, Color, Role, size};
use oryn_ui::{
    Accent, Backdrop, FoldersFirst, Layout, Mode, PictureRequest, Removal, Scale, Setting,
    Settings, SideGroup, SpeedLimit, Theme, View, Work,
};

use crate::stage::{COMMAND, Stage};

fn pick(stage: &mut Stage, menu: &str, item: &str) {
    let button = stage.node(Role::PopUpButton, menu).expect(menu);
    stage.click_at(button.bounds.center());
    let item = stage.node(Role::MenuItem, item).expect(item);
    stage.click_at(item.bounds.center());
}

fn says(stage: &Stage, menu: &str) -> AccessValue {
    stage.node(Role::PopUpButton, menu).expect(menu).value
}

fn text(words: &str) -> AccessValue {
    AccessValue::Text(words.into())
}

fn focused(stage: &Stage) -> String {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.focused).expect("a focus").label
}

fn open(section: &str) -> Stage {
    let mut stage = Stage::new(Mode::List);
    stage.show_settings(Settings::default());
    stage.show_section(section);
    stage
}

fn set(setting: Setting) -> Option<Work> {
    Some(Work::Set(setting))
}

fn look(stage: &Stage) -> (Theme, Accent) {
    let view = stage.window.view();
    (view.theme, view.accent)
}

#[test]
fn another_theme_comes_at_once_and_the_panel_stays() {
    let mut stage = open("Appearance");
    for (item, theme) in [
        ("Light", Some(Theme::Light)),
        ("Dark", Some(Theme::Dark)),
        ("As the system", None),
    ] {
        pick(&mut stage, "Theme", item);
        assert_eq!(stage.window.next_work(), set(Setting::Theme(theme)));
        assert_eq!(look(&stage).0, theme.unwrap_or_default());
        assert_eq!(says(&stage, "Theme"), text(item));
        assert_eq!(focused(&stage), "Theme");
    }
    stage.key("escape");
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn the_window_can_be_whole_and_a_theme_with_its_own_colour_offers_no_other() {
    let mut stage = open("Appearance");
    for (item, layout) in [
        ("Without gaps", Layout::Whole),
        ("Islands", Layout::Islands),
    ] {
        pick(&mut stage, "Look of the window", item);
        assert_eq!(stage.window.next_work(), set(Setting::Layout(layout)));
        assert_eq!(stage.window.view().layout, layout);
        assert_eq!(focused(&stage), "Look of the window");
    }
    for (item, theme, offers) in [
        ("Space", Theme::Space, true),
        ("Currant", Theme::Currant, false),
        ("Sand", Theme::Sand, false),
        ("Mint", Theme::Mint, false),
        ("Rolyn", Theme::Rolyn, true),
        ("Rolyn, dark", Theme::RolynDark, true),
    ] {
        pick(&mut stage, "Theme", item);
        assert_eq!(stage.window.next_work(), set(Setting::Theme(Some(theme))));
        assert_eq!(look(&stage).0, theme);
        assert_eq!(stage.node(Role::Button, "Blue").is_some(), offers);
    }
}

fn asked_to_choose(stage: &mut Stage) -> (u32, String) {
    match stage.window.next_work() {
        Some(Work::ChooseFile { ticket, start, .. }) => (ticket, start),
        other => panic!("{other:?}"),
    }
}

fn wait_for_picture(stage: &mut Stage) -> Option<PictureRequest> {
    std::iter::from_fn(|| stage.window.next_picture()).find(|r| r.file.starts_with("sea"))
}

#[test]
fn a_glow_or_a_picture_of_the_user_is_behind_the_files() {
    let mut stage = open("Appearance");
    let menu = "Background";
    for (item, backdrop) in [("Glow", Backdrop::Glow), ("One colour", Backdrop::None)] {
        pick(&mut stage, menu, item);
        assert_eq!(stage.window.next_work(), set(Setting::Backdrop(backdrop)));
        assert_eq!(stage.window.view().backdrop, backdrop);
        assert_eq!(focused(&stage), menu);
    }
    pick(&mut stage, menu, "Your picture");
    let (ticket, start) = asked_to_choose(&mut stage);
    assert_eq!(start, stage.window.path().expect("a folder"));
    assert_eq!(stage.window.view().backdrop, Backdrop::None);
    let found = |stage: &mut Stage, ticket, found: Result<&str, &str>| {
        let found = found.map(|path| PathBuf::from(path).into());
        stage
            .window
            .found(&mut stage.ui, ticket, found.map_err(String::from));
        stage.settle();
    };
    found(&mut stage, ticket, Err(""));
    assert_eq!(stage.window.next_work(), None);
    pick(&mut stage, menu, "Your picture");
    let (ticket, _) = asked_to_choose(&mut stage);
    found(&mut stage, ticket + 1, Ok("/pictures/other.jpg"));
    assert_eq!(stage.window.next_work(), None);
    found(&mut stage, ticket, Ok("/pictures/sea.jpg"));
    let picture = |path: &str| set(Setting::Picture(path.into()));
    assert_eq!(stage.window.next_work(), picture("/pictures/sea.jpg"));
    assert_eq!(stage.window.view().backdrop, Backdrop::Picture);
    assert!(stage.has_text("sea.jpg"));
    let asked = wait_for_picture(&mut stage).expect("the picture is made");
    assert_eq!(asked.folder, "/pictures".into());
    stage.window.pictured(&mut stage.ui, asked.ticket, None);
    stage.settle();
    assert!(stage.has_text("sea.jpg cannot be shown behind the files"));

    stage.click("Choose a picture for the background");
    let (ticket, start) = asked_to_choose(&mut stage);
    assert_eq!(start, "/pictures");
    found(&mut stage, ticket, Ok("/pictures/sea 2.jpg"));
    assert_eq!(stage.window.next_work(), picture("/pictures/sea 2.jpg"));
    let asked = wait_for_picture(&mut stage).expect("the other picture");
    assert_eq!(asked.file, "sea 2.jpg");
    pick(&mut stage, menu, "Glow");
    pick(&mut stage, menu, "Your picture");
    let glow = set(Setting::Backdrop(Backdrop::Glow));
    assert_eq!(stage.window.next_work(), glow);
    let again = set(Setting::Backdrop(Backdrop::Picture));
    assert_eq!(stage.window.next_work(), again);
    let asked = wait_for_picture(&mut stage).expect("the picture once more");
    stage.key("escape");
    stage.window.pictured(&mut stage.ui, asked.ticket, None);
    stage.settle();
    assert!(stage.has_text("sea 2.jpg cannot be shown behind the files"));
}

#[test]
fn glass_is_offered_where_the_system_has_it_and_is_as_dark_as_the_theme() {
    let mut stage = open("Appearance");
    let menu = "Background";
    let button = stage.node(Role::PopUpButton, menu).expect(menu);
    stage.click_at(button.bounds.center());
    assert!(stage.node(Role::MenuItem, "Glow").is_some());
    assert!(stage.node(Role::MenuItem, "Glass").is_none());

    let mut stage = Stage::new(Mode::List);
    stage.ui.set_native_glass(true);
    stage.show_settings(Settings::default());
    stage.show_section("Appearance");
    assert!(stage.ui.glass_panels().is_empty());
    assert_eq!(stage.ui.dark_glass(), Some(true));
    pick(&mut stage, menu, "Glass");
    let glass = set(Setting::Backdrop(Backdrop::Glass));
    assert_eq!(stage.window.next_work(), glass);
    for (item, theme) in [("Light", Theme::Light), ("Space", Theme::Space)] {
        pick(&mut stage, "Theme", item);
        assert_eq!(stage.ui.glass_panels().len(), 1);
        assert_eq!(stage.ui.dark_glass(), Some(theme == Theme::Space));
    }
    pick(&mut stage, menu, "One colour");
    assert!(stage.ui.glass_panels().is_empty());
}

#[test]
fn the_theme_of_the_system_counts_until_the_user_chooses_one() {
    let mut stage = Stage::new(Mode::List);
    let light = Settings {
        system_theme: Theme::Light,
        ..Settings::default()
    };
    stage
        .window
        .set_settings(&mut stage.ui, light.clone(), None);
    assert_eq!(look(&stage).0, Theme::Light);
    let dark = Settings {
        theme: Some(Theme::Dark),
        ..light
    };
    stage.window.set_settings(&mut stage.ui, dark, None);
    assert_eq!(look(&stage).0, Theme::Dark);
}

#[test]
fn a_colour_comes_at_once_and_goes_back_when_it_is_not_kept() {
    let mut stage = open("Appearance");
    let on = |stage: &Stage, label: &str| stage.button(label).value;
    assert_eq!(on(&stage, "Blue"), AccessValue::Toggled(true));
    let before = stage.window.view();
    for (label, accent) in [("Green", Accent::Emerald), ("Grey", Accent::Mono)] {
        stage.click(label);
        assert_eq!(stage.window.next_work(), set(Setting::Accent(accent)));
        assert_eq!(look(&stage), (Theme::Dark, accent));
        assert_eq!(on(&stage, label), AccessValue::Toggled(true));
        assert_eq!(on(&stage, "Blue"), AccessValue::Toggled(false));
        assert_eq!(focused(&stage), label);
    }
    let why = Some("The disk is full");
    stage
        .window
        .set_settings(&mut stage.ui, Settings::default(), why);
    stage.settle();
    assert_eq!(stage.window.view(), before);
    assert_eq!(on(&stage, "Blue"), AccessValue::Toggled(true));
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn the_settings_open_where_they_were_left() {
    let mut stage = open("Files");
    stage.key("escape");
    stage.key_with(",", COMMAND);
    assert!(stage.node(Role::PopUpButton, "Folders first").is_some());
    assert!(stage.node(Role::PopUpButton, "Theme").is_none());
}

#[test]
fn another_size_makes_all_larger_and_the_panel_still_fits() {
    let mut stage = open("Appearance");
    let width = stage.ui.viewport().w;
    for scale in Scale::ALL {
        pick(&mut stage, "Size", &format!("{} %", scale.percent()));
        if scale != Scale::default() {
            assert_eq!(stage.window.next_work(), set(Setting::Scale(scale)));
        }
        stage.ui.set_window(size(width, 800.), 2.);
        stage.settle();
        let factor = f32::from(scale.percent()) / 100.;
        let view = stage.ui.viewport();
        assert!((view.w * factor - width).abs() < 1., "{scale:?}: {view:?}");
        let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
        assert!(panel.bounds.y >= 0. && panel.bounds.bottom() <= view.h);
        while stage.window.next_work().is_some() {}
    }
    assert_eq!(Scale::of(125).percent(), 125);
    assert_eq!(Scale::of(1).percent(), 100);
}

#[test]
fn folders_stand_among_the_files_when_the_user_wants_that() {
    let mut stage = Stage::new(Mode::List);
    let mixed = ["a.jpg", "b.txt", "c.pdf", "Photos", "Work"];
    let first = ["Photos", "Work", "a.jpg", "b.txt", "c.pdf"];
    assert_eq!(stage.tiles(), first);
    stage.click("b.txt");
    stage.show_settings(Settings::default());
    stage.show_section("Files");
    pick(&mut stage, "Folders first", "Never");
    let never = Setting::Folders(FoldersFirst::Never);
    assert_eq!(stage.window.next_work(), set(never));
    stage.key("escape");
    assert_eq!(stage.tiles(), mixed);
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.click("Name");
    let mut turned = mixed;
    turned.reverse();
    assert_eq!(stage.tiles(), turned);
    stage.click("Name");
    stage.key_with(",", COMMAND);
    pick(&mut stage, "Folders first", "Except by date");
    stage.key("escape");
    assert_eq!(stage.tiles(), first);
    stage.click("Modified");
    stage.click("Modified");
    assert_eq!(stage.tiles()[3..], ["Work", "Photos"]);
}

#[test]
fn both_panes_have_their_folders_in_one_way() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    let never = Settings {
        folders: FoldersFirst::Never,
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, never, None);
    stage.settle();
    for side in ["left", "right"] {
        let tiles = stage.tiles_in(&stage.side(side));
        assert_eq!(tiles[0].label, "a.jpg", "{side}");
    }
}

#[test]
fn delete_asks_first_or_deletes_for_good_as_the_user_chose() {
    let mut stage = Stage::new(Mode::List);
    let works = |stage: &mut Stage| std::iter::from_fn(|| stage.window.next_work()).last();
    stage.click("b.txt");
    stage.key("f8");
    assert!(matches!(works(&mut stage), Some(Work::Trash(_))));
    for (item, removal, title) in [
        ("Ask, then move to", Removal::AskThenTrash, "Move to"),
        (
            "Delete permanently",
            Removal::ForGood,
            "Delete permanently?",
        ),
    ] {
        stage.show_settings(Settings::default());
        stage.show_section("Files");
        let menu = "When you delete files";
        let button = stage.node(Role::PopUpButton, menu).expect(menu);
        stage.click_at(button.bounds.center());
        let mut tree = stage.ui.access_tree().into_iter();
        let item = tree.find(|n| n.role == Role::MenuItem && n.label.starts_with(item));
        stage.click_at(item.expect("the item").bounds.center());
        assert_eq!(works(&mut stage), set(Setting::Removal(removal)));
        stage.key("escape");
        stage.key("f8");
        let mut tree = stage.ui.access_tree().into_iter();
        assert!(tree.any(|n| n.label.starts_with(title) && n.label.ends_with('?')));
        assert_eq!(works(&mut stage), None);
        stage.key("escape");
        assert_eq!(works(&mut stage), None);
        stage.key("f8");
        stage.key("enter");
        let work = works(&mut stage);
        match removal {
            Removal::ForGood => assert_eq!(work, None, "the keyboard is on Cancel"),
            _ => assert!(matches!(work, Some(Work::Trash(_))), "{work:?}"),
        }
    }
    assert!(stage.node(Role::Button, "Trash").is_none());
    assert!(stage.node(Role::Button, "Delete").is_some());
}

#[test]
fn the_groups_of_the_sidebar_have_a_switch_each() {
    let mut stage = open("Sidebar and toolbar");
    for (label, group) in [
        ("Favourites", SideGroup::Favourites),
        ("Disks and servers", SideGroup::Disks),
        ("Saved searches", SideGroup::Searches),
        ("Tags", SideGroup::Tags),
    ] {
        for shown in [false, true] {
            let switch = stage.node(Role::Switch, label).expect(label);
            assert_eq!(switch.value, AccessValue::Toggled(!shown));
            stage.click_at(switch.bounds.center());
            assert_eq!(stage.window.next_work(), set(Setting::Group(group, shown)));
        }
    }
}

#[test]
fn a_window_that_opens_has_the_colours_it_is_given() {
    let mut stage = Stage::new(Mode::Grid);
    let view = View {
        theme: Theme::Light,
        accent: Accent::Purple,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, view);
    let settings = Settings {
        theme: Some(Theme::Light),
        accent: Accent::Purple,
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.settle();
    assert_eq!(stage.window.view(), view);
}

#[test]
fn copies_are_checked_and_slowed_down_when_the_user_says_so() {
    let mut stage = Stage::new(Mode::List);
    let works = |stage: &mut Stage| stage.window.next_work();
    let set = |setting| Some(Work::Set(setting));
    let settings = Settings {
        limit: SpeedLimit(30),
        ..Settings::default()
    };
    stage.show_settings(settings);
    stage.show_section("Files");
    let switch = stage.node(Role::Switch, "Check copies").expect("a switch");
    stage.ui.focus(switch.id);
    stage.key("space");
    assert_eq!(works(&mut stage), set(Setting::CheckCopies(true)));
    let menu = stage.node(Role::PopUpButton, "Copy speed").expect("a menu");
    assert_eq!(menu.value, AccessValue::Text("30 MB per second".into()));
    stage.ui.focus(menu.id);
    stage.key("enter");
    let item = stage.node(Role::MenuItem, "5 MB per second");
    stage.click_at(item.expect("the item").bounds.center());
    assert_eq!(works(&mut stage), set(Setting::Limit(SpeedLimit(5))));
    let home = stage.node(Role::Switch, "Start in the home folder");
    stage.ui.focus(home.expect("a switch").id);
    stage.key("space");
    assert_eq!(works(&mut stage), set(Setting::StartAtHome(true)));
}

#[test]
fn the_button_that_deletes_for_good_can_be_read_in_every_theme() {
    for theme in Theme::ALL {
        let mut stage = Stage::new(Mode::List);
        let settings = Settings {
            theme: Some(theme),
            removal: Removal::ForGood,
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        stage.settle();
        stage.click("b.txt");
        stage.key("f8");
        let all = stage.ui.access_tree().into_iter();
        let button = all.filter(|n| n.role == Role::Button && n.label == "Delete");
        let inks: Vec<_> = button
            .filter_map(|n| stage.ui.paint(n.id)?.text_color)
            .collect();
        assert_eq!(inks, [Color::WHITE], "{theme:?}");
    }
}

/// The radius of each rounded box that the list of files lies in, from the nearest one out.
fn corners_around_files(stage: &Stage) -> Vec<f32> {
    let list = stage.node(Role::List, "Files").expect("the files");
    std::iter::successors(Some(list.id), |&node| stage.ui.parent(node))
        .filter_map(|node| stage.ui.paint(node).map(|paint| paint.radius.tl))
        .filter(|&radius| radius > 0.)
        .collect()
}

#[test]
fn the_card_of_the_files_is_square_only_while_the_processor_draws_the_window() {
    let mut stage = Stage::new(Mode::Grid);
    let round = corners_around_files(&stage);
    assert_eq!(round.len(), 1);
    stage.ui.set_drawn_in_software(true);
    stage.frame();
    assert_eq!(corners_around_files(&stage), Vec::<f32>::new());
    // Another theme builds the page anew.
    pick_theme(&mut stage, Theme::Light);
    assert_eq!(corners_around_files(&stage), Vec::<f32>::new());
    stage.ui.set_drawn_in_software(false);
    stage.frame();
    assert_eq!(corners_around_files(&stage), round);
}

fn pick_theme(stage: &mut Stage, theme: Theme) {
    let view = stage.window.view();
    stage.window.set_view(&mut stage.ui, View { theme, ..view });
    stage.frame();
}
