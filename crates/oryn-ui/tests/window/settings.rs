use organza::{AccessNode, AccessValue, Event, PointerButton, Rect, Role, point, size};
use oryn_ui::{
    Clash, Clashes, Comparer, Facts, Mode, Setting, Settings, Theme, TitleBar, View, Work,
};

use crate::stage::{COMMAND, Stage};

fn is_open(stage: &Stage) -> bool {
    stage.node(Role::Dialog, "Settings").is_some()
}

fn switch(stage: &Stage) -> AccessNode {
    let switch = stage.node(Role::Switch, "Look for updates");
    switch.expect("the switch")
}

fn focused(stage: &Stage) -> Option<String> {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|n| n.focused).map(|n| n.label)
}

#[test]
fn the_button_in_the_sidebar_opens_the_settings_and_a_press_beside_them_closes_them() {
    let mut stage = Stage::new(Mode::List);
    let settings = Settings {
        updates: Some(false),
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.click("Settings");
    stage.show_section("Updates");
    let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
    assert_eq!(switch(&stage).value, AccessValue::Toggled(false));
    assert!(switch(&stage).help.contains("every four hours"));
    stage.click_at(point(panel.bounds.x + 30., panel.bounds.bottom() - 5.));
    assert!(is_open(&stage), "a press in the panel");
    stage.click_at(point(panel.bounds.x - 30., panel.bounds.y));
    assert!(!is_open(&stage));
    stage.click("Settings");
    stage.click("Close");
    assert!(!is_open(&stage));
}

#[test]
fn the_switch_asks_for_what_it_shows() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    stage.show_section("Updates");
    let mut works = Vec::new();
    for on in [false, true] {
        stage.click_at(switch(&stage).bounds.center());
        assert_eq!(switch(&stage).value, AccessValue::Toggled(on));
        works.push(stage.window.next_work());
    }
    stage.ui.focus(switch(&stage).id);
    for _ in 0..2 {
        assert!(stage.send_key("space"));
    }
    stage.settle();
    assert_eq!(switch(&stage).value, AccessValue::Toggled(true));
    works.extend([stage.window.next_work(), stage.window.next_work()]);
    let set = |on| Some(Work::Set(Setting::Updates(on)));
    assert_eq!(works, [set(false), set(true), set(false), set(true)]);
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_keyboard_goes_into_the_settings_stays_there_and_comes_back() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
    stage.open_settings(Some(true));
    for label in [
        "Settings",
        "Close",
        "Appearance",
        "Files",
        "Sidebar and toolbar",
        "Programs and keys",
        "Updates",
        "Language",
        "Theme",
        "Look of the window",
        "Background",
        "Blue",
        "Ocean",
        "Orange",
        "Green",
        "Purple",
        "Grey",
        "Size",
        "Close",
    ] {
        assert_eq!(focused(&stage).as_deref(), Some(label));
        stage.key("tab");
    }
    stage.key("down");
    stage.key("escape");
    assert!(!is_open(&stage));
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
    assert_eq!(stage.selected(), ["b.txt"]);
    stage.key_with("f", COMMAND);
    stage.open_settings(None);
    assert_eq!(focused(&stage).as_deref(), Some("Settings"));
    stage.key("tab");
    assert_eq!(focused(&stage).as_deref(), Some("Close"));
    stage.key("enter");
    assert!(!is_open(&stage));
    assert_eq!(focused(&stage).as_deref(), Some("Search"));
}

#[test]
fn a_key_that_is_still_held_from_opening_changes_nothing() {
    for key in ["enter", "space"] {
        let mut stage = Stage::new(Mode::List);
        let settings = Settings {
            updates: Some(true),
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        let button = stage.button("Settings").id;
        stage.ui.focus(button);
        for _ in 0..5 {
            stage.key(key);
            assert!(is_open(&stage));
        }
        assert_eq!(stage.window.next_work(), Some(Work::FindComparers));
        assert_eq!(stage.window.next_work(), None);
    }
}

#[test]
fn only_the_main_button_of_the_mouse_closes_the_settings() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let pos = point(20., 200.);
    for button in [
        PointerButton::Secondary,
        PointerButton::Back,
        PointerButton::Forward,
    ] {
        stage.ui.dispatch(Event::ButtonDown { pos, button });
        stage.settle();
        assert!(is_open(&stage), "{button:?}");
    }
    stage.click_at(pos);
    assert!(!is_open(&stage));
}

