use organza::Role;
use oryn_ui::{GitHead, GitMark, GitState, Mode};

use crate::stage::{COMMAND, Stage, folder};

fn state(marks: &[(&str, GitMark)]) -> Option<GitState> {
    let marks = marks.iter().map(|(name, mark)| (name.to_string(), *mark));
    Some(GitState {
        head: GitHead {
            branch: "main".into(),
            ..GitHead::default()
        },
        marks: marks.collect(),
        ..GitState::default()
    })
}

fn set(stage: &mut Stage, folder: &str, state: Option<GitState>) {
    stage.window.set_git(&mut stage.ui, folder, state);
    stage.frame();
}

fn help(stage: &Stage, name: &str) -> String {
    stage.tile(name).help
}

fn has_branch(stage: &Stage, says: &str) -> bool {
    stage.node(Role::Text, says).is_some()
}

#[test]
fn each_file_says_what_git_knows_of_it() {
    let names = Stage::new(Mode::List).tiles();
    for mode in [Mode::List, Mode::Grid, Mode::Columns] {
        let mut stage = Stage::new(mode);
        let marks = [
            (&names[0][..], GitMark::Changed, "Git: changes inside"),
            (&names[names.len() - 1], GitMark::Changed, "Git: changed"),
            (&names[names.len() - 2], GitMark::New, "Git: not tracked"),
            (&names[names.len() - 3], GitMark::Conflict, "Git: conflict"),
        ];
        let given: Vec<_> = marks.iter().map(|(name, mark, _)| (*name, *mark)).collect();
        set(&mut stage, "/elsewhere", state(&given));
        assert_eq!(help(&stage, marks[0].0), "");
        set(&mut stage, "/home", state(&given));
        for (name, _, says) in marks {
            assert_eq!(help(&stage, name), says, "{name}");
        }
        assert_eq!(help(&stage, &names[1]), "");
        set(&mut stage, "/home", None);
        assert_eq!(help(&stage, marks[0].0), "");
    }
}

#[test]
fn all_files_of_a_new_folder_are_new() {
    let mut stage = Stage::new(Mode::List);
    let name = stage.tiles().remove(0);
    let git = GitState {
        all_new: true,
        marks: [(name.clone(), GitMark::Deleted)].into(),
        ..GitState::default()
    };
    set(&mut stage, "/home", Some(git));
    assert_eq!(help(&stage, &name), "Git: deleted");
    let other = stage.tiles().remove(1);
    assert_eq!(help(&stage, &other), "Git: not tracked");
    let git = GitState {
        all_new: true,
        ignored: [other.clone()].into(),
        ..GitState::default()
    };
    set(&mut stage, "/home", Some(git));
    assert_eq!(help(&stage, &other), "");
    assert_eq!(help(&stage, &name), "Git: not tracked");
}

#[test]
fn a_folder_that_is_just_left_hears_of_its_state() {
    let name = Stage::new(Mode::List).tiles().pop().expect("a file");
    let mut stage = Stage::new(Mode::Columns);
    stage.window.visit("/home/Work");
    stage.frame();
    let request = stage.window.next_list().expect("a folder to list");
    let listed = folder("/home/Work", &["x.txt".into()]);
    let (ui, window) = (&mut stage.ui, &mut stage.window);
    window.listed(ui, request.ticket, Ok(listed));
    set(&mut stage, "/home", state(&[(&name, GitMark::Changed)]));
    stage.settle();
    assert_eq!(help(&stage, &name), "Git: changed");
}

#[test]
fn the_row_at_the_bottom_has_the_branch_of_the_active_pane() {
    let mut stage = Stage::new(Mode::List);
    assert!(!has_branch(&stage, "Git branch main"));
    set(&mut stage, "/home", state(&[]));
    assert!(has_branch(&stage, "Git branch main"));
    let mut far = state(&[]).unwrap();
    (far.head.ahead, far.head.behind) = (2, 1);
    set(&mut stage, "/home", Some(far));
    let says = "Git branch main, 2 commits to push, 1 commit to pull";
    assert!(has_branch(&stage, says));
    let detached = GitState {
        head: GitHead {
            branch: "1a2b3c4".into(),
            detached: true,
            ..GitHead::default()
        },
        ..GitState::default()
    };
    set(&mut stage, "/home", Some(detached));
    assert!(has_branch(&stage, "Git commit 1a2b3c4, on no branch"));
    stage.key_with("\\", COMMAND);
    stage.key("tab");
    stage.window.visit("/home/Photos");
    stage.settle();
    assert!(!has_branch(&stage, "Git commit 1a2b3c4, on no branch"));
    set(&mut stage, "/home/Photos", state(&[]));
    assert!(has_branch(&stage, "Git branch main"));
}
