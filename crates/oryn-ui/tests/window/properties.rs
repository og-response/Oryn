//! Properties of the selected files.

use std::path::Path;
use std::sync::atomic::Ordering;

use organza::{AccessValue, EditCommand, KeyModifiers, PointerButton, Role};
use organza_files::{Entry, ListingBuilder};
use oryn_ui::{
    Change, ExamineRequest, FoundPath, HIDDEN, Mode, READ_ONLY, Rights, RightsKind, Traits, Work,
};

use crate::stage::{COMMAND, Stage, folder};

/// The key that opens Properties: ⌘I on macOS, and Alt+Enter elsewhere.
const KEY: (&str, KeyModifiers) = if cfg!(target_os = "macos") {
    ("i", COMMAND)
} else {
    ("enter", ALT)
};
const ALT: KeyModifiers = KeyModifiers {
    shift: false,
    control: false,
    option: true,
    command: false,
};

impl Stage {
    /// Opens Properties of these files, which the host has yet to look at.
    fn properties(&mut self, names: &[&str]) -> ExamineRequest {
        self.click(names[0]);
        for name in &names[1..] {
            self.click_with(name, COMMAND);
        }
        self.properties_key();
        self.window.next_examine().expect("files to look at")
    }

    fn properties_key(&mut self) {
        self.key_with(KEY.0, KEY.1);
    }

    fn found(&mut self, ticket: u32, found: Result<Traits, &str>) {
        let found = found.map_err(String::from);
        self.window.examined(&mut self.ui, ticket, found);
        self.frame();
    }

    /// Opens Properties of files with these permissions: what all of them have,
    /// and what at least one of them has.
    fn permissions(&mut self, names: &[&str], all: u32, any: u32) -> ExamineRequest {
        self.rights(names, RightsKind::Permissions, all, any)
    }

    fn rights(&mut self, names: &[&str], kind: RightsKind, all: u32, any: u32) -> ExamineRequest {
        let asked = self.properties(names);
        self.found(asked.ticket, Ok(traits(Rights { kind, all, any })));
        asked
    }

    /// Presses a box, such as "Group Write".
    fn tick(&mut self, name: &str) {
        let at = self.boxes().into_iter().find(|(n, ..)| n == name);
        let (_, _, at) = at.unwrap_or_else(|| panic!("no box {name:?}"));
        self.click_at(at);
    }

    /// The boxes: their names with that of their row, whether they are ticked,
    /// and where they are.
    fn boxes(&self) -> Vec<(String, &'static str, organza::Point)> {
        let tree = self.ui.access_tree();
        let boxes = tree.iter().filter(|n| n.role == Role::CheckBox);
        let named = boxes.map(|n| {
            let row = tree.iter().find(|row| Some(row.id) == n.parent);
            let row = row.filter(|row| row.bounds.h < 40.);
            let row = row.map_or(String::new(), |row| format!("{} ", row.label));
            let ticked = match (&n.value, &n.help[..]) {
                (AccessValue::Toggled(true), "") => "on",
                (AccessValue::Toggled(false), "") => "off",
                (AccessValue::Toggled(false), "Only some of the files have it") => "some",
                other => panic!("{other:?}"),
            };
            (format!("{row}{}", n.label), ticked, n.bounds.center())
        });
        named.collect()
    }

    /// The boxes for read, write and execute as `ls` writes them, with a
    /// question mark for what only some files have.
    fn mode(&self) -> String {
        let letters = "rwxrwxrwx".chars();
        let boxes = self.boxes().into_iter().zip(letters);
        let letter = |((_, ticked, _), letter)| match ticked {
            "on" => letter,
            "off" => '-',
            _ => '?',
        };
        boxes.map(letter).collect()
    }

    fn octal(&self) -> String {
        let field = self.node(Role::TextField, "Octal").expect("the field");
        self.ui.input_text(field.id).expect("its text").to_string()
    }

    fn type_octal(&mut self, text: &str) {
        let field = self.node(Role::TextField, "Octal").expect("the field");
        self.click_at(field.bounds.center());
        self.ui.edit(EditCommand::SelectAll);
        self.type_text(text);
    }