#[test]
fn a_question_of_the_host_closes_the_settings() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let facts = Facts::default();
    let clash = Clash {
        name: "a.jpg".into(),
        coming: facts,
        there: facts,
    };
    let clashes = Clashes {
        moves: false,
        from: "Photos".into(),
        to: "Work".into(),
        count: 1,
        files: vec![clash],
    };
    stage.window.ask(&mut stage.ui, clashes);
    stage.settle();
    assert!(!is_open(&stage));
    stage.key("escape");
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
    let why = Some("The disk is full");
    stage
        .window
        .set_settings(&mut stage.ui, Settings::default(), why);
    stage.frame();
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn the_key_opens_nothing_above_a_dialog_a_panel_or_a_menu() {
    let mut stage = Stage::new(Mode::List);
    stage.key("f7");
    assert!(stage.key_with(",", COMMAND));
    assert!(!is_open(&stage));
    assert!(stage.node(Role::Dialog, "New folder").is_some());
    stage.key("escape");
    stage.open_view_panel();
    assert!(stage.key_with(",", COMMAND));
    assert!(!is_open(&stage));
    stage.key("escape");
    stage.open_settings(Some(true));
    assert!(stage.key_with(",", COMMAND));
    assert_eq!(stage.ui.overlays().len(), 1);
    stage.key("escape");
    assert!(!is_open(&stage));
}

#[test]
fn the_key_works_without_the_sidebar_and_the_panel_is_in_the_middle() {
    let mut stage = Stage::with_title_bar(TitleBar::System, Mode::List);
    stage.click("Hide sidebar");
    for (width, height) in [(1200., 800.), (640., 420.), (400., 420.)] {
        stage.ui.set_viewport(size(width, height), 2.);
        stage.settle();
        for updates in [Some(true), None] {
            stage.open_settings(updates);
            let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
            let (middle, all) = (panel.bounds.center(), panel.bounds);
            assert!((middle.x - width / 2.).abs() < 1.);
            assert!((middle.y - height / 2.).abs() < 1.);
            assert!(all.y >= 0., "at {width} it is at {all:?}");
            assert_eq!(all.w, (width - 40.).min(680.));
            stage.key("escape");
        }
    }
}

#[test]
fn the_settings_stay_open_while_the_sidebar_goes_and_the_keyboard_is_not_lost() {
    let mut stage = Stage::new(Mode::List);
    let button = stage.button("Settings").id;
    stage.ui.focus(button);
    stage.key("enter");
    assert!(is_open(&stage));
    stage.ui.set_viewport(size(640., 700.), 2.);
    stage.settle();
    assert!(is_open(&stage));
    stage.key("escape");
    assert_eq!(focused(&stage).as_deref(), Some("Files"));
}

#[test]
fn a_change_that_is_not_kept_says_why_also_when_the_panel_is_closed() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    let settings = Settings {
        updates: Some(true),
        ..Settings::default()
    };
    let why = Some("The disk is full");
    stage
        .window
        .set_settings(&mut stage.ui, settings.clone(), why);
    stage.frame();
    assert!(stage.has_text("The disk is full"));
    stage.key("escape");
    assert!(!stage.has_text("The disk is full"));
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.frame();
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn another_theme_closes_the_settings_and_keeps_their_values() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(false));
    let view = View {
        theme: Theme::Light,
        ..stage.window.view()
    };
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert!(!is_open(&stage));
    stage.key_with(",", COMMAND);
    stage.show_section("Updates");
    assert_eq!(switch(&stage).value, AccessValue::Toggled(false));
}

fn comparing(compare: Comparer) -> Settings {
    Settings {
        updates: Some(true),
        compare,
        comparers: Some(vec!["Meld".into(), "VS Code".into()]),
        ..Settings::default()
    }
}

fn program(name: &str) -> Comparer {
    Comparer::Program(name.into())
}

fn menu(stage: &Stage) -> AccessNode {
    let menu = stage.node(Role::PopUpButton, "Compare files with");
    menu.expect("the menu")
}

fn chosen(stage: &Stage) -> String {
    match menu(stage).value {
        AccessValue::Text(words) => words,
        other => panic!("{other:?}"),
    }
}

fn pick(stage: &mut Stage, item: &str) -> Vec<String> {
    stage.click_at(menu(stage).bounds.center());
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.role == Role::MenuItem);
    let at = tree.iter().find(|n| n.label == item).expect(item);
    stage.click_at(at.bounds.center());
    tree.into_iter().map(|n| n.label).collect()
}

fn command(stage: &Stage) -> Option<AccessNode> {
    stage.node(Role::TextField, "Command")
}

