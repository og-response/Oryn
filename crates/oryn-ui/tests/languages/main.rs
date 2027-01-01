#[allow(dead_code)]
#[path = "../window/stage.rs"]
mod stage;

use organza::{AccessNode, AccessValue, PointerButton, Role};
use oryn_ui::{Language, Mode, Setting, Settings, Work};
use stage::{COMMAND, Stage};

fn speaking(language: Option<Language>) -> Settings {
    Settings {
        language,
        updates: Some(true),
        ..Settings::default()
    }
}

fn shows(stage: &Stage, label: &str) -> bool {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.any(|node| node.label == label)
}

fn focused(stage: &Stage) -> AccessNode {
    let mut tree = stage.ui.access_tree().into_iter();
    tree.find(|node| node.focused).expect("a control")
}

fn speak(stage: &mut Stage, language: Option<Language>) {
    let settings = speaking(language);
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.settle();
}

#[test]
fn another_language_is_there_at_once_and_the_window_stays_as_it_was() {
    let mut stage = Stage::new(Mode::List);
    let files = stage.tiles();
    stage.click("b.txt");
    stage.show_settings(speaking(None));

    let menu = stage.node(Role::PopUpButton, "Language").expect("the menu");
    let system = AccessValue::Text("As the system (English)".into());
    assert_eq!(menu.value, system);
    stage.click_at(menu.bounds.center());
    let russian = stage.node(Role::MenuItem, "Русский");
    stage.click_at(russian.expect("the language").bounds.center());
    let asked = Setting::Language(Some(Language::RUSSIAN));
    assert_eq!(stage.window.next_work(), Some(Work::Set(asked)));
    assert!(shows(&stage, "Settings"), "the host has not kept it yet");

    speak(&mut stage, Some(Language::RUSSIAN));
    assert!(stage.node(Role::Dialog, "Настройки").is_some());
    let menu = focused(&stage);
    assert_eq!(menu.label, "Язык");
    assert_eq!(menu.value, AccessValue::Text("Русский".into()));
    for english in ["Settings", "Look for updates", "New folder", "Search"] {
        assert!(!shows(&stage, english), "{english}");
    }

    stage.key("escape");
    assert!(stage.node(Role::Dialog, "Настройки").is_none());
    assert!(shows(&stage, "Новая папка"));
    assert_eq!(
        (stage.tiles(), stage.selected()),
        (files, vec!["b.txt".into()])
    );
    let at = stage.middle("b.txt");
    stage.press_with(PointerButton::Secondary, at);
    assert!(stage.node(Role::MenuItem, "Переименовать").is_some());
    stage.key("escape");

    speak(&mut stage, Some(Language::CZECH));
    assert!(shows(&stage, "Nová složka"));
    assert!(!shows(&stage, "Новая папка"));

    speak(&mut stage, None);
    assert!(shows(&stage, "New folder"), "the panel stays closed");
    assert!(stage.node(Role::Dialog, "Settings").is_none());
    stage.key_with(",", COMMAND);
    assert!(stage.node(Role::Dialog, "Settings").is_some());
}