    /// Presses the button of the dialog, and returns the files and the change.
    fn confirm_change(&mut self) -> (Vec<String>, Change) {
        self.click("Change");
        assert_eq!(self.dialog(), None);
        match self.window.next_work() {
            Some(Work::Permit { files, change }) => (files.names, change),
            other => panic!("{other:?}"),
        }
    }

    /// The label of the dialog that is open.
    fn dialog(&self) -> Option<String> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.role == Role::Dialog).map(|n| n.label)
    }

    /// What stands beside a label in the dialog.
    fn fact(&self, label: &str) -> Option<String> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.label == label)?;
        tree.next().map(|n| n.label)
    }
}

fn traits(rights: Rights) -> Traits {
    Traits {
        rights: Some(rights),
        ..Traits::default()
    }
}

/// The window with a link beside a file and a folder.
fn with_a_link() -> Stage {
    let mut stage = Stage::new(Mode::List);
    let mut found = ListingBuilder::default();
    for (name, folder, link) in [
        ("inner", true, false),
        ("link", true, true),
        ("a.txt", false, false),
    ] {
        found.push(Entry {
            name,
            folder,
            link,
            size: 10,
            ..Entry::default()
        });
    }
    stage.window.visit("/links");
    stage.frame();
    let request = stage.window.next_list().expect("the folder is asked for");
    let mut listed = folder("/links", &[]);
    listed.entries = found.build();
    stage
        .window
        .listed(&mut stage.ui, request.ticket, Ok(listed));
    stage.settle();
    stage
}

#[test]
fn a_file_shows_what_the_listing_knows_and_then_what_the_host_finds() {
    let mut stage = Stage::new(Mode::List);
    let asked = stage.properties(&["a.jpg"]);
    assert_eq!(asked.files.folder, "/home".into());
    assert_eq!(asked.files.names, ["a.jpg"]);
    assert_eq!(stage.dialog().as_deref(), Some("Properties of a.jpg"));
    assert_eq!(stage.fact("Size").as_deref(), Some("4 KB (4,000 bytes)"));
    assert_eq!(stage.fact("Where").as_deref(), Some("/home"));
    assert!(stage.fact("Modified").is_some());
    for none in ["Created", "Contains", "Leads to"] {
        assert_eq!(stage.fact(none), None);
    }
    let size = 1_234_567;
    let created = Some(1_000_000);
    stage.found(
        asked.ticket,
        Ok(Traits {
            size,
            created,
            ..Traits::default()
        }),
    );
    // The file has grown since it was listed.
    let words = "1.2 MB (1,234,567 bytes)";
    assert_eq!(stage.fact("Size").as_deref(), Some(words));
    assert!(stage.fact("Created").is_some());
    assert_eq!(stage.fact("Contains"), None);
}

#[test]
fn folders_are_counted_while_the_dialog_is_open() {
    let mut stage = Stage::new(Mode::List);
    let asked = stage.properties(&["Photos", "Work"]);
    assert_eq!(
        stage.dialog().as_deref(),
        Some("Properties of 2 items"),
        "all of them together"
    );
    assert!(stage.has_text("2 folders"));
    assert_eq!(stage.fact("Size").as_deref(), Some("Counting…"));
    assert_eq!(stage.fact("Contains").as_deref(), Some("Counting…"));
    assert_eq!(stage.fact("Modified"), None, "each has its own");
    let mut traits = Traits {
        counting: true,
        ..Traits::default()
    };
    let mut shows = |traits: &Traits, size: &str, inside: &str| {
        stage.found(asked.ticket, Ok(traits.clone()));
        assert_eq!(stage.fact("Size").as_deref(), Some(size));
        assert_eq!(stage.fact("Contains").as_deref(), Some(inside));
    };
    shows(&traits, "Counting…", "Counting…");
    traits.size = 2000;
    traits.files = 1;
    shows(&traits, "2 KB (2,000 bytes) so far", "Counting…");
    traits.counting = false;
    traits.folders = 1200;
    shows(&traits, "2 KB (2,000 bytes)", "1 file, 1,200 folders");
    traits.partial = true;
    let least = "At least 2 KB (2,000 bytes). Not all of it can be read";
    shows(&traits, least, "1 file, 1,200 folders");
    shows(&Traits::default(), "0 bytes", "Nothing");
    traits.elsewhere = true;
    let least = format!("{least}. Other disks in it are not counted");
    shows(&traits, &least, "1 file, 1,200 folders");
    traits.counting = true;
    shows(&traits, "2 KB (2,000 bytes) so far", "Counting…");
    let nothing_else = Traits::default();
    for (partial, elsewhere, words) in [
        (true, false, "Not all of it can be read"),
        (false, true, "0 bytes. Other disks in it are not counted"),
    ] {
        let found = Traits {
            partial,
            elsewhere,
            ..nothing_else.clone()
        };
        stage.found(asked.ticket, Ok(found));
        assert_eq!(stage.fact("Size").as_deref(), Some(words));
        assert_eq!(stage.fact("Contains"), None, "it may hold anything");
    }
}

