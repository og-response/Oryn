use std::sync::Arc;

use organza::{EditCommand, Role};
use oryn_ui::{Contents, Draft, EditRequest, EditTask, Edited, Mode, Saved, Work};

use crate::archives::in_archive;
use crate::quick::{bytes, lines, page};
use crate::search::{results, select};
use crate::stage::Stage;
use crate::work::clashes;

struct Paper;

impl Draft for Paper {
    fn save(&self, _: &str, _: bool) -> Result<Saved, String> {
        Ok(Saved::Kept)
    }
}

const LEAVE: &str = "Save the changes to b.txt?";
const CHANGED: &str = "Another program changed b.txt";

impl Stage {
    fn edit(text: &str) -> Stage {
        let mut stage = Stage::new(Mode::List);
        let request = stage.quick("b.txt");
        let rows: Vec<&str> = text.lines().collect();
        stage.answer(request.ticket, Ok(lines(&rows)));
        stage.key("e");
        let request = stage.window.next_edit().expect("a file to open");
        let EditTask::Open { folder, file } = &request.task else {
            panic!("it is not opened");
        };
        assert_eq!((folder.here(), file.as_str()), (Some("/home"), "b.txt"));
        stage.edited(
            &request,
            Ok(Edited::Opened(Arc::new(Paper), text.to_string())),
        );
        stage
    }

    fn edited(&mut self, request: &EditRequest, answer: Result<Edited, String>) {
        self.window.edited(&mut self.ui, request.ticket, answer);
        self.settle();
    }

    fn write(&mut self, text: &str) {
        self.ui.edit(EditCommand::Insert(text.into()));
        self.settle();
    }

    fn save(&mut self) {
        assert!(self.send_key("cmd-s"));
        self.settle();
    }

    fn saves(&mut self) -> (EditRequest, String, bool) {
        let request = self.window.next_edit().expect("a text to save");
        let EditTask::Save { text, over, .. } = &request.task else {
            panic!("it is not saved");
        };
        let (text, over) = (text.to_string(), *over);
        (request, text, over)
    }

    fn kept(&mut self) -> String {
        let (request, text, _) = self.saves();
        self.edited(&request, Ok(Edited::Saved(Saved::Kept)));
        text
    }

    fn is_editing(&self) -> bool {
        self.node(Role::Button, "Done").is_some()
    }

    fn asks(&self, question: &str) -> bool {
        self.node(Role::Dialog, question).is_some()
    }
}

#[test]
fn a_text_is_edited_saved_and_shown_again() {
    let mut stage = Stage::edit("one\ntwo\n");
    assert!(stage.is_editing());
    for button in ["Open", "Bytes", "Edit"] {
        assert!(stage.node(Role::Button, button).is_none(), "{button}");
    }
    stage.write("a ");
    assert!(stage.shows("Not saved"));
    stage.save();
    assert!(stage.shows("Saving…"));
    stage.save();
    assert_eq!(stage.kept(), "a one\ntwo\n");
    assert!(stage.shows("Saved") && stage.window.next_edit().is_none());
    stage.save();
    assert!(stage.window.next_edit().is_none(), "there is nothing new");

    stage.write("b");
    stage.click("Save");
    assert_eq!(stage.kept(), "a bone\ntwo\n");
    stage.click("Done");
    assert!(!stage.is_editing());
    assert_eq!(stage.focused().as_deref(), Some("Quick View"));
    let request = stage.asked();
    assert_eq!(request.file, "b.txt");
    stage.answer(request.ticket, Ok(lines(&["a bone", "two"])));
    assert!(stage.shows("Plain text, 3 KB"));
    assert!(stage.node(Role::Button, "Edit").is_some());
}

#[test]
fn leaving_asks_only_when_something_is_not_saved() {
    for (key, stays) in [("escape", true), ("f3", false)] {
        let mut stage = Stage::edit("one");
        if key == "escape" {
            stage.key(key);
        } else {
            stage.click("Close");
        }
        assert!(!stage.is_editing() && !stage.asks(LEAVE));
        assert_eq!(stage.view().is_some(), stays);
    }
    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.key("backspace");
    stage.ui.edit(EditCommand::Undo);
    stage.ui.edit(EditCommand::Undo);
    stage.settle();
    stage.key("escape");
    assert!(!stage.asks(LEAVE), "the text is as it was");
}

#[test]
fn the_question_keeps_saves_or_drops_the_changes() {
    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.key("escape");
    assert!(stage.asks(LEAVE));
    stage.click("Cancel");
    assert!(!stage.asks(LEAVE) && stage.is_editing());
    stage.write("b");
    stage.click("Close");
    assert!(stage.asks(LEAVE));
    stage.click("Do not save");
    assert!(stage.view().is_none() && stage.window.next_edit().is_none());

    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.key("escape");
    stage.key("enter");
    assert!(stage.is_editing(), "not before it is saved");
    assert_eq!(stage.kept(), "aone");
    assert!(!stage.is_editing() && stage.view().is_some());
}

#[test]
fn what_is_typed_while_the_text_is_saved_is_not_lost() {
    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.save();
    stage.write("b");
    stage.key("escape");
    assert!(!stage.asks(LEAVE), "it waits for the first part");
    assert_eq!(stage.kept(), "aone");
    assert!(stage.asks(LEAVE));
    stage.key("enter");
    assert_eq!(stage.kept(), "abone");
    assert!(!stage.is_editing());
}

