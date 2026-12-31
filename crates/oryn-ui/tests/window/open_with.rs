use std::path::PathBuf;

use organza::Role;
use oryn_ui::{Mode, Setting, Settings, Work};

use crate::stage::{COMMAND, Stage};

fn b() -> Vec<PathBuf> {
    vec![PathBuf::from("/home").join("b.txt")]
}

fn ask(stage: &mut Stage) {
    stage.key_with("p", COMMAND);
    stage.type_text("open with");
    stage.key("enter");
    while stage.window.next_work().is_some() {}
}

#[test]
fn the_key_opens_the_selected_files_in_the_editor() {
    let mut stage = Stage::new(Mode::List);
    stage.key("f4");
    assert_eq!(stage.window.next_work(), None);
    stage.click("b.txt");
    stage.key("f4");
    assert_eq!(stage.window.next_work(), Some(Work::OpenInEditor(b())));
}

#[test]
fn a_program_is_typed_or_taken_from_those_used_before() {
    let mut stage = Stage::new(Mode::List);
    stage.window.set_openers(vec!["vlc".into(), "gimp".into()]);
    for (typed, taken, right) in [
        (None, None, Some("vlc")),
        (None, Some("gimp"), Some("gimp")),
        (Some("inkscape"), None, Some("inkscape")),
        (Some(" "), None, None),
    ] {
        stage.click("b.txt");
        ask(&mut stage);
        assert!(stage.node(Role::Dialog, "Open b.txt with").is_some());
        if let Some(line) = typed {
            stage.type_text(line);
        }
        if let Some(line) = taken {
            stage.click(line);
        }
        stage.key("enter");
        let work = right.map(|program| Work::OpenWith {
            files: b(),
            program: program.into(),
        });
        assert_eq!(stage.window.next_work(), work);
        stage.key("escape");
    }
}

#[test]
fn the_editor_is_kept_when_it_is_saved() {
    let mut stage = Stage::new(Mode::List);
    let with = |editor: &str| Settings {
        editor: editor.into(),
        ..Settings::default()
    };
    stage.open_settings(None);
    while stage.window.next_work().is_some() {}
    stage.show_section("Programs and keys");
    stage
        .window
        .set_settings(&mut stage.ui, with("code -w"), None);
    stage.settle();
    let field = stage.node(Role::TextField, "Text editor");
    stage.click_at(field.expect("the field").bounds.center());
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None, "nothing is new");
    stage.ui.edit(organza::EditCommand::SelectAll);
    stage.type_text("kate");
    stage.key("enter");
    let kept = Work::Set(Setting::Editor("kate".into()));
    assert_eq!(stage.window.next_work(), Some(kept));
}