#[test]
fn many_files_of_every_sort_are_told_by_their_number() {
    let mut stage = Stage::new(Mode::List);
    let asked = stage.properties(&["Photos", "a.jpg", "b.txt"]);
    assert!(stage.has_text("2 files, 1 folder"));
    assert_eq!(asked.files.names, ["Photos", "a.jpg", "b.txt"]);
}

#[test]
fn a_link_says_where_it_leads_and_has_no_size() {
    let mut stage = with_a_link();
    let asked = stage.properties(&["link"]);
    assert!(stage.has_text("Link"));
    let link = Some("/far (missing)".to_string());
    stage.found(
        asked.ticket,
        Ok(Traits {
            link: link.clone(),
            ..Traits::default()
        }),
    );
    assert_eq!(stage.fact("Leads to"), link);
    assert_eq!(stage.fact("Size"), None);
    assert_eq!(stage.fact("Contains"), None);
    stage.key("escape");
    let _ = stage.properties(&["inner", "link", "a.txt"]);
    assert!(stage.has_text("1 file, 1 folder, 1 link"));
}

#[test]
fn files_that_cannot_be_looked_at_say_why() {
    let mut stage = Stage::new(Mode::List);
    let asked = stage.properties(&["Photos"]);
    stage.found(asked.ticket, Err("It is not there any more"));
    assert!(stage.has_text("It is not there any more"));
    assert_eq!(stage.fact("Size"), None, "nothing is counted any more");
}

#[test]
fn the_dialog_closes_with_enter_escape_and_its_button_and_the_host_stops() {
    let mut stage = Stage::new(Mode::List);
    for closes in ["enter", "escape", "Close"] {
        let asked = stage.properties(&["Photos"]);
        assert!(stage.node(Role::Button, "Cancel").is_none());
        // The Enter of the key that opened it is still held.
        stage.properties_key();
        assert!(stage.dialog().is_some());
        assert!(stage.window.next_examine().is_none(), "it opens once");
        assert!(!asked.stop.load(Ordering::Relaxed));
        if closes == "Close" {
            stage.click(closes);
        } else {
            stage.key(closes);
        }
        assert_eq!(stage.dialog(), None, "{closes}");
        assert!(asked.stop.load(Ordering::Relaxed));
        // What comes now is about nothing on the screen.
        stage.found(asked.ticket, Err("Too late"));
        assert!(!stage.has_text("Too late"));
        assert!(stage.window.next_work().is_none());
    }
}

#[test]
fn an_answer_about_other_files_is_left_out() {
    let mut stage = Stage::new(Mode::List);
    let old = stage.properties(&["Photos"]);
    stage.key("escape");
    let new = stage.properties(&["a.jpg"]);
    assert_ne!(old.ticket, new.ticket);
    stage.found(old.ticket, Err("It is not there any more"));
    assert!(!stage.has_text("It is not there any more"));
}

#[test]
fn properties_need_a_selected_file_and_leave_a_field_alone() {
    let mut stage = Stage::new(Mode::List);
    stage.properties_key();
    assert_eq!(stage.dialog(), None);
    stage.click("a.jpg");
    stage.key("f2");
    stage.ui.edit(EditCommand::SelectAll);
    stage.properties_key();
    assert!(stage.window.next_examine().is_none());
}

