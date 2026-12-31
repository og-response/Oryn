use organza::{AccessValue, EditCommand, PointerButton, Role};
use oryn_ui::{Folder, Format, Level, Mode, Packing, Selected, Work};

use crate::stage::{COMMAND, Stage, folder};

fn files(names: &[&str]) -> Selected {
    Selected {
        folder: "/home".into(),
        names: names.iter().map(|name| name.to_string()).collect(),
    }
}

fn compress(names: &[&str], name: &str, packing: Packing) -> Option<Work> {
    Some(Work::Compress {
        files: files(names),
        name: name.into(),
        packing,
    })
}

fn stage(names: &[&str]) -> Stage {
    let mut stage = Stage::new(Mode::List);
    let names = names.iter().map(|name| name.to_string()).collect();
    stage.change("/home", |all| *all = names);
    stage
}

impl Stage {
    fn select_all_of(&mut self, names: &[&str]) {
        self.click(names[0]);
        for name in &names[1..] {
            self.click_with(name, COMMAND);
        }
    }

    fn menu_of(&mut self, name: &str) -> Vec<String> {
        self.press_with(PointerButton::Secondary, self.middle(name));
        let mut items = self.ui.access_tree();
        items.retain(|n| n.role == Role::MenuItem);
        items.into_iter().map(|n| n.label).collect()
    }

    fn pick(&mut self, name: &str, item: &str) {
        self.menu_of(name);
        let item = self.node(Role::MenuItem, item).expect("the item");
        self.click_at(item.bounds.center());
    }

    fn name_it(&mut self, name: &str) {
        self.ui.edit(EditCommand::SelectAll);
        self.type_text(name);
    }

    fn is_on(&self, label: &str) -> bool {
        self.button(label).value == AccessValue::Toggled(true)
    }

    fn is_open(&self) -> bool {
        self.node(Role::Dialog, "Compress 1 item").is_some()
    }
}

#[test]
fn only_archives_can_be_extracted() {
    let mut stage = stage(&["Old.zip/", "a.ZIP", "b.tar.gz", "c.txt"]);
    let extracts = |stage: &mut Stage, name: &str| {
        let items = stage.menu_of(name);
        stage.key("escape");
        assert!(items.contains(&"Compress".into()));
        items.contains(&"Extract here".into())
    };
    assert!(extracts(&mut stage, "a.ZIP"));
    assert!(!extracts(&mut stage, "c.txt"));
    assert!(!extracts(&mut stage, "Old.zip"), "it is a folder");
    stage.select_all_of(&["a.ZIP", "c.txt"]);
    assert!(!extracts(&mut stage, "a.ZIP"));
    stage.select_all_of(&["a.ZIP", "b.tar.gz"]);
    stage.pick("a.ZIP", "Extract here");
    let right = Work::Extract(files(&["a.ZIP", "b.tar.gz"]));
    assert_eq!(stage.window.next_work(), Some(right));
}

#[test]
fn compress_makes_a_zip_at_once() {
    let mut stage = stage(&["Work.old/", "a.txt", "b.txt"]);
    let zip = Packing::default();
    stage.pick("a.txt", "Compress");
    assert_eq!(stage.window.next_work(), compress(&["a.txt"], "a.zip", zip));
    stage.pick("Work.old", "Compress");
    let right = compress(&["Work.old"], "Work.old.zip", zip);
    assert_eq!(stage.window.next_work(), right);
    stage.select_all_of(&["a.txt", "b.txt"]);
    stage.pick("a.txt", "Compress");
    let right = compress(&["a.txt", "b.txt"], "Archive.zip", zip);
    assert_eq!(stage.window.next_work(), right);
}

#[test]
fn compress_as_asks_for_the_name_the_format_and_the_level() {
    let mut stage = stage(&["a.txt", "a.zip", "b.tar.xz"]);
    stage.pick("a.txt", "Compress as…");
    assert!(stage.is_open() && stage.is_on("ZIP") && stage.is_on("Normal"));
    stage.key("enter");
    let zip = Packing::default();
    assert_eq!(
        stage.window.next_work(),
        compress(&["a.txt"], "a 2.zip", zip)
    );
    assert!(!stage.is_open());

    stage.pick("a.txt", "Compress as…");
    stage.name_it("b");
    stage.click("TAR.XZ");
    stage.click("Smallest");
    assert!(stage.is_on("TAR.XZ") && !stage.is_on("ZIP") && stage.is_on("Smallest"));
    assert!(stage.has_text("This name is taken."));
    stage.click("TAR.ZST");
    assert!(stage.has_text(".tar.zst") && !stage.has_text("This name is taken."));
    stage.click("Compress");
    let packing = Packing {
        format: Format::TarZst,
        level: Level::Smallest,
    };
    assert_eq!(
        stage.window.next_work(),
        compress(&["a.txt"], "b.tar.zst", packing)
    );
}

#[test]
fn an_archive_needs_a_name_that_is_free() {
    let mut stage = stage(&["a.txt", "a.zip"]);
    stage.pick("a.txt", "Compress as…");
    for (name, why) in [
        (" ", "It needs a name."),
        ("a", "This name is taken."),
        ("x/y", "A name cannot have a / in it."),
    ] {
        if cfg!(windows) && name.contains('/') {
            continue;
        }
        stage.name_it(name);
        assert!(stage.has_text(why), "{name:?}");
        stage.key("enter");
        assert!(stage.is_open() && stage.window.next_work().is_none());
    }
    stage.key("escape");
    assert!(!stage.is_open() && stage.window.next_work().is_none());
}

#[test]
fn files_of_several_folders_are_not_put_into_one_archive() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit("tag:Red");
    stage.frame();
    let request = stage.window.next_list().expect("the list of the tag");
    let names = ["a.txt", "b.txt"].map(String::from);
    let listed = Folder {
        parents: vec!["/home/Work".into(), "/home/Photos".into()],
        ..folder("tag:Red", &names)
    };
    stage
        .window
        .listed(&mut stage.ui, request.ticket, Ok(listed));
    stage.settle();
    stage.select_all_of(&["a.txt", "b.txt"]);
    for item in ["Compress", "Compress as…"] {
        stage.pick("a.txt", item);
        assert_eq!(stage.window.next_work(), None);
        assert!(stage.has_text("Only files of one folder can be compressed together"));
    }
    stage.click("b.txt");
    stage.pick("b.txt", "Compress");
    let Some(Work::Compress { files, .. }) = stage.window.next_work() else {
        panic!("no work");
    };
    assert_eq!(
        (&files.folder[..], &files.names[..]),
        ("/home/Photos", &["b.txt".into()][..])
    );
}
