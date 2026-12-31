use organza::{EditCommand, Role};
use oryn_ui::{Mode, Moment, Selected, Work};

use crate::stage::{COMMAND, Stage};

#[test]
fn a_date_is_typed_for_the_selected_files() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    stage.key_with("p", COMMAND);
    stage.type_text("change the date");
    stage.key("enter");
    while stage.window.next_work().is_some() {}
    let title = "Change the date of b.txt";
    assert!(stage.node(Role::Dialog, title).is_some());
    stage.type_text("2026-02-30");
    assert!(stage.has_text("There is no such day"));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), None);
    stage.ui.edit(EditCommand::SelectAll);
    stage.type_text("2024-02-29 18:30");
    stage.key("enter");
    let work = Work::SetDate {
        files: Selected {
            folder: "/home".into(),
            names: vec!["b.txt".into()],
        },
        at: Moment {
            year: 2024,
            month: 2,
            day: 29,
            hour: 18,
            minute: 30,
            second: 0,
        },
    };
    assert_eq!(stage.window.next_work(), Some(work));
}