#[test]
fn the_boxes_and_the_octal_value_stay_in_step() {
    let mut stage = Stage::new(Mode::List);
    stage.permissions(&["a.jpg"], 0o4640, 0o4640);
    assert_eq!(
        (stage.mode().as_str(), &stage.octal()[..]),
        ("rw-r-----", "640")
    );
    assert!(stage.has_text("Also set, and kept: setuid"));
    assert!(stage.node(Role::Button, "Change").is_none());
    stage.tick("Group Write");
    stage.tick("Owner Read");
    assert_eq!(
        (stage.mode().as_str(), &stage.octal()[..]),
        ("-w-rw----", "260")
    );
    assert!(stage.node(Role::Button, "Cancel").is_some());
    stage.type_octal("751");
    assert_eq!(stage.mode(), "rwxr-x--x");
    let (files, change) = stage.confirm_change();
    assert_eq!(files, ["a.jpg"]);
    assert_eq!(change.of(0o4640), 0o4751, "setuid stays");
    assert!(!change.contents);
}

#[test]
fn what_is_changed_back_is_no_change() {
    let mut stage = Stage::new(Mode::List);
    stage.permissions(&["a.jpg"], 0o644, 0o644);
    stage.tick("Others Execute");
    assert!(stage.node(Role::Button, "Close").is_none());
    stage.type_octal("644");
    assert!(stage.node(Role::Button, "Cancel").is_none());
    stage.click("Close");
    assert_eq!((stage.dialog(), stage.window.next_work()), (None, None));
}

#[test]
fn what_is_typed_must_be_permissions() {
    let mut stage = Stage::new(Mode::List);
    stage.permissions(&["a.jpg"], 0o644, 0o644);
    for typed in ["", "9", "64", "6440"] {
        stage.type_octal(typed);
        assert!(stage.has_text("Type three digits from 0 to 7"), "{typed:?}");
        assert!(stage.button("Change").disabled);
        assert_eq!(stage.mode(), "rw-r--r--", "they wait for the rest");
        stage.key("enter");
        assert!(stage.dialog().is_some());
    }
    stage.tick("Others Read");
    assert_eq!(stage.octal(), "640");
    assert!(!stage.has_text("Type three digits from 0 to 7"));
    // Enter in the field does what the button does.
    stage.type_octal("600");
    stage.key("enter");
    assert_eq!(stage.dialog(), None);
    let Some(Work::Permit { change, .. }) = stage.window.next_work() else {
        panic!("nothing to do");
    };
    assert_eq!(change.of(0o644), 0o600);
}

#[test]
fn files_with_different_permissions_keep_what_is_not_touched() {
    let mut stage = Stage::new(Mode::List);
    let (one, other) = (0o640, 0o755);
    stage.permissions(&["a.jpg", "b.txt"], one & other, one | other);
    assert_eq!(
        (stage.mode().as_str(), &stage.octal()[..]),
        ("rw?r-??-?", "")
    );
    stage.tick("Others Write");
    assert_eq!(stage.octal(), "", "they still differ");
    let (files, change) = stage.confirm_change();
    assert_eq!(files, ["a.jpg", "b.txt"]);
    assert_eq!((change.of(one), change.of(other)), (0o642, 0o757));
    stage.permissions(&["a.jpg", "b.txt"], one & other, one | other);
    stage.tick("Owner Execute");
    assert_eq!(stage.mode(), "rwxr-??-?");
    stage.tick("Owner Execute");
    assert_eq!(stage.mode(), "rw-r-??-?");
    stage.tick("Owner Execute");
    assert_eq!(stage.mode(), "rw?r-??-?", "as each file has it");
    assert!(stage.node(Role::Button, "Change").is_none());
}

