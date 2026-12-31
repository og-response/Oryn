use oryn_ui::{Mode, Work};

use crate::stage::{COMMAND, Stage};

fn run(stage: &mut Stage, command: &str) -> Option<Work> {
    let left = |stage: &mut Stage| std::iter::from_fn(|| stage.window.next_work()).last();
    left(stage);
    stage.key_with("p", COMMAND);
    stage.type_text(command);
    stage.key("enter");
    left(stage)
}

#[test]
fn contents_go_out_of_files_and_into_a_new_one() {
    let mut stage = Stage::new(Mode::List);
    let paste = Work::PasteAsFile("/home".into());
    assert_eq!(run(&mut stage, "paste as a file"), Some(paste));
    stage.click("b.txt");
    let copy = Work::CopyContents(vec!["/home/b.txt".into()]);
    assert_eq!(run(&mut stage, "copy the contents"), Some(copy));
}