#[test]
fn what_another_program_wrote_is_replaced_only_after_a_question() {
    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.save();
    let (request, _, over) = stage.saves();
    assert!(!over);
    stage.edited(&request, Ok(Edited::Saved(Saved::Changed)));
    assert!(stage.asks(CHANGED));
    stage.click("Cancel");
    assert!(stage.is_editing() && stage.shows("Not saved"));
    assert!(stage.window.next_edit().is_none());

    stage.key("escape");
    stage.key("enter");
    let (request, ..) = stage.saves();
    stage.edited(&request, Ok(Edited::Saved(Saved::Changed)));
    stage.click("Replace");
    let (request, text, over) = stage.saves();
    assert_eq!((text.as_str(), over), ("aone", true));
    stage.edited(&request, Ok(Edited::Saved(Saved::Kept)));
    assert!(!stage.is_editing(), "it goes on where it was to go");

    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.save();
    let (request, ..) = stage.saves();
    stage.edited(&request, Ok(Edited::Saved(Saved::Gone)));
    assert!(stage.asks("b.txt is not here any more"));
    stage.key("enter");
    assert!(stage.saves().2);
}

#[test]
fn a_text_that_cannot_be_saved_stays_with_the_reason() {
    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.key("escape");
    stage.key("enter");
    let (request, ..) = stage.saves();
    stage.edited(&request, Err("There is no room left on the disk".into()));
    assert!(stage.is_editing() && stage.shows("Not saved"));
    assert!(stage.shows("There is no room left on the disk"));
    stage.save();
    stage.kept();
    assert!(!stage.shows("There is no room left on the disk"));
    assert!(stage.is_editing(), "the way out was given up");
}

#[test]
fn a_file_that_cannot_be_opened_stays_as_it_is_shown() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    stage.answer(request.ticket, Ok(lines(&["one"])));
    stage.click("Edit");
    let request = stage.window.next_edit().expect("a file to open");
    stage.key("e");
    assert!(stage.window.next_edit().is_none(), "it is asked for once");
    stage.edited(&request, Err("This file is read-only".into()));
    assert!(!stage.is_editing());
    assert!(stage.shows("one") && stage.shows("This file is read-only"));

    stage.key("e");
    let request = stage.window.next_edit().expect("a file to open");
    stage.key("right");
    let opened = Edited::Opened(Arc::new(Paper), "one".into());
    stage.edited(&request, Ok(opened));
    assert!(!stage.is_editing(), "another file is in front by then");
    assert_eq!(stage.title(), "c.pdf");
}

#[test]
fn only_whole_texts_outside_archives_are_edited() {
    let cut = Contents::Page {
        source: "one".into(),
        cut: Some(3),
    };
    for (contents, can) in [
        (page("# One"), true),
        (lines(&["one"]), true),
        (lines(&[]), true),
        (bytes(), false),
        (cut, false),
    ] {
        let mut stage = Stage::new(Mode::List);
        let request = stage.quick("b.txt");
        stage.answer(request.ticket, Ok(contents));
        assert_eq!(stage.node(Role::Button, "Edit").is_some(), can);
        stage.key("e");
        assert_eq!(stage.window.next_edit().is_some(), can);
    }
    let mut stage = in_archive();
    let name = stage.tiles().pop().expect("a file");
    let request = stage.quick(&name);
    stage.answer(request.ticket, Ok(lines(&["one"])));
    assert!(stage.node(Role::Button, "Edit").is_none());
}

#[test]
fn quitting_waits_for_the_answer() {
    let mut stage = Stage::edit("one");
    assert!(stage.window.may_leave(&mut stage.ui));
    stage.write("a");
    for _ in 0..2 {
        assert!(!stage.window.may_leave(&mut stage.ui));
        stage.settle();
        assert!(stage.asks(LEAVE));
    }
    stage.key("escape");
    assert!(stage.window.next_work().is_none() && stage.is_editing());
    stage.window.may_leave(&mut stage.ui);
    stage.settle();
    stage.click("Do not save");
    assert_eq!(stage.window.next_work(), Some(Work::Leave));

    stage.save();
    assert!(!stage.window.may_leave(&mut stage.ui));
    stage.kept();
    assert_eq!(stage.window.next_work(), Some(Work::Leave));
}

#[test]
fn changes_in_the_folder_and_questions_of_the_host_leave_the_text_alone() {
    let mut stage = Stage::edit("one");
    stage.write("a");
    stage.change("/home", |names| names.retain(|name| name != "b.txt"));
    assert!(stage.is_editing() && stage.shows("Not saved"));
    stage.window.ask(&mut stage.ui, clashes());
    stage.settle();
    assert!(stage.is_editing() && !stage.asks("Files with the same name"));
    stage.key("escape");
    stage.click("Do not save");
    assert!(stage.asks("Files with the same name"), "it comes after");
}

#[test]
fn a_result_of_a_search_is_edited_in_its_own_folder() {
    let mut stage = results(Mode::List);
    select(&mut stage, "b.txt", "home/Work");
    stage.key("f3");
    let request = stage.asked();
    stage.answer(request.ticket, Ok(lines(&["one"])));
    stage.click("Edit");
    let request = stage.window.next_edit().expect("a file to open");
    let EditTask::Open { folder, file } = &request.task else {
        panic!("it is not opened");
    };
    assert_eq!(
        (folder.here(), file.as_str()),
        (Some("/home/Work"), "b.txt")
    );
}