#[test]
fn the_contents_of_a_folder_change_too_when_that_is_ticked() {
    let mut stage = Stage::new(Mode::List);
    stage.permissions(&["a.jpg"], 0o644, 0o644);
    let contents = |stage: &Stage| stage.node(Role::CheckBox, "Apply to the contents");
    assert!(contents(&stage).is_none(), "there is no folder");
    stage.key("escape");
    stage.permissions(&["Photos"], 0o755, 0o755);
    let at = contents(&stage).expect("the box").bounds.center();
    stage.click_at(at);
    stage.type_octal("700");
    let (files, change) = stage.confirm_change();
    assert_eq!(files, ["Photos"]);
    assert_eq!((change.of(0o755), change.contents), (0o700, true));
    // What is in it may differ from the folder that stays as it is.
    stage.permissions(&["Photos"], 0o755, 0o755);
    stage.click_at(at);
    let (_, change) = stage.confirm_change();
    assert_eq!((change.give, change.take, change.contents), (0, 0, true));
    stage.permissions(&["Photos"], 0o755, 0o755);
    stage.click_at(at);
    stage.click_at(at);
    assert!(stage.node(Role::Button, "Change").is_none());
}

#[test]
fn windows_has_two_attributes() {
    let mut stage = Stage::new(Mode::List);
    let kind = RightsKind::Attributes;
    stage.rights(&["Photos", "a.jpg"], kind, 0, READ_ONLY);
    let names: Vec<_> = stage
        .boxes()
        .into_iter()
        .map(|(n, on, _)| (n, on))
        .collect();
    let right = [
        ("Attributes Read-only", "some"),
        ("Attributes Hidden", "off"),
    ];
    assert_eq!(names, right.map(|(name, on)| (name.to_string(), on)));
    assert!(stage.node(Role::TextField, "Octal").is_none());
    assert!(stage.has_text("Read-only does not protect what is in a folder."));
    stage.tick("Attributes Hidden");
    let (files, change) = stage.confirm_change();
    assert_eq!(files, ["Photos", "a.jpg"]);
    assert_eq!(change.of(READ_ONLY), READ_ONLY | HIDDEN);
    assert_eq!(change.of(0), HIDDEN);
}

#[test]
fn a_link_is_left_out_of_the_change() {
    let mut stage = with_a_link();
    let asked = stage.properties(&["link"]);
    stage.found(asked.ticket, Ok(Traits::default()));
    assert!(stage.boxes().is_empty());
    stage.key("escape");
    stage.permissions(&["inner", "link", "a.txt"], 0o644, 0o755);
    assert!(stage.has_text("The selected links stay as they are."));
    stage.type_octal("700");
    assert_eq!(stage.confirm_change().0, ["inner", "a.txt"]);
}

#[test]
fn a_change_stays_while_folders_are_counted_and_can_be_cancelled() {
    let mut stage = Stage::new(Mode::List);
    let asked = stage.permissions(&["Photos"], 0o755, 0o755);
    stage.tick("Others Read");
    let (kind, all, any) = (RightsKind::Permissions, 0o755, 0o755);
    stage.found(asked.ticket, Ok(traits(Rights { kind, all, any })));
    assert_eq!(stage.mode(), "rwxr-x--x");
    stage.click("Cancel");
    assert_eq!((stage.dialog(), stage.window.next_work()), (None, None));
}

#[test]
fn a_link_is_followed_to_what_it_leads_to() {
    let mut stage = with_a_link();
    stage.click("a.txt");
    assert_eq!(stage.window.next_work(), None);
    let show = |stage: &mut Stage| {
        let at = stage.middle("link");
        stage.press_with(PointerButton::Secondary, at);
        let item = stage.node(Role::MenuItem, "Show what the link leads to");
        stage.click_at(item.expect("the item").bounds.center());
        match stage.window.next_work() {
            Some(Work::FindTarget { ticket, link }) => {
                assert_eq!(link, Path::new("/links").join("link"));
                ticket
            }
            work => panic!("it does not look: {work:?}"),
        }
    };
    let ticket = show(&mut stage);
    let why = "What the link leads to is not there.";
    stage.window.found(&mut stage.ui, ticket, Err(why.into()));
    stage.frame();
    assert!(stage.has_text(why));
    let ticket = show(&mut stage);
    let found = || {
        Ok(FoundPath {
            folder: "/home".into(),
            file: Some("b.txt".into()),
        })
    };
    stage.window.found(&mut stage.ui, ticket - 1, found());
    stage.settle();
    assert_eq!(stage.window.path(), Some("/links"), "it is an old answer");
    stage.window.found(&mut stage.ui, ticket, found());
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home"));
    assert_eq!(stage.selected(), ["b.txt"]);
}