#[test]
fn the_menu_has_the_programs_that_are_found_and_asks_for_the_one_that_is_picked() {
    let mut stage = Stage::new(Mode::List);
    stage.show_programs(comparing(Comparer::Automatic));
    assert_eq!(chosen(&stage), "Automatic (Meld)");
    let items = pick(&mut stage, "VS Code");
    let right = ["Automatic (Meld)", "Meld", "VS Code", "Own command"];
    assert_eq!(items, right);
    let set = |with| Some(Work::Set(Setting::Compare(with)));
    assert_eq!(stage.window.next_work(), set(program("VS Code")));
    assert_eq!(chosen(&stage), "VS Code");
    assert_eq!(focused(&stage).as_deref(), Some("Compare files with"));
    pick(&mut stage, "Automatic (Meld)");
    assert_eq!(stage.window.next_work(), set(Comparer::Automatic));
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_menu_works_with_the_keyboard_and_escape_closes_it_alone() {
    let mut stage = Stage::new(Mode::List);
    stage.show_programs(comparing(Comparer::Automatic));
    stage.ui.focus(menu(&stage).id);
    stage.key("down");
    assert_eq!(stage.ui.overlays().len(), 2);
    stage.key("escape");
    assert!(is_open(&stage));
    assert_eq!(stage.window.next_work(), None);
    for key in ["enter", "down", "enter"] {
        stage.key(key);
    }
    let set = Work::Set(Setting::Compare(program("Meld")));
    assert_eq!(stage.window.next_work(), Some(set));
}

#[test]
fn the_menu_says_when_nothing_is_found_and_when_what_was_chosen_is_gone() {
    let mut stage = Stage::new(Mode::List);
    let settings = |compare, comparers| Settings {
        comparers,
        ..comparing(compare)
    };
    for (compare, comparers, right, about) in [
        (Comparer::Automatic, None, "Automatic", "is looking for"),
        (Comparer::Automatic, Some(vec![]), "None found", "found no"),
        (program("Meld"), None, "Meld", "is looking for"),
        (
            program("Meld"),
            Some(vec![]),
            "Meld (not found)",
            "found no",
        ),
        (
            program("Meld"),
            Some(vec!["KDiff3".into()]),
            "Meld (not found)",
            "Opens two files",
        ),
    ] {
        stage.show_programs(settings(compare, comparers));
        assert_eq!(chosen(&stage), right);
        let tree = stage.ui.access_tree();
        assert!(tree.iter().any(|n| n.label.contains(about)), "{about}");
        stage.key("escape");
    }
}

#[test]
fn programs_that_are_found_while_the_panel_is_open_come_into_the_menu() {
    let mut stage = Stage::new(Mode::List);
    let mut settings = comparing(Comparer::Automatic);
    let found = settings.comparers.take().unwrap();
    stage.show_programs(settings);
    pick(&mut stage, "Own command");
    stage.type_text("mydiff");
    stage.window.set_comparers(&mut stage.ui, found);
    stage.settle();
    assert_eq!(chosen(&stage), "Own command");
    assert_eq!(focused(&stage).as_deref(), Some("Command"));
    let typed = AccessValue::Text("mydiff".into());
    assert_eq!(command(&stage).expect("the field").value, typed);
    assert_eq!(pick(&mut stage, "Meld").len(), 4);
}

#[test]
fn programs_that_are_found_leave_an_open_menu_open_and_are_in_the_next_one() {
    let mut stage = Stage::new(Mode::List);
    let mut settings = comparing(Comparer::Automatic);
    let found = settings.comparers.take().unwrap();
    stage.show_programs(settings);
    stage.click_at(menu(&stage).bounds.center());
    let open = stage.ui.overlays();
    assert_eq!(open.len(), 2);
    stage.window.set_comparers(&mut stage.ui, found);
    stage.settle();
    assert_eq!(stage.ui.overlays(), open);
    assert_eq!(focused(&stage).as_deref(), Some("Automatic"));
    stage.key("escape");
    assert!(is_open(&stage));
    assert_eq!(chosen(&stage), "Automatic (Meld)");
    assert_eq!(focused(&stage).as_deref(), Some("Compare files with"));
    assert_eq!(pick(&mut stage, "Meld").len(), 4);
    assert_eq!(chosen(&stage), "Meld");
}

#[test]
fn programs_that_are_found_leave_the_words_about_a_change_that_is_not_kept() {
    let mut stage = Stage::new(Mode::List);
    let mut settings = comparing(Comparer::Automatic);
    let found = settings.comparers.take().unwrap();
    stage.show_programs(settings.clone());
    let why = Some("The disk is full");
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.window.set_comparers(&mut stage.ui, found);
    stage.settle();
    assert_eq!(chosen(&stage), "Automatic (Meld)");
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn a_command_is_kept_only_when_the_user_says_so() {
    let mut stage = Stage::new(Mode::List);
    stage.show_programs(comparing(Comparer::Automatic));
    assert!(command(&stage).is_none());
    pick(&mut stage, "Own command");
    assert_eq!(chosen(&stage), "Own command");
    assert_eq!(focused(&stage).as_deref(), Some("Command"));
    stage.type_text("mydiff -x");
    assert_eq!(stage.window.next_work(), None);
    let set = |line: &str| {
        let with = Comparer::Command(line.into());
        Some(Work::Set(Setting::Compare(with)))
    };
    stage.key("enter");
    assert_eq!(stage.window.next_work(), set("mydiff -x"));
    let (settings, why) = (comparing(Comparer::Automatic), Some("The disk is full"));
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.settle();
    assert!(stage.has_text("The disk is full"));
    let typed = AccessValue::Text("mydiff -x".into());
    assert_eq!(command(&stage).expect("the field").value, typed);
    stage.ui.focus(stage.button("Save").id);
    stage.key("space");
    assert_eq!(stage.window.next_work(), set("mydiff -x"));
    let kept = comparing(Comparer::Command("mydiff -x".into()));
    stage.window.set_settings(&mut stage.ui, kept, None);
    stage.settle();
    assert!(!stage.has_text("The disk is full"));
    assert_eq!(chosen(&stage), "Own command");
    assert!(stage.button("Save").disabled, "it is kept");
    assert_eq!(focused(&stage).as_deref(), Some("Command"));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None);
    stage.type_text("y");
    assert!(!stage.button("Save").disabled);
    stage.key("escape");
    stage.key_with(",", COMMAND);
    assert_eq!(command(&stage).expect("the field").value, typed);
}

#[test]
fn the_program_from_before_can_be_picked_in_place_of_a_command() {
    let mut stage = Stage::new(Mode::List);
    stage.show_programs(comparing(program("Meld")));
    pick(&mut stage, "Own command");
    pick(&mut stage, "Meld");
    assert!(command(&stage).is_none());
    assert_eq!(chosen(&stage), "Meld");
    assert!(is_open(&stage));
}

#[test]
fn a_program_that_is_not_kept_leaves_the_menu_as_it_was() {
    let mut stage = Stage::new(Mode::List);
    stage.show_programs(comparing(program("Meld")));
    pick(&mut stage, "VS Code");
    let why = Some("The disk is full");
    let settings = comparing(program("Meld"));
    stage.window.set_settings(&mut stage.ui, settings, why);
    stage.settle();
    assert_eq!(chosen(&stage), "Meld");
    assert!(stage.has_text("The disk is full"));
}

#[test]
fn the_settings_fit_a_small_window() {
    for bar in [TitleBar::System, TitleBar::Mac, TitleBar::Page] {
        let mut stage = Stage::with_title_bar(bar, Mode::List);
        stage.ui.set_viewport(size(400., 480.), 2.);
        stage.settle();
        stage.show_programs(comparing(Comparer::Command("a long command ".repeat(20))));
        let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
        let save = stage.button("Save");
        let field = command(&stage).expect("the field");
        for node in [&menu(&stage), &save, &field] {
            assert!(node.bounds.x >= panel.bounds.x);
            assert!(node.bounds.right() <= panel.bounds.right());
            assert!(node.bounds.bottom() <= panel.bounds.bottom(), "{bar:?}");
        }
        assert!(field.bounds.right() <= save.bounds.x);
    }
}

#[test]
fn the_panel_scrolls_in_a_window_that_is_too_low_for_it() {
    let mut stage = Stage::new(Mode::List);
    stage.ui.set_viewport(size(640., 420.), 2.);
    stage.settle();
    stage.open_settings(Some(true));
    let why = "The disk is full. ".repeat(40);
    let settings = Settings::default();
    stage
        .window
        .set_settings(&mut stage.ui, settings, Some(&why));
    stage.settle();
    let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
    assert!(panel.bounds.y >= 20. && panel.bounds.bottom() <= 400.);
    let close = stage.button("Close").bounds;
    assert!(panel.bounds.contains(close.center()), "{close:?}");
}

#[test]
fn tab_and_the_wheel_bring_every_option_into_view_in_the_smallest_window() {
    let mut stage = Stage::new(Mode::List);
    stage.ui.set_viewport(size(640., 420.), 2.);
    stage.settle();
    let settings = comparing(Comparer::Command("mydiff".into()));
    stage.show_programs(settings.clone());
    let why = "The disk is full. ".repeat(60);
    stage
        .window
        .set_settings(&mut stage.ui, settings, Some(&why));
    stage.settle();
    let panel = stage.node(Role::Dialog, "Settings").expect("the panel");
    let panel = panel.bounds;
    assert!(panel.y >= 20. && panel.bottom() <= 400., "{panel:?}");
    let inside = |b: Rect| b.y >= panel.y && b.bottom() <= panel.bottom();
    let tabs = [
        "Appearance",
        "Files",
        "Sidebar and toolbar",
        "Programs and keys",
        "Updates",
    ];
    let options: [&[&str]; 5] = [
        &[
            "Language",
            "Theme",
            "Look of the window",
            "Background",
            "Blue",
            "Ocean",
            "Orange",
            "Green",
            "Purple",
            "Grey",
            "Size",
        ],
        &[
            "Folders first",
            "When you delete files",
            "Open folders while dragging",
            "Always count folder sizes",
            "Check copies",
            "Copy speed",
            "Start in the home folder",
        ],
        &[
            "Favourites",
            "Disks and servers",
            "Saved searches",
            "Tags",
            if cfg!(windows) {
                "Recycle Bin"
            } else {
                "Trash"
            },
            "Position of the toolbar",
            "Show shortcuts",
            "Path bar in each pane",
            "Browse both panes together",
            "Show the files of all folders below",
            "Shelf",
        ],
        &[
            "Compare files with",
            "Command",
            "Text editor",
            "Keyboard shortcuts",
            "Your own commands",
        ],
        &["Look for updates"],
    ];
    for (tab, options) in tabs.into_iter().zip(options) {
        stage.show_section(tab);
        let close = stage.button("Close").id;
        stage.ui.focus(close);
        for label in tabs.iter().chain(options).chain(&["Close"]) {
            stage.key("tab");
            let mut tree = stage.ui.access_tree().into_iter();
            let node = tree.find(|n| n.focused).expect("a control");
            assert_eq!(node.label, *label);
            assert!(inside(node.bounds), "{label}: {:?}", node.bounds);
        }
    }
    let words = |stage: &Stage| {
        let mut tree = stage.ui.access_tree().into_iter();
        let words = tree.find(|n| n.label == why);
        words.expect("why it is not kept").bounds
    };
    assert!(!inside(words(&stage)), "it has to scroll");
    let (pos, delta) = (panel.center(), point(0., 1000.));
    stage.ui.dispatch(Event::Scroll { pos, delta });
    stage.settle();
    assert!(inside(words(&stage)));
}

#[test]
fn a_command_that_is_not_kept_yet_stays_when_the_toolbar_changes() {
    let mut stage = Stage::new(Mode::List);
    stage.show_programs(comparing(Comparer::Automatic));
    pick(&mut stage, "Own command");
    stage.type_text("mydiff");
    stage.show_section("Sidebar and toolbar");
    let at = stage.node(Role::Switch, "Show shortcuts").expect("it");
    stage.click_at(at.bounds.center());
    let set = Work::Set(Setting::Shortcuts(true));
    assert_eq!(stage.window.next_work(), Some(set));
    assert_eq!(focused(&stage).as_deref(), Some("Show shortcuts"));
    stage.show_section("Programs and keys");
    assert_eq!(chosen(&stage), "Own command");
    let typed = AccessValue::Text("mydiff".into());
    assert_eq!(command(&stage).expect("the field").value, typed);
}

#[test]
fn explorer_has_its_switches_only_where_there_is_one() {
    let labels = ["Open in Oryn in Explorer", "Open folders with Oryn"];
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(None);
    stage.show_section("Programs and keys");
    for label in labels {
        assert!(stage.node(Role::Switch, label).is_none(), "{label}");
    }
    stage.click("Close");

    let settings = Settings {
        explorer_menu: Some(false),
        opens_folders: Some(true),
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.click("Settings");
    stage.show_section("Programs and keys");
    while stage.window.next_work().is_some() {}
    let wanted = [Setting::ExplorerMenu(true), Setting::OpensFolders(false)];
    for (label, setting) in labels.into_iter().zip(wanted) {
        let switch = stage.node(Role::Switch, label).expect("the switch");
        stage.ui.focus(switch.id);
        assert!(stage.send_key("space"));
        stage.settle();
        assert_eq!(stage.window.next_work(), Some(Work::Set(setting)));
    }
}
