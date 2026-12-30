//! Properties of the selected files.

use std::sync::atomic::Ordering;

use organza::{EditCommand, KeyModifiers, Role};
use organza_files::{Entry, ListingBuilder};
use oryn_ui::{ExamineRequest, Mode, Traits};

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
    assert_eq!(asked.files.folder, "/home");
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
