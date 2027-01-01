use organza::{AccessValue, EditCommand, PointerButton, Role};
use oryn_ui::{Folder, Format, Level, Location, Mode, Packing, Place, Selected, Work};

use crate::drag::{OUTSIDE, asked, drag, label, let_go, put};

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
        password: None,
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

    pub fn menu_of(&mut self, name: &str) -> Vec<String> {
        self.press_with(PointerButton::Secondary, self.middle(name));
        let mut items = self.ui.access_tree();
        items.retain(|n| n.role == Role::MenuItem);
        items.into_iter().map(|n| n.label).collect()
    }

    pub fn pick(&mut self, name: &str, item: &str) {
        self.menu_of(name);
        let item = self.node(Role::MenuItem, item).expect("the item");
        self.click_at(item.bounds.center());
    }

    fn name_it(&mut self, name: &str) {
        self.ui.edit(EditCommand::SelectAll);
        self.type_text(name);
    }

    pub fn is_on(&self, label: &str) -> bool {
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
        parents: ["/home/Work", "/home/Photos"]
            .map(|path| Location::from(path).into())
            .into(),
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
        (files.folder, &files.names[..]),
        ("/home/Photos".into(), &["b.txt".into()][..])
    );
}

pub fn in_archive() -> Stage {
    let mut stage = stage(&["Work/", "a.zip", "b.txt"]);
    let inside = ["docs/", "photo.png", "x.txt", "y.zip"].map(String::from);
    stage.disk.push(("/home/a.zip", inside.into()));
    let docs = vec!["deep.txt".to_string()];
    stage.disk.push(("/home/a.zip/docs", docs));
    stage.double_click("a.zip");
    stage
}

const REFUSED: &str = "This does not work in an archive. Copy the files out first";

#[test]
fn an_archive_opens_like_a_folder_and_up_leads_back_to_it() {
    let mut stage = in_archive();
    assert_eq!(stage.tiles(), ["docs", "photo.png", "x.txt", "y.zip"]);
    assert_eq!(stage.window.next_work(), None);
    stage.click("docs");
    stage.key("enter");
    assert_eq!(stage.tiles(), ["deep.txt"]);
    stage.key_with("up", COMMAND);
    assert_eq!(stage.selected(), ["docs"]);
    stage.key_with("up", COMMAND);
    assert_eq!(stage.selected(), ["a.zip"]);
    stage.key("enter");
    assert_eq!(stage.tiles().len(), 4);
    assert!(stage.make_pictures().is_empty(), "none is unpacked for it");
}

#[test]
fn files_in_an_archive_open_and_one_in_it_opens_as_a_file() {
    let mut stage = in_archive();
    for name in ["x.txt", "y.zip"] {
        stage.click(name);
        stage.key("enter");
        let right = Work::Open(Selected {
            folder: "/home/a.zip".into(),
            names: vec![name.into()],
        });
        assert_eq!(stage.window.next_work(), Some(right));
    }
    stage.click("x.txt");
    stage.key("f3");
    let read = stage.window.next_read().expect("the file is read");
    assert_eq!(
        (read.folder, &read.file[..]),
        ("/home/a.zip".into(), "x.txt")
    );
}

#[test]
fn quick_view_goes_into_an_archive() {
    let mut stage = stage(&["a.zip"]);
    stage.disk.push(("/home/a.zip", vec!["x.txt".into()]));
    stage.click("a.zip");
    stage.key("f3");
    stage.click("Open");
    assert_eq!(stage.tiles(), ["x.txt"]);
}

#[test]
fn files_in_an_archive_can_be_copied_out_and_nothing_else() {
    let mut stage = in_archive();
    let items = stage.menu_of("x.txt");
    assert_eq!(items, ["Open", "Quick View", "Copy to…", "Copy"]);
    stage.key("escape");
    let files = Selected {
        folder: "/home/a.zip".into(),
        names: vec!["x.txt".into()],
    };
    stage.click("x.txt");
    assert!(stage.node(Role::Button, "Rename").is_none());
    stage.key_with("c", COMMAND);
    let copy = Work::Copy {
        files,
        moves: false,
    };
    assert_eq!(stage.window.next_work(), Some(copy));
    stage.key("f5");
    assert!(stage.node(Role::Dialog, "Copy 1 item").is_some() || stage.has_text("Copy"));
    stage.key("escape");
    for key in ["f2", "f6", "f7", "f8", "cmd-v", "cmd-d", "cmd-shift-f"] {
        stage.click("photo.png");
        assert!(!stage.has_text(REFUSED));
        stage.send_key(key);
        stage.settle();
        assert_eq!(stage.window.next_work(), None, "{key}");
        assert!(stage.has_text(REFUSED), "{key}");
    }
    stage.click("docs");
    stage.key_with("up", COMMAND);
    stage.click("b.txt");
    stage.key("f8");
    assert!(matches!(stage.window.next_work(), Some(Work::Trash(_))));
}

#[test]
fn files_in_an_archive_are_not_handed_to_other_applications() {
    let mut stage = in_archive();
    let (file, out) = (stage.middle("x.txt"), stage.middle("My work"));
    drag(&mut stage, file, OUTSIDE);
    assert_eq!(stage.ui.take_files_out(), None);
    stage.settle();
    assert!(stage.has_text(REFUSED));
    drag(&mut stage, file, out);
    let_go(&mut stage, out);
    let to = Place::At("/home/Work/".into());
    assert_eq!(asked(&mut stage), put(&["/home/a.zip/x.txt"], to, false));
}

#[test]
fn an_archive_takes_no_files_and_those_in_it_are_dragged_out_as_a_copy() {
    let mut stage = in_archive();
    let out = stage.middle("My work");
    let shift = organza::KeyModifiers {
        shift: true,
        ..Default::default()
    };
    let (file, on_docs) = (stage.middle("x.txt"), stage.middle("docs"));
    drag(&mut stage, file, on_docs);
    let_go(&mut stage, on_docs);
    assert_eq!(asked(&mut stage), None, "nothing goes into it");
    drag(&mut stage, file, out);
    stage.ui.set_modifiers(shift);
    stage.frame();
    assert_eq!(label(&stage).as_deref(), Some("Copy x.txt to My work"));
    let_go(&mut stage, out);
    let to = Place::At("/home/Work/".into());
    assert_eq!(asked(&mut stage), put(&["/home/a.zip/x.txt"], to, false));
    stage.ui.set_modifiers(Default::default());

    stage.click("docs");
    stage.key("enter");
    stage.time += std::time::Duration::from_secs(2);
    stage.frame();
    let (file, crumb) = (stage.middle("deep.txt"), stage.middle("a.zip"));
    drag(&mut stage, file, crumb);
    let_go(&mut stage, crumb);
    assert_eq!(
        asked(&mut stage),
        None,
        "its folders in the path are it too"
    );
}
