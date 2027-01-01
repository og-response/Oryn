use organza::Role;
use oryn_ui::{Accent, Mode, Setting, Settings, Theme, Work};

use crate::stage::{COMMAND, Stage};

const QUESTION: &str = "Would you like to try the new look of Oryn?";

fn asked(theme: Option<Theme>) -> Stage {
    let mut stage = Stage::new(Mode::List);
    let settings = Settings {
        theme,
        accent: Accent::Emerald,
        ..Settings::default()
    };
    stage.window.set_settings(&mut stage.ui, settings, None);
    stage.window.offer_new_look(&mut stage.ui);
    stage.settle();
    stage
}

fn asks(stage: &Stage) -> bool {
    stage.node(Role::Dialog, QUESTION).is_some()
}

#[test]
fn a_yes_takes_the_new_look_as_light_or_as_dark_as_the_old_one() {
    for (before, after) in [
        (None, Theme::RolynDark),
        (Some(Theme::Light), Theme::Rolyn),
        (Some(Theme::Sand), Theme::Rolyn),
        (Some(Theme::Currant), Theme::RolynDark),
    ] {
        let mut stage = asked(before);
        assert!(asks(&stage));
        stage.click("Try the new look");
        assert!(!asks(&stage));
        let view = stage.window.view();
        assert_eq!((view.theme, view.accent), (after, Accent::Emerald));
        let work = Work::Set(Setting::Theme(Some(after)));
        assert_eq!(stage.window.next_work(), Some(work));
        assert_eq!(stage.tiles().len(), 5);
    }
}

#[test]
fn any_other_answer_changes_nothing() {
    for answer in ["Keep my look", "escape"] {
        let mut stage = asked(Some(Theme::Mint));
        match answer {
            "escape" => stage.key(answer),
            button => stage.click(button),
        }
        assert!(!asks(&stage));
        assert_eq!(stage.window.view().theme, Theme::Mint);
        assert_eq!(stage.window.next_work(), None);
    }
}

#[test]
fn the_question_names_the_theme_to_go_back_to_as_settings_does() {
    for (theme, new, name) in [
        (None, "Rolyn, dark", "As the system"),
        (Some(Theme::Sand), "Rolyn", "Sand"),
    ] {
        let mut stage = asked(theme);
        assert!(stage.has_text(&format!(
            "You can go back at any time in Settings, under Appearance. \
             The new look is the theme “{new}” there, and yours now is “{name}”."
        )));
        stage.click("Try the new look");
        stage.window.next_work();
        stage.key_with(",", COMMAND);
        let menu = stage.node(Role::PopUpButton, "Theme").expect("the themes");
        stage.click_at(menu.bounds.center());
        let item = stage.node(Role::MenuItem, name).expect(name);
        stage.click_at(item.bounds.center());
        assert_eq!(stage.window.view().theme, theme.unwrap_or_default());
    }
}

#[test]
fn who_has_the_new_look_is_not_asked() {
    for theme in [Theme::Rolyn, Theme::RolynDark] {
        assert!(!asks(&asked(Some(theme))));
    }
}
