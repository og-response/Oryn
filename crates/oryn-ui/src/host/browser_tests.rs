use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::TryRecvError;

use organza::text::FakeText;
use organza::{AccessNode, AccessValue, EditCommand, Event, Role, div, size};

use super::super::shed;
use super::super::state::State;
use super::super::{CheckCopies, Drives, Started, Step, Tagged};
use super::*;
use crate::location::tests::far;
use crate::{
    Call, Change, Comparer, Contents, Draft, FarFile, FarFolder, Found, GitHead, GitState, Hit,
    Hurdle, Location, Mode, Pages, Place, Question, Reply, RunAt, Saved, Seal, Secret, Selected,
    Tag, ToolbarPlace, Unseal,
};
use oryn_words::Language;

struct Desk {
    ui: Ui,
    browser: Browser,
}

/// The settings with this value for the update check, and the others as they start.
fn only(updates: Option<bool>) -> Settings {
    Settings {
        updates,
        ..Settings::default()
    }
}

impl Desk {
    fn new() -> Desk {
        Desk::with(&std::env::temp_dir(), FileView::default())
    }

    fn with(folder: &Path, files: FileView) -> Desk {
        let text = Box::new(FakeText::default());
        let mut ui = Ui::new(text, size(1200., 800.), 2., div().size_full());
        let mut browser = Browser::new(&mut ui, folder, None, View::default(), files, || {});
        let updates = Some(true);
        browser.show_settings(&mut ui, only(updates));
        browser.set = Some(Box::new(|_| Ok(())));
        Desk { ui, browser }
    }

    fn frame(&mut self) {
        self.frame_at(Instant::now());
    }

    fn frame_at(&mut self, time: Instant) {
        let info = FrameInfo { frame: 0, time };
        self.browser.frame(&mut self.ui, &info);
        self.ui.prepare();
    }

    fn labels(&self) -> Vec<String> {
        let shown = self.ui.access_tree().into_iter();
        shown.map(|node| node.label).collect()
    }

    fn shows(&self, words: &str) -> bool {
        self.labels().iter().any(|label| label.contains(words))
    }

    fn wait_for(&mut self, words: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while !self.shows(words) {
            assert!(Instant::now() < end, "no {words} in {:?}", self.labels());
            thread::sleep(Duration::from_millis(2));
            self.frame();
        }
    }

    fn press(&mut self, key: &str) -> bool {
        let key: Key = key.parse().expect("a key");
        let used = self.ui.key(&key) || self.browser.key(&mut self.ui, &key);
        self.frame();
        used
    }

    fn click(&mut self, label: &str) {
        let mut tree = self.ui.access_tree().into_iter();
        let button = tree.find(|n| n.role == Role::Button && n.label == label);
        let pos = button.expect("the button").bounds.center();
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::MouseDown { pos });
        self.ui.dispatch(Event::MouseUp { pos });
        self.frame();
    }

    fn offer(&mut self, install: impl Fn() -> Result<PathBuf, String> + Send + Sync + 'static) {
        let install = Arc::new(install);
        self.browser.look_for_newer(Arc::new(move || {
            Ok(Some(Newer {
                version: "9.9.9".into(),
                install: install.clone(),
            }))
        }));
        self.wait_for("Update to 9.9.9");
    }

    /// Goes through these answers, one for each look. The number is of the looks so far.
    fn looks(
        &mut self,
        answers: Vec<Result<Option<&'static str>, &'static str>>,
    ) -> Arc<AtomicUsize> {
        let looks = Arc::new(AtomicUsize::new(0));
        let count = looks.clone();
        self.browser.look_for_newer(Arc::new(move || {
            let answer = answers[count.fetch_add(1, Ordering::SeqCst)];
            let newer = |version: &str| Newer {
                version: version.into(),
                install: Arc::new(|| Ok("/Oryn.app".into())),
            };
            answer.map(|version| version.map(newer)).map_err(Into::into)
        }));
        self.after(Duration::ZERO);
        looks
    }

    /// Shows the frame that comes after `wait`, and what a look in it finds.
    fn after(&mut self, wait: Duration) {
        self.frame_at(Instant::now() + wait);
        let looking = |desk: &Desk| {
            let lookout = desk.browser.lookout.as_ref();
            lookout.is_some_and(|lookout| lookout.next.is_none())
        };
        let end = Instant::now() + Duration::from_secs(20);
        while looking(self) {
            assert!(Instant::now() < end, "the look does not end");
            thread::sleep(Duration::from_millis(2));
            self.frame();
        }
    }

    fn switch_node(&self) -> Option<AccessNode> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|node| node.role == Role::Switch && node.label == "Look for updates")
    }

    fn section(&mut self, label: &str) {
        if !self.shows("Sections") {
            self.press("cmd-,");
        }
        let mut tree = self.ui.access_tree().into_iter();
        let tab = tree.find(|node| node.role == Role::Button && node.label == label);
        self.ui.focus(tab.expect(label).id);
        assert!(self.press("space"));
    }

    fn switch(&mut self) {
        self.section("Updates");
        let switch = self.switch_node().expect("the switch");
        self.ui.focus(switch.id);
        assert!(self.press("space"));
    }

    /// What the switch says.
    fn switched(&self) -> AccessValue {
        self.switch_node().expect("the switch").value
    }

    fn go_on(&mut self) {
        self.browser.work(&mut self.ui, Work::Update);
        self.frame();
    }
}

fn pinned(pins: Option<&[PathBuf]>) -> Vec<(PlaceKind, String)> {
    let groups = places(pins, &[], &[], &[], &[]).into_iter();
    let pinned = groups.filter(|group| group.title == "Favourites");
    let pinned = pinned.flat_map(|group| group.places);
    pinned.map(|p| (p.kind, p.label)).collect()
}

#[test]
fn the_folders_that_are_pinned_stand_in_place_of_the_usual_ones() {
    let usual = [
        (PlaceKind::Desktop, UserFolder::Desktop),
        (PlaceKind::Documents, UserFolder::Documents),
        (PlaceKind::Downloads, UserFolder::Downloads),
        (PlaceKind::Pictures, UserFolder::Pictures),
    ];
    let there = usual.into_iter();
    let there = there.filter_map(|(kind, which)| Some((kind, user_folder(which)?)));
    let there: Vec<(PlaceKind, PathBuf)> = there.collect();
    let named = |(kind, path): &(PlaceKind, PathBuf)| {
        let name = path.file_name().expect("a name");
        (*kind, name.to_string_lossy().into_owned())
    };
    let right: Vec<_> = there.iter().map(named).collect();
    assert_eq!(pinned(None), right);
    let mut pins = vec!["/tmp/Ёлка".into(), "/".into()];
    let mut right = vec![
        (PlaceKind::Folder, "Ёлка".into()),
        (PlaceKind::Folder, "/".into()),
    ];
    pins.extend(there.last().map(|(_, path)| path.clone()));
    right.extend(there.last().map(named));
    assert_eq!(pinned(Some(&pins)), right);
}

#[test]
fn a_user_who_took_all_folders_out_gets_none() {
    let drives = Board::new("A disk".into(), "/".into()).known;
    let groups = places(Some(&[]), &drives, &[], &[], &[]);
    let titles: Vec<&str> = groups.iter().map(|group| &group.title[..]).collect();
    assert_eq!(titles, ["", "Disks and servers", ""]);
    assert_eq!(groups[2].places[0].kind, PlaceKind::Trash);
}

#[test]
fn a_group_that_is_hidden_is_not_there_and_its_disks_are_not_asked() {
    let mut desk = Desk::new();
    desk.browser.set = Some(Box::new(|_| Ok(())));
    let set = |desk: &mut Desk, shown| {
        for group in SideGroup::ALL {
            let work = Work::Set(Setting::Group(group, shown));
            desk.browser.work(&mut desk.ui, work);
        }
        desk.frame();
    };
    assert!(desk.shows("Disks and servers"));
    set(&mut desk, false);
    assert!(!desk.shows("Disks and servers") && desk.shows("Home"));
    let asked = Arc::new(AtomicUsize::new(0));
    desk.browser
        .drives
        .begin(Some(Arc::new(Counted(asked.clone()))));
    desk.browser.drives.look_at_once();
    desk.frame();
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    set(&mut desk, true);
    desk.wait_for("Counted disk");
    assert!(asked.load(Ordering::SeqCst) > 0);
}

struct Counted(Arc<AtomicUsize>);

impl Drives for Counted {
    fn list(&self) -> Vec<(String, PathBuf)> {
        self.0.fetch_add(1, Ordering::SeqCst);
        vec![("Counted disk".into(), "/".into())]
    }

    fn room(&self, _: &Path) -> Option<Disk> {
        None
    }
}

#[test]
fn a_folder_is_added_to_the_favourites_and_taken_away() {
    let mut desk = Desk::new();
    let films = home().join("Films");
    let usual: Vec<PathBuf> = usual_folders().into_iter().map(|(_, path)| path).collect();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = asked.clone();
    desk.browser.pin = Some(Box::new(move |folder, on, shown| {
        heard.lock().unwrap().push(shown.to_vec());
        let mut pins = shown.to_vec();
        pins.retain(|pin| pin != folder);
        pins.extend(on.then(|| folder.to_path_buf()));
        Ok(pins)
    }));
    let mut pin = |folder: Place, on| {
        let work = Work::Pin { folder, on };
        desk.browser.work(&mut desk.ui, work);
        desk.frame();
    };
    let inside = Place::Inside {
        parent: home().into(),
        name: "Films".into(),
    };
    pin(inside, true);
    pin(Place::At(films.as_path().into()), false);
    assert!(desk.shows("Removed Films from Favourites"));
    let mut more = usual.clone();
    more.push(films);
    assert_eq!(*asked.lock().unwrap(), [usual.clone(), more]);
    assert_eq!(desk.browser.pins, Some(usual));
}

#[test]
fn favourites_that_cannot_be_kept_stay_as_they_were() {
    let mut desk = Desk::new();
    desk.browser.pin = Some(Box::new(|_, _, _| Err("The disk is full".into())));
    let folder = Place::At(home().join("Films").into());
    let work = Work::Pin { folder, on: true };
    desk.browser.work(&mut desk.ui, work);
    desk.frame();
    assert!(desk.shows("The Favourites stay as they were. The disk is full"));
    assert!(!desk.labels().contains(&"Films".to_string()));
    assert_eq!(desk.browser.pins, None);
}

#[test]
fn the_disk_of_the_system_has_a_name_from_the_start() {
    let first = home();
    let root = root_name(first.ancestors().last().expect("a disk"));
    assert!(!root.is_empty() && !root.ends_with(['/', '\\']), "{root}");
    assert!(Desk::new().labels().contains(&root));
    assert!(
        super::super::drives()
            .iter()
            .any(|(name, _)| !name.is_empty())
    );
}

struct OneDrive(AtomicUsize);

impl Drives for OneDrive {
    fn list(&self) -> Vec<(String, PathBuf)> {
        vec![("Films".into(), "/films".into())]
    }

    fn room(&self, _: &Path) -> Option<Disk> {
        let free = self.0.fetch_add(1, Ordering::SeqCst) as u64 + 1;
        let (free, total) = (free * 1_000_000_000, 9_000_000_000);
        Some(Disk { free, total })
    }
}

#[test]
fn drives_stand_in_the_sidebar_and_their_room_follows_the_work() {
    let mut desk = Desk::new();
    let start = Start {
        drives: Some(Arc::new(OneDrive(AtomicUsize::new(0)))),
        ..Start::default()
    };
    desk.browser.begin(&mut desk.ui, start);
    desk.frame();
    desk.wait_for("Films");
    let room = |desk: &Desk| {
        let mut tree = desk.ui.access_tree().into_iter();
        let films = tree.find(|node| node.label == "Films");
        films.expect("the drive").help.clone()
    };
    let wait = |desk: &mut Desk, old: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while room(desk) == old {
            assert!(Instant::now() < end, "the room stays {old:?}");
            thread::sleep(Duration::from_millis(2));
            desk.frame();
        }
        room(desk)
    };
    let first = wait(&mut desk, "");
    assert!(first.ends_with(" free of 9.0 GB"), "{first}");
    let done = News::Done(crate::Outcome::default());
    desk.browser.outbox.send(Answer::Work(done));
    assert_ne!(wait(&mut desk, &first), first);
}

#[test]
fn files_that_are_cut_move_once_and_copied_ones_stay() {
    let mut desk = Desk::new();
    let folder = std::env::temp_dir().join(format!("oryn-cut-{}", std::process::id()));
    for name in ["one", "two", "three"] {
        std::fs::create_dir_all(folder.join(name)).expect("a folder");
    }
    std::fs::write(folder.join("one").join("a.txt"), "a").expect("a file");
    let at = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let mut go = |from: &str, moves, to: &str, words: &str| {
        let files = Selected {
            folder: at(from).into(),
            names: vec!["a.txt".into()],
        };
        let work = Work::Copy { files, moves };
        desk.browser.work(&mut desk.ui, work);
        let (folder, moves) = (at(to).into(), false);
        let work = Work::Paste { folder, moves };
        desk.browser.work(&mut desk.ui, work);
        desk.wait_for(words);
        ["one", "two", "three"].map(|name| Path::new(&at(name)).join("a.txt").exists())
    };
    assert_eq!(
        go("one", true, "two", "Moved 1 item to two"),
        [false, true, false]
    );
    assert_eq!(
        go("two", false, "three", "Copied 1 item to three"),
        [false, true, true]
    );
    assert!(desk.browser.cut.is_empty());
    let _ = std::fs::remove_dir_all(folder);
}

/// Keeps which files are red.
#[derive(Default)]
struct RedFiles(Mutex<Vec<PathBuf>>);

impl RedFiles {
    fn tags(files: &[PathBuf]) -> Tags {
        let red = Tag {
            name: "Red".into(),
            color: 0xff0000,
        };
        let names = ["Red".to_string()];
        let files: Vec<_> = files.iter().map(|file| file.to_string_lossy()).collect();
        Tags::new(vec![red], files.iter().map(|file| (&file[..], &names[..])))
    }
}

impl KeepTags for RedFiles {
    fn read(&self) -> Tags {
        RedFiles::tags(&self.0.lock().expect("the files"))
    }

    fn set(&self, files: &[PathBuf], tag: &str, on: bool) -> Result<Tags, String> {
        assert_eq!(tag, "Red");
        if files.iter().any(|file| file.ends_with("fails")) {
            return Err("The disk is full".into());
        }
        let mut red = self.0.lock().expect("the files");
        red.retain(|file| !files.contains(file));
        if on {
            red.extend(files.iter().cloned());
        }
        Ok(RedFiles::tags(&red))
    }

    fn put(&self, _: Option<&str>, _: &Tag) -> Result<Tags, String> {
        Err("The disk is full".into())
    }

    fn remove(&self, _: &str) -> Result<Tags, String> {
        Err("The disk is full".into())
    }

    fn go_along(&self, moves: &[(PathBuf, PathBuf)]) -> Result<Vec<Tagged>, String> {
        let mut red = self.0.lock().expect("the files");
        for (from, to) in moves {
            for file in red.iter_mut().filter(|file| *file == from) {
                file.clone_from(to);
            }
        }
        Ok(Vec::new())
    }

    fn go_back(&self, moves: &[(PathBuf, PathBuf)], _: &[Tagged]) -> Result<(), String> {
        self.go_along(moves).map(drop)
    }
}

impl Desk {
    /// The names of the files that are shown as red ones.
    fn red(&self) -> Vec<String> {
        let mut tiles = self.ui.access_tree();
        tiles.retain(|n| n.role == Role::ListItem && n.help.starts_with("Tags: Red"));
        tiles.into_iter().map(|n| n.label).collect()
    }

    fn wait_for_red(&mut self, names: &[&str]) {
        let end = Instant::now() + Duration::from_secs(20);
        while self.red() != names {
            assert!(Instant::now() < end, "red are {:?}", self.red());
            thread::sleep(Duration::from_millis(2));
            self.frame();
        }
    }
}

#[test]
fn the_tags_are_read_again_with_each_folder_that_opens() {
    let (room, [folder]) = folders("read-tags", ["folder"]);
    let file = |name: &str| Path::new(&folder).join(name);
    for name in ["a", "b"] {
        std::fs::write(file(name), "").expect("a file");
    }
    let kept = Arc::new(RedFiles(Mutex::new(vec![file("a")])));
    let mut desk = Desk::with(Path::new(&folder), FileView::default());
    desk.browser.tags = Some(kept.clone());
    desk.wait_for_red(&["a"]);

    // Another Oryn takes the tag from one and gives it to the other.
    *kept.0.lock().expect("the files") = vec![file("b")];
    desk.browser.window.visit(folder);
    desk.wait_for_red(&["b"]);
    std::fs::remove_dir_all(room).expect("the test folder goes");
}

#[test]
fn a_tag_that_is_given_is_shown_and_one_that_cannot_be_kept_says_why() {
    let (room, [folder]) = folders("give-tags", ["folder"]);
    for name in ["a", "b", "fails"] {
        std::fs::write(Path::new(&folder).join(name), "").expect("a file");
    }
    let mut desk = Desk::with(Path::new(&folder), FileView::default());
    let red = |names: &[&str], on| Work::Tag {
        files: Selected {
            folder: folder[..].into(),
            names: names.iter().map(|name| name.to_string()).collect(),
        },
        tag: "Red".into(),
        on,
    };
    desk.wait_for("fails");
    desk.browser.work(&mut desk.ui, red(&["a"], true));
    desk.frame();
    assert!(desk.shows("The tags stay as they were. This window does not keep them"));

    desk.browser.tags = Some(Arc::<RedFiles>::default());
    desk.browser.work(&mut desk.ui, red(&["a", "b"], true));
    desk.browser.work(&mut desk.ui, red(&["b"], false));
    desk.frame();
    assert_eq!(desk.red(), ["a"]);
    desk.browser.work(&mut desk.ui, red(&["b", "fails"], true));
    desk.frame();
    assert!(desk.shows("The tags stay as they were. The disk is full"));
    assert_eq!(desk.red(), ["a"]);
    std::fs::remove_dir_all(room).expect("the test folder goes");
}

#[test]
fn all_files_with_a_tag_are_listed_from_every_folder_without_those_that_are_gone() {
    let (room, [one, two]) = folders("list-tag", ["one", "two"]);
    let file = |folder: &str, name: &str| Path::new(folder).join(name);
    let red = [
        file(&one, "same"),
        file(&two, "same"),
        file(&two, "z"),
        file(&two, "gone"),
        file("no such folder", "x"),
    ];
    for file in &red[..3] {
        std::fs::write(file, "text").expect("a file");
    }
    std::fs::write(file(&one, "plain"), "").expect("a file");
    let kept = Arc::new(RedFiles(Mutex::new(red.to_vec())));
    let mut desk = Desk::with(Path::new("tag:Red"), FileView::default());
    desk.browser.tags = Some(kept.clone());
    desk.wait_for_red(&["same", "same", "z"]);
    assert_eq!(desk.browser.window.path(), Some("tag:Red"));

    // One that loses the tag leaves the list.
    let work = Work::Tag {
        files: Selected {
            folder: one[..].into(),
            names: vec!["same".into()],
        },
        tag: "Red".into(),
        on: false,
    };
    desk.browser.work(&mut desk.ui, work);
    desk.wait_for_red(&["same", "z"]);

    // One with another name stays, and is selected.
    desk.browser.start(Task::Rename {
        folder: two.clone().into(),
        names: vec![("z".into(), "y".into())],
    });
    desk.wait_for("Renamed z to y");
    desk.wait_for_red(&["same", "y"]);
    let tree = desk.ui.access_tree();
    let y = tree
        .iter()
        .find(|n| n.role == Role::ListItem && n.label == "y");
    assert!(y.is_some_and(|y| y.selected));

    // One that Oryn deletes goes.
    desk.browser.start(Task::Delete(vec![file(&two, "y")]));
    desk.wait_for("Deleted 1 item");
    desk.wait_for_red(&["same"]);
    std::fs::remove_dir_all(room).expect("the test folder goes");
}

#[test]
fn the_sidebar_shows_the_tags_that_some_file_has() {
    let tag = |name: &str, color| Tag {
        name: name.into(),
        color,
    };
    let list = vec![tag("Red", 1), tag("Green", 2), tag("Blue", 3)];
    let names = ["Blue".to_string(), "Red".to_string()];
    let tags = Tags::new(list, [("/a", &names[..]), ("/b", &names[..1])]);
    let mut groups = places(None, &[], &[], &tags.used(), &[SideGroup::Trash]);
    let last = groups.pop().expect("a group");
    assert_eq!(last.title, "Tags");
    let shown = last
        .places
        .iter()
        .map(|p| (p.kind, &p.label[..], p.path.here().expect("a path")));
    let right = [
        (PlaceKind::Tag(1), "Red", "tag:Red"),
        (PlaceKind::Tag(3), "Blue", "tag:Blue"),
    ];
    assert_eq!(shown.collect::<Vec<_>>(), right);
}

#[test]
fn a_tag_goes_from_the_sidebar_with_its_last_file() {
    let (room, [folder]) = folders("sidebar-tags", ["folder"]);
    let file = Path::new(&folder).join("a");
    std::fs::write(&file, "").expect("a file");
    let kept = Arc::new(RedFiles(Mutex::new(vec![file])));
    let mut desk = Desk::with(Path::new(&folder), FileView::default());
    desk.browser.tags = Some(kept.clone());
    desk.wait_for("Tags");
    desk.wait_for_red(&["a"]);
    let work = Work::Tag {
        files: Selected {
            folder: folder.into(),
            names: vec!["a".into()],
        },
        tag: "Red".into(),
        on: false,
    };
    desk.browser.work(&mut desk.ui, work);
    desk.frame();
    let tree = desk.ui.access_tree();
    assert!(!tree.iter().any(|n| n.label == "Tags" || n.label == "Red"));
    std::fs::remove_dir_all(room).expect("the test folder goes");
}

struct OneTag(Mutex<Option<Tag>>, PathBuf);

impl OneTag {
    fn tags(&self) -> Tags {
        let tag = self.0.lock().expect("the tag").clone();
        let names: Vec<String> = tag.iter().map(|tag| tag.name.clone()).collect();
        let file = self.1.to_string_lossy();
        Tags::new(tag.into_iter().collect(), [(&file[..], &names[..])])
    }
}

impl KeepTags for OneTag {
    fn read(&self) -> Tags {
        self.tags()
    }

    fn set(&self, _: &[PathBuf], _: &str, _: bool) -> Result<Tags, String> {
        Ok(self.tags())
    }

    fn put(&self, before: Option<&str>, tag: &Tag) -> Result<Tags, String> {
        assert!(before.is_some());
        *self.0.lock().expect("the tag") = Some(tag.clone());
        Ok(self.tags())
    }

    fn remove(&self, _: &str) -> Result<Tags, String> {
        *self.0.lock().expect("the tag") = None;
        Ok(self.tags())
    }

    fn go_along(&self, _: &[(PathBuf, PathBuf)]) -> Result<Vec<Tagged>, String> {
        Ok(Vec::new())
    }

    fn go_back(&self, _: &[(PathBuf, PathBuf)], _: &[Tagged]) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn the_list_of_a_tag_goes_along_when_it_is_renamed_and_empties_when_it_is_deleted() {
    let (room, [folder]) = folders("rename-tag", ["folder"]);
    let file = Path::new(&folder).join("a");
    std::fs::write(&file, "").expect("a file");
    let tag = |name: &str| Tag {
        name: name.into(),
        color: 1,
    };
    let put = |name: &str, new: &str| Work::PutTag {
        before: Some(name.into()),
        tag: tag(new),
    };
    let mut desk = Desk::with(Path::new("tag:Red"), FileView::default());
    desk.browser.work(&mut desk.ui, put("Red", "Hot"));
    desk.frame();
    assert!(desk.shows("The tags stay as they were. This window does not keep them"));
    desk.browser.tags = Some(Arc::<RedFiles>::default());
    desk.browser.work(&mut desk.ui, Work::DropTag("Red".into()));
    desk.frame();
    assert!(desk.shows("The tags stay as they were. The disk is full"));

    desk.browser.tags = Some(Arc::new(OneTag(Mutex::new(Some(tag("Red"))), file)));
    desk.browser.window.visit("/");
    wait_until(&mut desk, "the folder", |desk| {
        desk.browser.window.path() == Some("/")
    });
    desk.browser.window.visit("tag:Red");
    let has = |desk: &mut Desk, help: &str| {
        wait_until(desk, help, |desk| {
            let tree = desk.ui.access_tree();
            tree.iter()
                .any(|n| n.role == Role::ListItem && n.help.starts_with(help))
        });
    };
    has(&mut desk, "Tags: Red");
    desk.browser.work(&mut desk.ui, put("Red", "Hot"));
    has(&mut desk, "Tags: Hot");
    assert_eq!(desk.browser.window.path(), Some("tag:Hot"));
    desk.browser.work(&mut desk.ui, Work::DropTag("Hot".into()));
    desk.wait_for("No files have this tag");
    std::fs::remove_dir_all(room).expect("the test folder goes");
}

#[test]
fn an_answer_with_old_tags_that_comes_late_is_not_shown() {
    let (room, [folder]) = folders("late-tags", ["folder"]);
    let file = Path::new(&folder).join("a");
    std::fs::write(&file, "").expect("a file");
    let mut desk = Desk::with(Path::new(&folder), FileView::default());
    let new = Answer::Tags(2, RedFiles::tags(&[file]));
    desk.browser.take(&mut desk.ui, new);
    desk.wait_for_red(&["a"]);
    let old = Answer::Tags(1, Tags::default());
    desk.browser.take(&mut desk.ui, old);
    desk.frame();
    assert_eq!(desk.red(), ["a"]);
    std::fs::remove_dir_all(room).expect("the test folder goes");
}

#[test]
fn files_that_are_dragged_go_to_the_folder_and_come_back() {
    let mut desk = Desk::new();
    let folder = std::env::temp_dir().join(format!("oryn-drag-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("to").join("in")).expect("a folder");
    let file = folder.join("a.txt");
    std::fs::write(&file, "a").expect("a file");
    let to = Place::Inside {
        parent: folder.join("to").into(),
        name: "in".into(),
    };
    let there = folder.join("to").join("in").join("a.txt");
    let put = |desk: &mut Desk, moves, words: &str| {
        let work = Work::Put {
            files: vec![file.clone()],
            to: to.clone(),
            moves,
        };
        desk.browser.work(&mut desk.ui, work);
        desk.wait_for(words);
    };
    let is = || (file.exists(), there.exists());
    put(&mut desk, true, "Moved 1 item to in");
    assert_eq!(is(), (false, true));
    assert!(desk.press("cmd-z"));
    desk.wait_for("Undone");
    assert_eq!(is(), (true, false));
    assert!(desk.press("cmd-shift-z"));
    desk.wait_for("Redone");
    assert_eq!(is(), (false, true));
    assert!(desk.press("cmd-z"));
    desk.wait_for("Undone");
    put(&mut desk, false, "Copied 1 item to in");
    assert_eq!(is(), (true, true));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn nothing_is_offered_when_nothing_is_newer() {
    let mut desk = Desk::new();
    let looks = desk.looks(vec![Ok(None)]);
    assert_eq!(looks.load(Ordering::SeqCst), 1);
    assert!(!desk.shows("Update to"));
    desk.go_on();
    assert!(desk.browser.leaves.is_none());
}

#[test]
fn a_release_that_comes_out_while_oryn_is_open_is_offered() {
    let mut desk = Desk::new();
    let looks = desk.looks(vec![
        Ok(None),
        Ok(Some("9.9.8")),
        Ok(Some("9.9.9")),
        Ok(None),
    ]);
    let wakes = desk.ui.next_wake().expect("a frame for the next look");
    assert!(wakes > Instant::now() + LOOK_AGAIN / 2);
    desk.after(LOOK_AGAIN / 2);
    assert_eq!(looks.load(Ordering::SeqCst), 1, "it is too early");
    desk.after(LOOK_AGAIN);
    assert!(desk.shows("Update to 9.9.8"));
    desk.after(LOOK_AGAIN);
    assert!(desk.shows("Update to 9.9.9"));
    desk.after(LOOK_AGAIN);
    assert!(!desk.shows("Update to"), "the release was taken back");
}

#[test]
fn a_look_that_fails_is_tried_again_soon() {
    let mut desk = Desk::new();
    desk.looks(vec![
        Err("No network"),
        Ok(Some("9.9.9")),
        Err("No network"),
    ]);
    assert!(!desk.shows("Update to"));
    desk.after(LOOK_SOON);
    assert!(desk.shows("Update to 9.9.9"));
    desk.after(LOOK_AGAIN);
    assert!(desk.shows("Update to 9.9.9"), "what was found stays");
}

#[test]
fn an_update_that_is_in_place_is_not_looked_for_again() {
    let mut desk = Desk::new();
    let looks = desk.looks(vec![Ok(Some("9.9.9"))]);
    desk.go_on();
    desk.wait_for("Restart to update");
    desk.after(LOOK_AGAIN);
    assert_eq!(looks.load(Ordering::SeqCst), 1);
    assert!(desk.shows("Restart to update"));
}

#[test]
fn an_update_is_put_in_place_and_then_oryn_starts_again() {
    let mut desk = Desk::new();
    let (go, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    desk.offer(move || {
        let _ = gate.lock().expect("the gate").recv();
        Ok("/Applications/Oryn.app".into())
    });
    desk.go_on();
    assert!(desk.shows("Getting Oryn 9.9.9"));
    assert!(!desk.shows("Update to"), "one press is enough");
    assert!(desk.press("cmd-q"), "it asks before it breaks the update");
    assert!(desk.shows("Quit while Oryn is still working?"));
    desk.press("escape");
    assert!(!desk.shows("Quit while Oryn is still working?"));
    go.send(()).expect("it waits");
    desk.wait_for("Restart to update");
    assert!(desk.shows("Oryn 9.9.9 is in place"));
    desk.go_on();
    let app = Path::new("/Applications/Oryn.app");
    assert!(matches!(&desk.browser.leaves, Some(Leave::Restart(to)) if to == app));
}

#[test]
fn an_update_that_fails_says_why_and_can_be_tried_again() {
    let mut desk = Desk::new();
    desk.offer(|| Err("No network".into()));
    desk.go_on();
    desk.wait_for("Oryn is not updated. No network");
    assert!(desk.shows("Update to 9.9.9"));
    assert!(desk.browser.leaves.is_none());
}

#[test]
fn an_update_that_fails_during_a_copy_says_why() {
    let mut desk = Desk::new();
    desk.offer(|| Err("No network".into()));
    desk.browser.window.working(&mut desk.ui, "Copying, 45%");
    desk.go_on();
    desk.wait_for("Oryn is not updated. No network");
    desk.browser.window.working(&mut desk.ui, "Copying, 46%");
    desk.frame();
    assert!(desk.shows("Oryn is not updated. No network"));
}

#[test]
fn quit_asks_only_while_there_is_work_and_the_second_time_it_quits() {
    let mut desk = Desk::new();
    desk.frame();
    let quits = |desk: &mut Desk| {
        let used = desk.press("cmd-q");
        let leaves = matches!(desk.browser.leaves.take(), Some(Leave::Quit));
        assert_eq!((used, leaves), (!MAC, !MAC), "on macOS the system quits");
    };
    quits(&mut desk);
    desk.browser.update = Update::Getting;
    assert!(desk.press("cmd-q"));
    assert!(desk.browser.leaves.is_none());
    quits(&mut desk);
    desk.browser.work(&mut desk.ui, Work::Quit);
    assert!(matches!(desk.browser.leaves, Some(Leave::Quit)));
}

struct Paper(PathBuf);

impl Draft for Paper {
    fn save(&self, text: &str, _: bool) -> Result<Saved, String> {
        std::fs::write(&self.0, text).map_err(|error| error.to_string())?;
        Ok(Saved::Kept)
    }
}

fn editing(room: &Packed) -> Desk {
    let mut desk = Desk::with(&room.0.join("in/docs"), FileView::default());
    desk.browser.read = Some(Arc::new(|_, _| {
        Ok(Found::Contents(Contents::Page {
            source: "alpha".into(),
            cut: None,
        }))
    }));
    wait_until(&mut desk, "the folder", listed("a.txt"));
    desk.press("down");
    desk.press("f3");
    desk.wait_for("Edit");
    desk
}

#[test]
fn a_text_is_opened_and_saved_away_from_the_window() {
    let room = Packed::new("edit");
    let mut desk = editing(&room);
    desk.press("e");
    desk.wait_for("This window does not change files");
    desk.browser.edit = Some(Arc::new(|path| {
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        Ok((Arc::new(Paper(path.into())), text))
    }));
    desk.press("e");
    desk.wait_for("Done");
    assert!(desk.browser.may_close(&mut desk.ui), "nothing is written");
    desk.ui.edit(EditCommand::Insert("the ".into()));
    desk.wait_for("Not saved");
    assert!(!desk.browser.may_close(&mut desk.ui));
    desk.wait_for("Save the changes to a.txt?");
    assert!(desk.press("cmd-q") && desk.browser.leaves.is_none());
    desk.click("Save");
    let end = Instant::now() + Duration::from_secs(20);
    while desk.browser.leaves.is_none() {
        assert!(Instant::now() < end, "it does not quit");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    assert!(matches!(desk.browser.leaves, Some(Leave::Quit)));
    let written = std::fs::read_to_string(room.0.join("in/docs/a.txt"));
    assert_eq!(written.expect("the file"), "the alpha");
}

#[test]
fn a_window_that_works_asks_before_it_closes() {
    let mut desk = Desk::new();
    desk.frame();
    assert!(desk.browser.may_close(&mut desk.ui));
    desk.browser.update = Update::Getting;
    assert!(!desk.browser.may_close(&mut desk.ui));
    desk.frame();
    assert!(desk.shows("Quit while Oryn is still working?"));
    assert!(desk.browser.may_close(&mut desk.ui), "the second time");
    desk.browser.work(&mut desk.ui, Work::Leave);
    assert!(desk.browser.leaves.is_some());
}

struct Busy;

impl crate::Shells for Busy {
    fn start(&self, _: crate::Order) -> std::rc::Rc<dyn crate::Shell> {
        std::rc::Rc::new(Busy)
    }
}

impl crate::Shell for Busy {
    fn dress(&self, _: &mut Ui, _: &organza_widgets::Theme) {}

    fn el(&self) -> organza::El {
        div()
    }

    fn focus(&self, _: &mut Ui) {}

    fn go_to(&self, _: &mut Ui, _: &Path) -> bool {
        false
    }

    fn runs_program(&self) -> bool {
        true
    }
}

#[test]
fn a_program_in_the_terminal_is_not_ended_without_a_question() {
    let mut desk = Desk::new();
    let start = Start {
        shells: Some(std::rc::Rc::new(Busy)),
        settings: only(Some(true)),
        ..Start::default()
    };
    desk.browser.begin(&mut desk.ui, start);
    desk.browser.update = Update::Ready("/Oryn.app".into());
    desk.press("f9");
    desk.browser.go_on_with_update(&mut desk.ui);
    desk.frame();
    assert!(desk.shows("Restart Oryn when it has ended"));
    assert!(desk.browser.leaves.is_none());
    assert!(matches!(desk.browser.update, Update::Ready(_)));
    assert!(desk.press("cmd-q"));
    assert!(desk.browser.leaves.is_none());
    assert!(desk.shows("Quit while a program runs in the terminal?"));
    desk.press("escape");
    assert!(!desk.browser.may_close(&mut desk.ui), "the button asks too");
    desk.frame();
    assert!(desk.shows("Quit while a program runs in the terminal?"));
    assert!(desk.browser.may_close(&mut desk.ui), "the second time");
}

#[test]
fn a_restart_waits_for_the_work() {
    let mut desk = Desk::new();
    desk.browser.update = Update::Ready("/Oryn.app".into());
    let folder = std::env::temp_dir().join(format!("oryn-restart-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("to")).expect("a folder");
    for name in ["a.txt", "to/a.txt"] {
        std::fs::write(folder.join(name), name).expect("a file");
    }
    desk.browser.start(Task::Put {
        files: vec![folder.join("a.txt")],
        to: folder.join("to"),
        moves: false,
        checks: None,
    });
    desk.browser.work(&mut desk.ui, Work::Update);
    desk.ui.prepare();
    assert!(desk.shows("Restart it when that is done"));
    assert!(desk.browser.leaves.is_none());
    desk.browser.closing(&mut desk.ui);
    desk.go_on();
    assert!(matches!(desk.browser.leaves, Some(Leave::Restart(_))));
    let _ = std::fs::remove_dir_all(folder);
}

/// Folders of a test's own, by their paths as the window has them.
fn folders<const N: usize>(name: &str, inside: [&str; N]) -> (PathBuf, [String; N]) {
    let root = std::env::temp_dir().join(format!("oryn-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("a folder");
    // Windows may have the folder for these in the short form, such as RUNNER~1.
    let root = organza_files::real_path(&root).expect("it is there");
    let paths = inside.map(|inside| {
        // With the separators of the system.
        let path: PathBuf = root.join(inside).components().collect();
        std::fs::create_dir_all(&path).expect("a folder");
        path.to_string_lossy().into_owned()
    });
    (root, paths)
}

#[test]
fn a_folder_whose_column_is_open_can_be_renamed_and_its_files_stay_in_step() {
    let (root, [folder]) = folders("columns", ["above/one"]);
    std::fs::write(root.join("above/one/first.txt"), "a").expect("a file");
    let files = FileView {
        mode: crate::Mode::Columns,
        ..FileView::default()
    };
    let mut desk = Desk::with(&root.join("above"), files);
    desk.wait_for("one");
    desk.press("down");
    desk.wait_for("first.txt");
    std::fs::write(root.join("above/one/second.txt"), "b").expect("a file");
    desk.wait_for("second.txt");
    let above = Path::new(&folder).parent().expect("the folder above");
    desk.browser.start(Task::Rename {
        folder: above.into(),
        names: vec![("one".into(), "other".into())],
    });
    desk.wait_for("Renamed one to other");
    let end = Instant::now() + Duration::from_secs(20);
    while !desk.labels().iter().any(|label| label == "other") || !desk.shows("first.txt") {
        assert!(Instant::now() < end, "no other in {:?}", desk.labels());
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    desk.press("right");
    desk.press("down");
    desk.wait_for("1 of 2 selected");
    let path = desk.browser.window.path().unwrap_or_default();
    assert!(path.ends_with("other"), "{path}");
    let _ = std::fs::remove_dir_all(root);
}

/// Opens the folder at `path` and selects the file "a.txt" in it.
fn select_in(desk: &mut Desk, path: &str) {
    desk.browser.window.visit(path);
    desk.wait_for("a.txt");
    desk.press("down");
}

fn type_path(desk: &mut Desk, path: &str) {
    desk.ui.edit(EditCommand::SelectAll);
    desk.ui.edit(EditCommand::Insert(path.into()));
    desk.ui.edit(EditCommand::Enter);
    desk.frame();
}

#[test]
fn copy_and_move_go_to_the_folder_that_the_dialog_starts_with() {
    let mut desk = Desk::new();
    let (root, [from, to]) = folders("send", ["from", "to"]);
    std::fs::write(Path::new(&from).join("a.txt"), "a").expect("a file");
    desk.browser.window.visit(to.clone());
    desk.wait_for("This folder is empty");
    desk.press("cmd-\\");
    desk.wait_for("to, files on the right");
    select_in(&mut desk, &from);
    let there = |folder: &str, name: &str| Path::new(folder).join(name).exists();
    desk.press("f5");
    desk.ui.edit(EditCommand::Enter);
    desk.wait_for("Copied 1 item to to");
    assert!(there(&to, "a.txt") && there(&from, "a.txt"));
    assert!(desk.ui.take_file_dialog().is_none());
    // With one pane the files are in that folder already.
    desk.press("cmd-\\");
    desk.press("f5");
    desk.ui.edit(EditCommand::Enter);
    desk.wait_for("Copied 1 item to from");
    assert!(there(&from, "a.txt") && there(&from, "a 2.txt"));
    desk.press("f6");
    desk.ui.edit(EditCommand::Enter);
    desk.wait_for("Nothing moved");
    let count = std::fs::read_dir(&from).expect("the folder").count();
    assert_eq!(count, 2, "all is as it was");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_path_that_is_no_folder_starts_nothing_and_can_be_put_right() {
    let mut desk = Desk::new();
    let (root, [from, to]) = folders("wrong", ["from", "to"]);
    let file = Path::new(&from).join("a.txt");
    std::fs::write(&file, "a").expect("a file");
    select_in(&mut desk, &from);
    desk.press("f6");
    let gone = root.join("gone");
    type_path(&mut desk, &gone.to_string_lossy());
    desk.wait_for("There is no such folder.");
    type_path(&mut desk, &file.to_string_lossy());
    desk.wait_for("This is a file, not a folder.");
    type_path(&mut desk, "to");
    desk.wait_for("Write the whole path");
    assert!(desk.shows("Move 1 item to"), "it is still open");
    assert!(desk.browser.worker.is_none() && file.exists() && !gone.exists());
    type_path(&mut desk, &format!(" {to}/ "));
    desk.wait_for("Moved 1 item to to");
    assert!(!file.exists() && Path::new(&to).join("a.txt").exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_dialog_of_the_system_starts_in_the_same_folder() {
    for (key, verb, done) in [("f5", "Copy", "Copied"), ("f6", "Move", "Moved")] {
        let mut desk = Desk::new();
        let (root, [from, to]) = folders("choose", ["from", "to"]);
        std::fs::write(Path::new(&from).join("a.txt"), "a").expect("a file");
        select_in(&mut desk, &from);
        desk.press(key);
        for answer in [Vec::new(), vec![PathBuf::from(&to)]] {
            desk.click("Choose…");
            let (id, dialog) = desk.ui.take_file_dialog().expect("it asks");
            assert_eq!(dialog.folder.as_deref(), Some(Path::new(&from)));
            assert_eq!(dialog.button.as_deref(), Some(verb));
            let title = format!("{verb} 1 item to");
            assert_eq!(dialog.title.as_ref(), Some(&title));
            let chosen = !answer.is_empty();
            desk.ui.answer_file_dialog(id, answer);
            desk.frame();
            assert_eq!(desk.labels().contains(&title), !chosen);
        }
        desk.wait_for(&format!("{done} 1 item to to"));
        assert!(Path::new(&to).join("a.txt").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The folder that the dialog for copy and move takes for `path`.
fn find_folder(path: &str) -> Result<PathBuf, String> {
    let found = find(path, folder_at)?;
    assert_eq!(found.file, None);
    Ok(found.folder)
}

#[test]
fn a_folder_is_found_by_the_path_that_people_write() {
    let (root, [deep]) = folders("find", ["one/deep"]);
    let one = root.join("one");
    let (deep, name) = (PathBuf::from(deep), one.display());
    for path in [
        format!("{name}/deep"),
        format!("{name}/deep/"),
        format!("{name}//./deep//"),
    ] {
        assert_eq!(find_folder(&path), Ok(deep.clone()), "{path}");
    }
    let real = organza_files::real_path(&one).expect("it is there");
    assert_eq!(find_folder(&format!("{name}/deep/..")), Ok(real));
    for path in ["~", "~/", "~//"] {
        assert_eq!(find_folder(path), Ok(home()), "{path}");
    }
    std::fs::write(one.join("file"), "").expect("a file");
    let none = Err("There is no such folder.".to_string());
    assert_eq!(find_folder(&format!("{name}/no")), none);
    let file = format!("{name}/file");
    assert!(find_folder(&file).is_err_and(|why| why.contains("a file")));
    assert!(find_folder(&format!("{file}/in it")).is_err());
    for path in ["deep", "./deep", "../deep", "~other", "~other/deep"] {
        let why = find_folder(path).expect_err(path);
        assert!(why.starts_with("Write the whole path"), "{path}: {why}");
    }
    if WINDOWS {
        for path in ["C:", "C:deep", r"\deep", "/deep"] {
            assert!(find_folder(path).is_err(), "{path}");
        }
        let turned = deep.to_string_lossy().replace('\\', "/");
        assert_eq!(find_folder(&turned), Ok(deep));
        assert_eq!(find_folder(r"~\"), Ok(home()));
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_path_is_taken_as_it_is_typed_and_else_without_what_is_around_it() {
    let (root, [plain]) = folders("around", ["a"]);
    let right = Ok(PathBuf::from(&plain));
    for path in [
        format!("  {plain}\t"),
        format!("\"{plain}\""),
        format!(" \"{plain}\" "),
        format!("'{plain}'"),
    ] {
        assert_eq!(find_folder(&path), right, "{path}");
    }
    assert_eq!(find_folder("\"~\""), Ok(home()));
    for path in [
        "\"",
        "\"\"",
        "'",
        &format!("\"{plain}"),
        &format!("\"{plain}'"),
    ] {
        assert!(find_folder(path).is_err(), "{path}");
    }
    // Windows has no such names.
    if !WINDOWS {
        for name in ["a ", "a\"", "a'", "two\nlines "] {
            let path = root.join(name).to_string_lossy().into_owned();
            std::fs::create_dir(&path).expect("a folder");
            assert_eq!(find_folder(&path), Ok(path.clone().into()), "{name:?}");
            let quoted = format!("\"{path}\"");
            assert_eq!(find_folder(&quoted), Ok(path.into()), "{name:?}");
        }
        assert_eq!(find_folder(&plain), right);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_link_leads_to_a_place_that_is_there() {
    let (root, [one, two]) = folders("target", ["one", "one/two"]);
    let real = organza_files::real_path(Path::new(&one)).expect("it is there");
    let link = |name: &str, to: &str| {
        let at = root.join(name);
        std::os::unix::fs::symlink(to, &at).expect("a link");
        target_of(&at).map(|found| (found.folder, found.file))
    };
    let right = Ok((real.clone(), Some("two".to_string())));
    assert_eq!(link("whole", &two), right);
    assert_eq!(link("short", "one/two"), right);
    assert_eq!(link("around", "one/two/../two"), right);
    let above = real
        .parent()
        .map(|above| (above.into(), Some("one".into())));
    assert_eq!(link("up", "one/two/.."), above.ok_or_else(String::new));
    assert_eq!(link("disk", "/"), Ok(("/".into(), None)));
    let why = link("broken", "gone").expect_err("it leads nowhere");
    assert_eq!(why, "What the link leads to is not there.");
    assert!(target_of(Path::new(&two)).is_err(), "it is no link");
    let _ = std::fs::remove_dir_all(root);
}

/// The folder that is shown for `path`, and the file that is selected in it.
fn find_shown(path: &str) -> Result<(PathBuf, Option<String>), String> {
    find(path, |path| shown_at(path, None)).map(|found| (found.folder, found.file))
}

#[test]
fn a_path_leads_to_a_folder_or_to_a_file_in_its_folder() {
    let (root, [one, app]) = folders("lead", ["one", "one/Tool.app/Contents"]);
    std::fs::write(Path::new(&one).join("a.txt"), "").expect("a file");
    let folder = PathBuf::from(&one);
    let file = |name: &str| Ok((folder.clone(), Some(name.to_string())));
    for path in [one.clone(), format!("{one}/"), format!(" '{one}' ")] {
        assert_eq!(find_shown(&path), Ok((folder.clone(), None)), "{path}");
    }
    for path in [format!("{one}/a.txt"), format!("\"{one}//a.txt\"")] {
        assert_eq!(find_shown(&path), file("a.txt"), "{path}");
    }
    let real = organza_files::real_path(&folder).expect("it is there");
    let round = format!("{app}/../../a.txt");
    assert_eq!(find_shown(&round), Ok((real, Some("a.txt".into()))));
    assert_eq!(find_shown("~"), Ok((home(), None)));
    let disk = home().ancestors().last().expect("a disk").to_path_buf();
    assert_eq!(find_shown(&disk.to_string_lossy()), Ok((disk, None)));
    let none = Err("There is no such folder or file.".to_string());
    for path in ["no", "a.txt/", "a.txt/in it"] {
        let path = format!("{one}/{path}");
        // Windows may find the file with a separator at its end.
        if !WINDOWS {
            assert_eq!(find_shown(&path), none, "{path}");
        }
    }
    for path in ["", " ", "one", "./one", "~other"] {
        let why = find_shown(path).expect_err(path);
        assert!(why.starts_with("Write the whole path"), "{path}: {why}");
    }
    // An application opens as a file does. What is in it is a folder as any other.
    let tool = format!("{one}/Tool.app/");
    let inside = (Path::new(&one).join("Tool.app"), None);
    let shown = if MAC { file("Tool.app") } else { Ok(inside) };
    assert_eq!(find_shown(&tool), shown);
    assert_eq!(find_shown(&app), Ok((app.into(), None)));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_is_found_by_the_name_that_its_folder_has_for_it() {
    let (root, [one]) = folders("named", ["one"]);
    let names = [
        "Notes.txt",
        "other.txt",
        "Cafe\u{301}.txt",
        "A long name.txt",
    ];
    for name in names {
        std::fs::write(Path::new(&one).join(name), "").expect("a file");
    }
    for (typed, own) in [
        (names[0], names[0]),
        ("notes.TXT", names[0]),
        (names[2], names[2]),
        ("Caf\u{e9}.txt", names[2]),
        // The short name that Windows gives it.
        ("ALONGN~1.TXT", names[3]),
    ] {
        let found = find_shown(&format!("{one}/{typed}"));
        // Not every disk finds it.
        let there = Path::new(&one).join(typed).exists();
        let right = there.then(|| (PathBuf::from(&one), Some(own.to_string())));
        assert_eq!(found.ok(), right, "{typed}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_typed_path_opens_its_folder_and_selects_the_file() {
    let mut desk = Desk::new();
    let (root, [one, two]) = folders("typed", ["one", "two"]);
    let notes = Path::new(&two).join("Notes.txt");
    std::fs::write(&notes, "").expect("a file");
    std::fs::write(Path::new(&two).join(".secret"), "").expect("a file");
    let selected = |desk: &Desk| {
        let tree = desk.ui.access_tree().into_iter();
        let mut selected = tree.filter(|n| n.selected);
        selected.next().map(|n| n.label)
    };
    desk.browser.window.visit(one.clone());
    desk.wait_for("This folder is empty");
    // The open folder in other capitals is the same one, and no step.
    desk.press("cmd-l");
    type_path(&mut desk, &one.replace("typed", "TYPED"));
    let end = Instant::now() + Duration::from_secs(20);
    while desk.shows("Looking for the folder…") {
        assert!(Instant::now() < end, "it does not end");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    assert_eq!(desk.browser.window.path(), Some(&one[..]));
    desk.press("escape");
    desk.press("cmd-l");
    type_path(&mut desk, &format!("{two}/no"));
    desk.wait_for("There is no such folder or file.");
    assert_eq!(desk.browser.window.path(), Some(&one[..]));
    // Where the disk takes it in other capitals, the file is found all the same.
    let other = notes.with_file_name("notes.TXT");
    let typed = if other.exists() { other } else { notes };
    type_path(&mut desk, &format!("\"{}\"", typed.display()));
    desk.wait_for("Notes.txt");
    assert_eq!(desk.browser.window.path(), Some(&two[..]));
    assert_eq!(selected(&desk).as_deref(), Some("Notes.txt"));
    if !WINDOWS {
        desk.press("cmd-l");
        type_path(&mut desk, &format!("{two}/.secret"));
        desk.wait_for(".secret");
        assert_eq!(selected(&desk).as_deref(), Some(".secret"));
    }
    desk.press("cmd-[");
    desk.wait_for("This folder is empty");
    assert_eq!(desk.browser.window.path(), Some(&one[..]));
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_link_leads_to_its_folder_or_is_the_file() {
    use std::os::unix::fs::symlink;

    let (root, [one, two]) = folders("link", ["one", "two"]);
    let at = |name: &str| Path::new(&two).join(name);
    std::fs::write(Path::new(&one).join("a.txt"), "").expect("a file");
    symlink(&one, at("to a folder")).expect("a link");
    symlink(Path::new(&one).join("a.txt"), at("to a file")).expect("a link");
    symlink(root.join("gone"), at("to nothing")).expect("a link");
    let find = |name| find_shown(&at(name).to_string_lossy());
    assert_eq!(find("to a folder"), Ok((at("to a folder"), None)));
    let file = Some("to a file".to_string());
    assert_eq!(find("to a file"), Ok((PathBuf::from(&two), file)));
    // The pane lists it too.
    let file = Some("to nothing".to_string());
    assert_eq!(find("to nothing"), Ok((PathBuf::from(&two), file)));
    assert!(find_folder(&at("to nothing").to_string_lossy()).is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// The path as it is written, as `==` on paths takes a separator at the end for nothing.
fn written(path: Result<PathBuf, String>) -> Option<String> {
    path.ok().map(|path| path.to_string_lossy().into_owned())
}

#[test]
fn a_folder_in_other_capitals_is_the_one_that_is_there() {
    let inside = ["One/Cafe\u{301}", "One/A long folder"];
    let (root, [deep, long]) = folders("Capitals", inside);
    let one = root.join("One");
    std::fs::write(one.join("a.txt"), "").expect("a file");
    let one = one.to_string_lossy().into_owned();
    for (typed, own) in [
        (one.clone(), &one),
        (one.replace("One", "oNE"), &one),
        (one.replace("Capitals", "capitals"), &one),
        (format!("{}/", one.replace("One", "one")), &one),
        (deep.replace("One", "one"), &deep),
        (deep.replace("e\u{301}", "\u{e9}"), &deep),
        // The short name that Windows gives it.
        (long.replace("A long folder", "ALONGF~1"), &long),
    ] {
        // Not every disk finds it.
        if Path::new(&typed).exists() {
            let own = Some(own.clone());
            assert_eq!(written(find_folder(&typed)), own, "{typed}");
            let shown = find_shown(&typed).map(|(folder, _)| folder);
            assert_eq!(written(shown), own, "{typed}");
        }
    }
    let file = find_shown(&format!("{}/a.txt", one.replace("One", "one")));
    if let Ok((folder, _)) = file {
        assert_eq!(written(Ok(folder)), Some(one));
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_path_through_a_link_keeps_it_and_has_the_names_below_it() {
    let (root, [one, inside]) = folders("through", ["one", "one/Inside/Deep"]);
    let link = root.join("link");
    std::os::unix::fs::symlink(&one, &link).expect("a link");
    let link = link.to_string_lossy().into_owned();
    assert_eq!(written(find_folder(&link)), Some(link.clone()));
    let right = inside.replacen(&one, &link, 1);
    for typed in [right.clone(), format!("{link}/inside/DEEP")] {
        if Path::new(&typed).exists() {
            assert_eq!(written(find_folder(&typed)), Some(right.clone()));
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_hard_link_beside_the_file_is_not_taken_for_it() {
    let (root, [one]) = folders("hard", ["one"]);
    let at = |name: &str| Path::new(&one).join(name);
    std::fs::write(at("Notes.txt"), "").expect("a file");
    for name in ["a", "m", "z"] {
        std::fs::hard_link(at("Notes.txt"), at(name)).expect("a link");
    }
    for typed in ["Notes.txt", "notes.TXT"] {
        if at(typed).exists() {
            let (_, file) = find_shown(&at(typed).to_string_lossy()).expect("it is there");
            assert_eq!(file.as_deref(), Some("Notes.txt"), "{typed}");
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_is_not_shown() {
    use std::os::unix::fs::PermissionsExt;

    let (root, [shut]) = folders("unread", ["shut"]);
    let file = Path::new(&shut).join("a.txt");
    std::fs::write(&file, "").expect("a file");
    let allow = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&shut, mode).expect("it is ours");
    };
    allow(0o300);
    // The administrator reads it.
    if std::fs::read_dir(&shut).is_err() {
        let why = Err("Cannot open this folder: there is no permission for it".to_string());
        assert_eq!(find_shown(&shut), why);
        assert_eq!(find_shown(&file.to_string_lossy()), why);
        assert_eq!(find_folder(&shut), Ok(PathBuf::from(&shut)), "files go in");
    }
    allow(0o700);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn files_go_into_a_folder_that_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;

    let (root, [from, drop, inside]) = folders("shut", ["from", "drop", "drop/inside"]);
    std::fs::write(Path::new(&from).join("a.txt"), "a").expect("a file");
    let allow = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&drop, mode).expect("it is ours");
    };
    let mut desk = Desk::new();
    select_in(&mut desk, &from);
    allow(0o300);
    desk.press("f5");
    type_path(&mut desk, &drop);
    desk.wait_for("Copied 1 item to drop");
    allow(0o000);
    // The administrator gets in.
    if std::fs::metadata(&inside).is_err() {
        let why = "Cannot open this folder: there is no permission for it";
        assert_eq!(find_folder(&inside), Err(why.into()));
        desk.press("f5");
        type_path(&mut desk, &drop);
        desk.wait_for("Nothing copied");
    }
    allow(0o700);
    assert!(Path::new(&drop).join("a.txt").exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_window_opens_with_the_panes_of_the_one_before() {
    let (root, [left, right]) = folders("again", ["left", "right"]);
    std::fs::write(Path::new(&left).join("in the left"), "").expect("a file");
    std::fs::write(Path::new(&right).join("in the right"), "").expect("a file");
    std::fs::write(Path::new(&left).join(".dot in the left"), "").expect("a file");
    std::fs::write(Path::new(&right).join(".dot in the right"), "").expect("a file");
    let file = root.join("state");
    let mut desk = Desk::new();
    desk.browser.window.visit(left.clone());
    desk.wait_for("in the left");
    assert_eq!(State::of(&desk.browser.window).other, None);
    desk.press("cmd-\\");
    desk.press("tab");
    desk.browser.window.visit(right.clone());
    desk.wait_for("in the right");
    desk.press("cmd-1");
    assert!(!desk.shows(".dot"));
    desk.press(if MAC { "cmd-shift-." } else { "cmd-h" });
    assert!(desk.shows(".dot in the right") && !desk.shows(".dot in the left"));
    // Once with both on the screen, and once with the left one hidden.
    for shown in [true, false] {
        if !shown {
            desk.press("cmd-\\");
        }
        let state = State::of(&desk.browser.window);
        state.save(&file).expect("it is kept");
        let state = State::load(&file);
        assert_eq!(state.folder.as_deref(), Some(Path::new(&right)));
        assert_eq!(state.files.mode, Mode::List);
        let other = state.other.clone().expect("the left one");
        assert_eq!((other.shown, other.right), (shown, false));
        assert_eq!(other.files.mode, Mode::Grid);
        assert_eq!((state.files.hidden, other.files.hidden), (true, false));
        assert_eq!(other.folder.as_ref(), Some(&left));

        let mut next = Desk::with(Path::new(&right), state.files);
        next.browser.window.open_other(&mut next.ui, other);
        next.wait_for("in the right");
        if !shown {
            assert!(!next.shows("pane, active"));
            next.press("cmd-\\");
        }
        next.wait_for("in the left");
        assert!(next.shows("The right pane, active"));
        assert!(next.shows(".dot in the right") && !next.shows(".dot in the left"));
        // A hidden one is kept with its folder too, also when it stays hidden.
        let again = State::of(&next.browser.window);
        assert_eq!(again.other.and_then(|o| o.folder), Some(left.clone()));
        assert_eq!(again.folder, state.folder);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_hidden_pane_holds_no_folder_and_shows_what_changed_when_it_comes_back() {
    let (root, [here, deep]) = folders("held", ["here", "above/deep"]);
    std::fs::write(Path::new(&here).join("here.txt"), "").expect("a file");
    let mut desk = Desk::new();
    desk.browser.window.visit(deep.clone());
    desk.wait_for("This folder is empty");
    desk.press("cmd-\\");
    desk.browser.window.visit(here);
    desk.wait_for("here.txt");
    // A folder that moves while it opens does not open.
    desk.wait_for("deep, files on the right");
    desk.press("cmd-\\");
    // Windows renames no folder while one in it is watched. The watch ends on a thread of its own.
    let (above, moved) = (root.join("above"), root.join("moved"));
    let end = Instant::now() + Duration::from_secs(20);
    while let Err(error) = std::fs::rename(&above, &moved) {
        assert!(Instant::now() < end, "it is held: {error}");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    std::fs::rename(&moved, &above).expect("it goes back");
    std::fs::write(Path::new(&deep).join("meanwhile.txt"), "").expect("a file");
    desk.press("cmd-\\");
    desk.wait_for("meanwhile.txt");
    std::fs::write(Path::new(&deep).join("later.txt"), "").expect("a file");
    desk.wait_for("later.txt");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_folder_whose_watch_has_ended_gets_another_with_the_next_listing() {
    let (root, [here]) = folders("unwatched", ["here"]);
    let mut desk = Desk::new();
    desk.browser.window.visit(here.clone());
    desk.wait_for("This folder is empty");
    // So it is when the answer from before the pane was hidden comes after it is back.
    for folder in &mut desk.browser.watched {
        folder.watch = None;
    }
    std::fs::write(Path::new(&here).join("one.txt"), "").expect("a file");
    desk.browser.window.changed(&here);
    desk.wait_for("one.txt");
    std::fs::write(Path::new(&here).join("two.txt"), "").expect("a file");
    desk.wait_for("two.txt");
    let _ = std::fs::remove_dir_all(root);
}

/// A source that answers when it is told to, and the number of its looks.
fn slow(version: &'static str) -> (Look, Sender<()>, Arc<AtomicUsize>) {
    let (go, gate) = channel::<()>();
    let (gate, looks) = (Mutex::new(gate), Arc::new(AtomicUsize::new(0)));
    let count = looks.clone();
    let look = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        let _ = gate.lock().expect("the gate").recv();
        Ok(Some(Newer {
            version: version.into(),
            install: Arc::new(|| Ok("/Oryn.app".into())),
        }))
    });
    (look, go, looks)
}

#[test]
fn the_switch_stops_the_looks_and_on_looks_at_once() {
    for first in [Ok(None), Err("No network")] {
        let mut desk = Desk::new();
        let looks = desk.looks(vec![first, Ok(Some("9.9.9"))]);
        desk.switch();
        assert_eq!(desk.switched(), AccessValue::Toggled(false));
        for wait in [LOOK_SOON, LOOK_AGAIN, 2 * LOOK_AGAIN] {
            desk.after(wait);
        }
        assert_eq!(looks.load(Ordering::SeqCst), 1);
        desk.switch();
        assert_eq!(desk.switched(), AccessValue::Toggled(true));
        // No other frame comes before the look.
        let end = Instant::now() + Duration::from_secs(20);
        while looks.load(Ordering::SeqCst) < 2 {
            assert!(Instant::now() < end, "it does not look");
            thread::sleep(Duration::from_millis(2));
        }
        desk.after(Duration::ZERO);
        desk.press("escape");
        assert!(desk.shows("Update to 9.9.9"));
    }
}

#[test]
fn an_oryn_that_starts_with_the_switch_off_looks_only_once_it_is_on() {
    let mut desk = Desk::new();
    let updates = Some(false);
    desk.browser.show_settings(&mut desk.ui, only(updates));
    let looks = Arc::new(AtomicUsize::new(0));
    let count = looks.clone();
    desk.browser.look_for_newer(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    }));
    desk.frame_at(Instant::now() + LOOK_AGAIN);
    thread::sleep(Duration::from_millis(20));
    assert_eq!(looks.load(Ordering::SeqCst), 0);
    desk.switch();
    desk.after(Duration::ZERO);
    assert_eq!(looks.load(Ordering::SeqCst), 1);
}

#[test]
fn an_answer_that_comes_after_the_switch_is_off_offers_nothing() {
    let mut desk = Desk::new();
    let (look, go, looks) = slow("9.9.9");
    desk.browser.look_for_newer(look);
    desk.frame();
    desk.switch();
    go.send(()).expect("it waits");
    desk.after(Duration::ZERO);
    desk.press("escape");
    assert!(!desk.shows("Update to"));
    assert_eq!(looks.load(Ordering::SeqCst), 1);
}

#[test]
fn a_look_that_is_on_its_way_counts_when_the_switch_is_on_again() {
    let mut desk = Desk::new();
    let (look, go, looks) = slow("9.9.9");
    desk.browser.look_for_newer(look);
    desk.frame();
    desk.switch();
    desk.switch();
    go.send(()).expect("it waits");
    desk.after(Duration::ZERO);
    desk.press("escape");
    assert!(desk.shows("Update to 9.9.9"));
    assert_eq!(looks.load(Ordering::SeqCst), 1);
}

#[test]
fn the_switch_takes_back_an_offer_but_not_an_update_that_was_started() {
    let mut desk = Desk::new();
    let (go, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    desk.offer(move || {
        let _ = gate.lock().expect("the gate").recv();
        Ok("/Oryn.app".into())
    });
    desk.switch();
    desk.press("escape");
    assert!(!desk.shows("Update to 9.9.9"));
    desk.switch();
    desk.press("escape");
    desk.wait_for("Update to 9.9.9");
    desk.go_on();
    desk.switch();
    desk.press("escape");
    go.send(()).expect("it goes on");
    desk.wait_for("Restart to update");
    desk.switch();
    desk.switch();
    desk.press("escape");
    assert!(desk.shows("Restart to update"));
}

#[test]
fn an_update_that_fails_is_offered_again_only_while_the_switch_is_on() {
    for on in [true, false] {
        let mut desk = Desk::new();
        let (go, gate) = channel::<()>();
        let gate = Mutex::new(gate);
        desk.offer(move || {
            let _ = gate.lock().expect("the gate").recv();
            Err("No network".into())
        });
        desk.go_on();
        if !on {
            desk.switch();
            desk.press("escape");
        }
        go.send(()).expect("it goes on");
        desk.wait_for("Oryn is not updated. No network");
        assert_eq!(desk.shows("Update to 9.9.9"), on);
    }
}

#[test]
fn the_window_gets_what_it_starts_with() {
    let mut desk = Desk::new();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (pinned, set) = (asked.clone(), asked.clone());
    let (look, _go, looks) = slow("9.9.9");
    let updates = Some(false);
    let start = Start {
        pin: Some(Box::new(move |_, _, shown| {
            pinned.lock().unwrap().push("pin".to_string());
            Ok(shown.to_vec())
        })),
        updates: Some(look),
        settings: only(updates),
        set: Some(Box::new(move |setting| {
            set.lock().unwrap().push(format!("{setting:?}"));
            Ok(())
        })),
        ..Start::default()
    };
    desk.browser.begin(&mut desk.ui, start);
    let folder = Place::At("/Films".into());
    let work = Work::Pin { folder, on: true };
    desk.browser.work(&mut desk.ui, work);
    desk.section("Updates");
    assert_eq!(desk.switched(), AccessValue::Toggled(false));
    assert_eq!(looks.load(Ordering::SeqCst), 0);
    desk.switch();
    assert_eq!(*asked.lock().unwrap(), ["pin", "Updates(true)"]);
    let end = Instant::now() + Duration::from_secs(20);
    while looks.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < end, "it does not look");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn properties_come_from_the_program_until_the_dialog_is_closed() {
    let room = std::env::temp_dir().join(format!("oryn-properties-{}", std::process::id()));
    std::fs::create_dir_all(room.join("inner")).expect("a folder");
    let mut desk = Desk::with(&room, FileView::default());
    desk.wait_for("inner");
    let properties = if MAC { "cmd-i" } else { "alt-enter" };
    desk.press("cmd-a");
    desk.press(properties);
    desk.wait_for("This window knows no more about files");
    desk.press("escape");
    let (sender, asked) = channel();
    desk.browser.examine = Some(Arc::new(move |files, stop, tell| {
        sender.send(files.to_vec()).expect("the test listens");
        let counting = true;
        tell(Ok(Traits {
            size: 5000,
            counting,
            ..Traits::default()
        }));
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(2));
        }
        sender.send(Vec::new()).expect("the test listens");
    }));
    desk.press(properties);
    desk.wait_for("5 KB (5,000 bytes) so far");
    let next = || {
        asked
            .recv_timeout(Duration::from_secs(20))
            .expect("it asks")
    };
    assert_eq!(next(), [room.join("inner")]);
    desk.press("escape");
    assert!(next().is_empty(), "it is told to stop");
    std::fs::remove_dir_all(&room).expect("the room goes");
}

#[test]
fn a_setting_that_is_not_kept_goes_back_and_says_why() {
    let mut desk = Desk::new();
    let looks = desk.looks(vec![Ok(None), Ok(None)]);
    desk.browser.set = Some(Box::new(|_| Err("The disk is full".into())));
    desk.switch();
    assert_eq!(desk.switched(), AccessValue::Toggled(true));
    let words = "The setting stays as it was. The disk is full";
    assert!(desk.shows(words));
    desk.after(LOOK_AGAIN);
    assert_eq!(looks.load(Ordering::SeqCst), 2, "it still looks");
    desk.browser.set = Some(Box::new(|_| Ok(())));
    desk.switch();
    assert_eq!(desk.switched(), AccessValue::Toggled(false));
    assert!(!desk.shows(words));
}

#[test]
fn the_toolbar_stays_where_it_was_when_its_place_is_not_kept() {
    let mut desk = Desk::new();
    let middle = |desk: &Desk| {
        let mut tree = desk.ui.access_tree().into_iter();
        let button = tree.find(|node| node.label == "New folder");
        button.expect("the button").bounds.center()
    };
    let top = middle(&desk);
    let set = |desk: &mut Desk, place| {
        let work = Work::Set(Setting::Toolbar(place));
        desk.browser.work(&mut desk.ui, work);
        desk.frame();
    };
    desk.browser.set = Some(Box::new(|_| Err("The disk is full".into())));
    set(&mut desk, ToolbarPlace::Bottom);
    assert_eq!(middle(&desk), top);
    assert!(desk.shows("The setting stays as it was. The disk is full"));
    desk.browser.set = Some(Box::new(|_| Ok(())));
    set(&mut desk, ToolbarPlace::Bottom);
    assert!(middle(&desk).y > 700.);
    // Another change leaves it there.
    desk.switch();
    desk.press("escape");
    assert!(middle(&desk).y > 700.);
}

#[test]
fn a_language_is_chosen_when_the_host_keeps_it() {
    let mut desk = Desk::new();
    let english = Setting::Language(Some(Language::ENGLISH));
    let value = |desk: &mut Desk| {
        desk.section("Appearance");
        let mut tree = desk.ui.access_tree().into_iter();
        let menu = tree.find(|node| node.role == Role::PopUpButton && node.label == "Language");
        let value = menu.expect("the menu").value;
        desk.press("escape");
        value
    };
    let shown = |name: &str| AccessValue::Text(name.into());
    desk.browser.set = Some(Box::new(|_| Err("The disk is full".into())));
    (desk.browser).work(&mut desk.ui, Work::Set(english.clone()));
    assert!(desk.shows("The setting stays as it was. The disk is full"));
    assert_eq!(value(&mut desk), shown("As the system (English)"));
    desk.browser.set = Some(Box::new(|_| Ok(())));
    desk.browser.work(&mut desk.ui, Work::Set(english));
    assert_eq!(value(&mut desk), shown("English"));
}

#[test]
fn another_change_leaves_the_other_switches_as_they_are() {
    let (bars, files) = ("Sidebar and toolbar", "Files");
    for (setting, section, label) in [
        (Setting::Shortcuts(true), bars, "Show shortcuts"),
        (Setting::PanePaths(true), bars, "Path bar in each pane"),
        (
            Setting::FolderSizes(true),
            files,
            "Always count folder sizes",
        ),
    ] {
        let mut desk = Desk::new();
        desk.browser.work(&mut desk.ui, Work::Set(setting));
        desk.switch();
        desk.section(section);
        let mut tree = desk.ui.access_tree().into_iter();
        let shows = tree.find(|node| node.label == label && node.role == Role::Switch);
        assert_eq!(shows.expect(label).value, AccessValue::Toggled(true));
    }
}

#[test]
fn a_setting_is_kept_as_the_switch_shows_it() {
    let mut desk = Desk::new();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = asked.clone();
    desk.browser.set = Some(Box::new(move |setting| {
        heard.lock().unwrap().push(setting.clone());
        Ok(())
    }));
    desk.switch();
    desk.switch();
    let right = [Setting::Updates(false), Setting::Updates(true)];
    assert_eq!(*asked.lock().unwrap(), right);
}

#[test]
fn a_change_of_one_choice_for_explorer_reads_both_again() {
    let mut desk = Desk::new();
    desk.browser.set = Some(Box::new(|_| Ok(())));
    desk.browser.reread = Some(Box::new(|settings| {
        settings.explorer_menu = Some(true);
        settings.opens_folders = Some(true);
    }));
    desk.browser.set(&mut desk.ui, Setting::OpensFolders(true));
    assert_eq!(desk.browser.settings.explorer_menu, Some(true));
}

#[test]
fn the_panel_says_so_when_nothing_can_look_for_updates() {
    let mut desk = Desk::new();
    let updates = None;
    desk.browser.show_settings(&mut desk.ui, only(updates));
    let (look, _go, looks) = slow("9.9.9");
    desk.browser.look_for_newer(look);
    desk.frame_at(Instant::now() + LOOK_AGAIN);
    thread::sleep(Duration::from_millis(20));
    assert_eq!(looks.load(Ordering::SeqCst), 0);
    desk.section("Updates");
    // The window for development never looks, also without the variable.
    assert!(desk.shows("This Oryn does not look for updates"));
    assert!(desk.shows("while the environment variable ORYN_NO_UPDATE_CHECK is set"));
    assert!(!desk.shows("because"));
    let tree = desk.ui.access_tree();
    let label = "Look for updates";
    assert!(
        !tree
            .iter()
            .any(|n| n.role == Role::Switch && n.label == label)
    );
}

/// The two files "a" and "b" of a folder.
fn two_files() -> Work {
    Work::Compare(["a", "b"].map(|name| Place::Inside {
        parent: std::env::temp_dir().into(),
        name: name.into(),
    }))
}

#[test]
fn two_files_are_compared_beside_the_window_with_the_program_that_is_chosen() {
    let mut desk = Desk::new();
    let (go, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    desk.browser.compare = Some(Arc::new(move |[first, second], with| {
        let _ = gate.lock().expect("the gate").recv();
        let right = ["a", "b"].map(|name| std::env::temp_dir().join(name));
        assert_eq!([first, second], [&right[0], &right[1]]);
        format!("{with:?}")
    }));
    let with = Comparer::Program("Meld".into());
    desk.browser
        .work(&mut desk.ui, Work::Set(Setting::Compare(with)));
    desk.browser.work(&mut desk.ui, two_files());
    desk.frame();
    assert!(desk.shows("Comparing two files"));
    assert!(!desk.browser.is_busy(), "Oryn can quit");
    go.send(()).expect("it waits");
    desk.wait_for("Program(\"Meld\")");
    assert!(!desk.shows("Comparing two files"));
}

#[test]
fn a_program_that_cannot_be_kept_is_not_used() {
    let mut desk = Desk::new();
    desk.browser.compare = Some(Arc::new(|_, with| format!("{with:?}")));
    desk.browser.set = Some(Box::new(|_| Err("The disk is full".into())));
    let with = Comparer::Command("mydiff".into());
    desk.browser
        .work(&mut desk.ui, Work::Set(Setting::Compare(with)));
    desk.frame();
    assert!(desk.shows("The setting stays as it was. The disk is full"));
    desk.browser.work(&mut desk.ui, two_files());
    desk.wait_for("Automatic");
}

#[test]
fn a_window_without_a_program_around_it_says_that_it_does_not_compare() {
    let mut desk = Desk::new();
    desk.browser.work(&mut desk.ui, two_files());
    desk.frame();
    assert!(desk.shows("This window does not compare files"));
}

#[derive(Default)]
struct Opened(Mutex<Vec<(String, usize)>>);

impl Openers for Opened {
    fn open_with(&self, program: &str, files: &[PathBuf]) -> Result<Vec<String>, String> {
        let mut opened = self.0.lock().expect("the list");
        opened.push((program.into(), files.len()));
        Ok(opened.iter().map(|(name, _)| name.clone()).collect())
    }

    fn edit(&self, editor: &str, _: &[PathBuf]) -> Result<(), String> {
        Err(format!("Cannot start “{editor}”"))
    }
}

#[test]
fn files_open_in_another_program_and_in_the_editor_of_the_settings() {
    let mut desk = Desk::new();
    let files = vec![home().join("a.txt")];
    let edit = Work::OpenInEditor(files.clone());
    let with = |program: &str| Work::OpenWith {
        files: files.clone(),
        program: program.into(),
    };
    for work in [edit.clone(), with("gimp")] {
        desk.browser.work(&mut desk.ui, work);
        desk.frame();
        assert!(desk.shows("This window opens no other programs"));
        desk.browser.window.say(&mut desk.ui, "");
    }
    let opened = Arc::new(Opened::default());
    desk.browser.openers = Some(opened.clone());
    desk.browser.set = Some(Box::new(|_| Ok(())));
    let editor = Setting::Editor("kate".into());
    desk.browser.work(&mut desk.ui, Work::Set(editor));
    desk.browser.work(&mut desk.ui, with("gimp"));
    desk.browser.work(&mut desk.ui, edit);
    desk.wait_for("Cannot start “kate”");
    wait_until(&mut desk, "it is remembered", |desk| {
        desk.browser.settings.openers == ["gimp"]
    });
    assert_eq!(*opened.0.lock().expect("the list"), [("gimp".into(), 1)]);
}

#[test]
fn the_text_of_files_is_copied_and_a_copied_text_becomes_a_file() {
    let mut desk = Desk::new();
    let files = vec![home().join("a.txt")];
    let copy = || Work::CopyContents(files.clone());
    desk.browser.work(&mut desk.ui, copy());
    desk.frame();
    assert!(desk.shows("This window reads no files"));
    desk.browser.work(&mut desk.ui, Work::PasteAsFile(home()));
    desk.frame();
    assert!(desk.shows("No text or picture was copied"));
    desk.browser.held = Some(Arc::new(|_| Err("a.txt is not a text".into())));
    desk.browser.work(&mut desk.ui, copy());
    desk.wait_for("a.txt is not a text");
    assert_eq!(desk.ui.copied_text(), None);
    desk.browser.held = Some(Arc::new(|files| {
        Ok(Held::Text {
            text: "one\ntwo".into(),
            lines: files.len() + 1,
        })
    }));
    desk.browser.work(&mut desk.ui, copy());
    desk.wait_for("Copied 2 lines of text");
    assert_eq!(desk.ui.copied_text().as_deref(), Some("one\ntwo"));
    let folder = std::env::temp_dir().join(format!("oryn-pasted-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let paste = Work::PasteAsFile(folder.clone());
    desk.browser.work(&mut desk.ui, paste);
    desk.wait_for("Made the file Pasted text.txt");
    let read = std::fs::read_to_string(folder.join("Pasted text.txt"));
    std::fs::remove_dir_all(&folder).expect("it goes");
    assert_eq!(read.expect("it is there"), "one\ntwo");
}

#[test]
fn a_picture_is_copied_out_of_a_file_and_pasted_as_one() {
    let mut desk = Desk::new();
    let picture = b"\x89PNG";
    desk.browser.held = Some(Arc::new(|_| {
        Ok(Held::Picture {
            png: picture.into(),
            width: 1920,
            height: 1080,
        })
    }));
    let copy = Work::CopyContents(vec![home().join("a.png")]);
    desk.browser.work(&mut desk.ui, copy);
    desk.wait_for("Copied a picture of 1920 × 1080");
    assert_eq!(desk.ui.copied_picture().as_deref(), Some(&picture[..]));
    let folder = std::env::temp_dir().join(format!("oryn-picture-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let paste = Work::Paste {
        folder: folder.as_path().into(),
        moves: false,
    };
    desk.browser.work(&mut desk.ui, paste);
    desk.wait_for("Made the file Pasted picture.png");
    let read = std::fs::read(folder.join("Pasted picture.png"));
    std::fs::remove_dir_all(&folder).expect("it goes");
    assert_eq!(read.expect("it is there"), picture);
}

#[test]
fn a_text_that_comes_late_does_not_replace_what_was_copied_after() {
    let mut desk = Desk::new();
    let (go, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    desk.browser.held = Some(Arc::new(move |files| {
        let slow = files[0].ends_with("slow.txt");
        if slow {
            let _ = gate.lock().expect("the gate").recv();
        }
        let text = if slow { "slow" } else { "quick" }.into();
        Ok(Held::Text {
            text,
            lines: 1 + usize::from(slow),
        })
    }));
    for name in ["slow.txt", "quick.txt"] {
        let work = Work::CopyContents(vec![home().join(name)]);
        desk.browser.work(&mut desk.ui, work);
    }
    desk.wait_for("Copied 1 line of text");
    go.send(()).expect("it waits");
    std::thread::sleep(Duration::from_millis(100));
    desk.frame();
    assert_eq!(desk.ui.copied_text().as_deref(), Some("quick"));
    assert!(desk.shows("Copied 1 line of text"));
}

#[test]
fn programs_that_come_late_leave_why_a_setting_is_not_kept() {
    let mut desk = Desk::new();
    let (go, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    desk.browser.comparers = Some(Arc::new(move || {
        let _ = gate.lock().expect("the gate").recv();
        vec!["Meld".into()]
    }));
    desk.browser.set = Some(Box::new(|_| Err("The disk is full".into())));
    desk.section("Programs and keys");
    let with = Comparer::Program("Meld".into());
    desk.browser
        .work(&mut desk.ui, Work::Set(Setting::Compare(with)));
    desk.frame();
    go.send(()).expect("it waits");
    desk.wait_for("Opens two files");
    assert!(desk.shows("The setting stays as it was. The disk is full"));
}

#[test]
fn the_settings_look_for_programs_each_time_they_open() {
    let mut desk = Desk::new();
    let looks = Arc::new(AtomicUsize::new(0));
    let count = looks.clone();
    desk.browser.comparers = Some(Arc::new(move || {
        match count.fetch_add(1, Ordering::SeqCst) {
            0 => Vec::new(),
            _ => vec!["Meld".into()],
        }
    }));
    desk.frame();
    assert_eq!(looks.load(Ordering::SeqCst), 0);
    for words in ["Oryn found no program", "Opens two files"] {
        desk.section("Programs and keys");
        desk.wait_for(words);
        desk.press("escape");
    }
    assert_eq!(looks.load(Ordering::SeqCst), 2);
}

/// Searches that find what a test sends, and go on until they are stopped or the
/// sender is dropped. The number is of those that go on.
fn searches(desk: &mut Desk) -> (Sender<Hit>, Arc<AtomicUsize>) {
    let (sender, sent) = channel::<Hit>();
    let sent = Arc::new(Mutex::new(sent));
    let going = Arc::new(AtomicUsize::new(0));
    let count = going.clone();
    desk.browser.find = Some(Box::new(move |search| {
        if search.name == "(" {
            return Err("Name: unclosed group".into());
        }
        let (sent, count) = (sent.clone(), count.clone());
        Ok(Box::new(move |stop: &AtomicBool, on_hit| {
            count.fetch_add(1, Ordering::SeqCst);
            while !stop.load(Ordering::Relaxed) {
                match sent.lock().unwrap().try_recv() {
                    Ok(hit) => on_hit(hit),
                    Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(1)),
                    Err(TryRecvError::Disconnected) => break,
                }
            }
            count.fetch_sub(1, Ordering::SeqCst);
            Searched {
                more: true,
                unread: 2,
                gone: false,
            }
        }))
    }));
    (sender, going)
}

/// A file with this name in a folder below the one that is searched.
fn hit(name: &str) -> Hit {
    let parent = std::env::temp_dir().join("sub");
    Hit {
        parent: parent.into(),
        name: name.into(),
        ..Hit::default()
    }
}

fn wait_until(desk: &mut Desk, what: &str, done: impl Fn(&Desk) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(desk) {
        assert!(Instant::now() < end, "not in time: {what}");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
}

/// Searches for `name` with the panel.
fn search_for(desk: &mut Desk, name: &str) {
    wait_until(desk, "a folder", |desk| {
        desk.browser.window.folders().next().is_some()
    });
    desk.press("cmd-shift-f");
    desk.ui.edit(EditCommand::SelectAll);
    desk.ui.edit(EditCommand::Insert(name.into()));
    desk.ui.edit(EditCommand::Enter);
    desk.frame();
}

#[test]
fn a_search_brings_what_it_finds_while_it_goes_on() {
    let mut desk = Desk::new();
    let (send, going) = searches(&mut desk);
    search_for(&mut desk, "x");
    desk.wait_for("Searching… 0 items");
    send.send(hit("first.txt")).unwrap();
    desk.wait_for("first.txt");
    assert!(desk.shows("Searching… 1 item"));
    for i in 0..500 {
        send.send(hit(&format!("more {i}"))).unwrap();
    }
    desk.wait_for("Searching… 501 items");
    assert_eq!(going.load(Ordering::SeqCst), 1);
    // What it finds last comes with its end.
    send.send(hit("last.txt")).unwrap();
    drop(send);
    desk.wait_for("Too many to show them all. 502 items. 2 items could not be read");
    assert!(desk.browser.search.is_none());
}

#[test]
fn a_search_ends_when_nobody_wants_it() {
    type End = fn(&mut Desk);
    let ends: [(&str, End); 4] = [
        ("Stop search", |desk| desk.click("Stop search")),
        ("its tab closes", |desk| {
            desk.press("cmd-w");
        }),
        ("the window closes", |desk| {
            desk.browser.closing(&mut desk.ui)
        }),
        ("the window goes", |desk| *desk = Desk::new()),
    ];
    for (how, end) in ends {
        let mut desk = Desk::new();
        let (send, going) = searches(&mut desk);
        search_for(&mut desk, "x");
        send.send(hit("first.txt")).unwrap();
        desk.wait_for("first.txt");
        assert_eq!(going.load(Ordering::SeqCst), 1);
        end(&mut desk);
        wait_until(&mut desk, how, |_| going.load(Ordering::SeqCst) == 0);
        assert!(desk.browser.search.is_none(), "{how}");
    }
}

#[test]
fn a_search_that_breaks_says_so_and_keeps_what_it_found() {
    let mut desk = Desk::new();
    desk.browser.find = Some(Box::new(|_| {
        Ok(Box::new(|_: &AtomicBool, on_hit| {
            on_hit(hit("first.txt"));
            panic!("a test breaks it");
        }))
    }));
    search_for(&mut desk, "x");
    desk.wait_for("The search failed. 1 item");
    assert!(desk.shows("first.txt") && !desk.shows("Stop search"));
    assert!(desk.browser.search.is_none());
}

#[test]
fn show_in_folder_goes_to_the_very_folder_or_says_that_it_is_gone() {
    // "foo " has gone, and "foo" has a file of that name too.
    let (root, [_, app]) = folders("exact", ["foo", "Game.app"]);
    std::fs::write(root.join("foo/b.txt"), "").expect("a file");
    std::fs::write(Path::new(&app).join("inside.txt"), "").expect("a file");
    let mut desk = Desk::new();
    let (send, _going) = searches(&mut desk);
    search_for(&mut desk, "x");
    let gone = root.join("foo ").to_string_lossy().into_owned();
    for (parent, name) in [(app.clone(), "inside.txt"), (gone.clone(), "b.txt")] {
        let name = name.to_string();
        let hit = Hit {
            parent: parent.into(),
            name,
            ..Hit::default()
        };
        send.send(hit).unwrap();
    }
    desk.wait_for("Searching… 2 items");
    if !WINDOWS {
        desk.press("home");
        desk.click("Show in Folder");
        desk.wait_for("Cannot open");
        assert!(!desk.shows("b.txt"));
        assert_eq!(desk.browser.window.path(), Some(&gone[..]));
        desk.press("cmd-w");
    }
    desk.press("end");
    desk.click("Show in Folder");
    wait_until(&mut desk, "the folder", |desk| {
        desk.browser.window.path() == Some(&app)
    });
    desk.wait_for("1 of 1 selected");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn results_get_names_and_leave_with_their_files_until_undo() {
    let (root, [one, two]) = folders("found", ["one", "two"]);
    for folder in [&one, &two] {
        std::fs::write(Path::new(folder).join("report.txt"), "").expect("a file");
    }
    let mut desk = Desk::with(&root, FileView::default());
    let (send, _going) = searches(&mut desk);
    search_for(&mut desk, "report");
    for parent in [&one, &two] {
        let hit = Hit {
            parent: parent.as_str().into(),
            name: "report.txt".into(),
            ..Hit::default()
        };
        send.send(hit).unwrap();
    }
    desk.wait_for("Searching… 2 items");
    drop(send);
    wait_until(&mut desk, "the end of the search", |desk| {
        desk.browser.window.searching().is_none()
    });
    desk.press("home");
    desk.press("f2");
    desk.ui.edit(EditCommand::SelectAll);
    desk.ui.edit(EditCommand::Insert("notes.txt".into()));
    desk.ui.edit(EditCommand::Enter);
    desk.frame();
    let there = |folder: &str, name: &str| Path::new(folder).join(name).exists();
    let is_listed = |desk: &Desk, name: &str| {
        let mut tree = desk.ui.access_tree().into_iter();
        tree.any(|n| n.role == Role::ListItem && n.label == name)
    };
    wait_until(&mut desk, "the new name", |desk| {
        is_listed(desk, "notes.txt")
    });
    assert!(there(&one, "notes.txt") != there(&two, "notes.txt"));
    desk.press("cmd-z");
    wait_until(&mut desk, "the old name", |desk| {
        !is_listed(desk, "notes.txt")
    });
    assert!(there(&one, "report.txt") && there(&two, "report.txt"));
    std::fs::remove_dir_all(&two).expect("it goes");
    desk.press("cmd-t");
    desk.press("cmd-w");
    wait_until(&mut desk, "one result", |desk| {
        let tree = desk.ui.access_tree().into_iter();
        tree.filter(|n| n.role == Role::ListItem && n.label == "report.txt")
            .count()
            == 1
    });
    let _ = std::fs::remove_dir_all(root);
}

/// Every kind of work with the file "a.txt" of `folder`, or that puts it there.
fn all_work(folder: &Location) -> Vec<Work> {
    let files = Selected {
        folder: folder.clone(),
        names: vec!["a.txt".into()],
    };
    let file = Place::Inside {
        parent: folder.clone(),
        name: "a.txt".into(),
    };
    vec![
        Work::Open(files.clone()),
        Work::Compare([file.clone(), file]),
        Work::Copy {
            files: files.clone(),
            moves: true,
        },
        Work::Paste {
            folder: folder.clone(),
            moves: false,
        },
        Work::Send {
            files: files.clone(),
            moves: true,
            to: std::env::temp_dir(),
            checks: None,
        },
        Work::Put {
            files: vec![std::env::temp_dir().join("a")],
            to: Place::At(folder.clone()),
            moves: false,
        },
        Work::Put {
            files: vec![std::env::temp_dir().join("a")],
            to: Place::Inside {
                parent: folder.clone(),
                name: "in".into(),
            },
            moves: true,
        },
        Work::NewFolder {
            folder: folder.clone(),
            name: "new".into(),
        },
        Work::NewFile {
            folder: folder.clone(),
            name: "a".into(),
        },
        Work::Gather {
            files: files.clone(),
            name: "a".into(),
        },
        Work::Rename {
            folder: folder.clone(),
            names: vec![("a.txt".into(), "b.txt".into())],
        },
        Work::Permit {
            files: files.clone(),
            change: Change::default(),
        },
        Work::Tag {
            files: files.clone(),
            tag: "Red".into(),
            on: true,
        },
        Work::Extract(files.clone()),
        Work::Compress {
            files: files.clone(),
            name: "a".into(),
            packing: crate::Packing::default(),
            password: None,
        },
        Work::Encrypt {
            files: files.clone(),
            with: Seal::Passphrase(Secret::new("abc")),
        },
        Work::Decrypt {
            files: files.clone(),
            with: Unseal::Passphrase(Secret::new("abc")),
        },
        Work::Remake {
            files: files.clone(),
            how: Default::default(),
        },
        Work::SetDate {
            files: files.clone(),
            at: crate::Moment {
                year: 2024,
                month: 5,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
            },
        },
        Work::Link(files.clone()),
        Work::Trash(files.clone()),
        Work::Delete(files),
        Work::KeepSums {
            folder: folder.clone(),
            name: "a.sha256".into(),
            sums: Vec::new(),
        },
    ]
}

/// Has the window do this, which it should refuse with these words.
fn refused(work: Work, why: &str) {
    let mut desk = Desk::new();
    let words = format!("{work:?}");
    desk.browser.find = Some(Box::new(|_| panic!("it searches")));
    desk.browser.compare = Some(Arc::new(|_, _| panic!("it compares")));
    desk.browser.pin = Some(Box::new(|_, _, _| panic!("it pins")));
    let red = Arc::<RedFiles>::default();
    desk.browser.tags = Some(red.clone());
    desk.browser.work(&mut desk.ui, work);
    desk.frame();
    assert!(desk.shows(why), "{words}");
    assert!(red.0.lock().expect("the files").is_empty(), "{words}");
    assert!(desk.browser.worker.is_none(), "{words}");
    assert!(desk.browser.cut.is_empty() && desk.ui.copied_files().is_empty());
}

#[test]
fn nothing_is_done_in_a_folder_that_is_not_known() {
    let nowhere = [Location::default(), "here".into(), Location::of_tag("Red")];
    let mut works: Vec<Work> = nowhere.iter().flat_map(all_work).collect();
    works.push(Work::Put {
        files: vec!["Cargo.toml".into()],
        to: Place::At(std::env::temp_dir().into()),
        moves: true,
    });
    works.push(Work::TrashSpares(vec![crate::Spares::Empty(vec![
        "here/in".into(),
    ])]));
    works.push(Work::Run {
        name: "List".into(),
        at: RunAt {
            folder: "here".into(),
            ..RunAt::default()
        },
    });
    let here = || vec![PathBuf::from("Cargo.toml")];
    works.extend([
        Work::CopyContents(here()),
        Work::OpenInEditor(here()),
        Work::OpenWith {
            files: here(),
            program: "Cat".into(),
        },
        Work::PasteAsFile("here".into()),
        Work::FindTarget {
            ticket: 1,
            link: "here".into(),
        },
        Work::Split {
            file: "Cargo.toml".into(),
            size: 1,
        },
        Work::Join("Cargo.toml.001".into()),
        Work::Again(crate::Again {
            files: here(),
            to: "here".into(),
            moves: true,
            checks: None,
        }),
    ]);
    for work in works {
        refused(work, "the folder is not known");
    }
}

/// A picture of one pixel, as a PNG file.
const PIXEL: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0\x3a\x7e\x9b\x55\
    \0\0\0\x0aIDAT\x78\x9c\x63\x60\0\0\0\x02\0\x01\x48\xaf\xa4\x71\0\0\0\0IEND\xae\x42\x60\x82";

/// A folder of this computer with "a.txt" in it, and the one with the same path
/// on a server.
fn twins(name: &str) -> (PathBuf, Location) {
    let folder = std::env::temp_dir().join(format!("oryn-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("in")).expect("a folder");
    std::fs::write(folder.join("a.txt"), "a").expect("a file");
    let there = far(&folder.to_string_lossy());
    (folder, there)
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = folder.read_dir().expect("the folder").flatten();
    let mut names: Vec<String> = entries
        .map(|entry| entry.file_name().to_string_lossy().into())
        .collect();
    names.sort();
    names
}

#[test]
fn nothing_is_done_here_for_a_folder_on_a_server() {
    let (folder, there) = twins("far-work");
    let mut works = all_work(&there);
    works.push(Work::Pin {
        folder: Place::At(there.clone()),
        on: true,
    });
    works.push(Work::Search {
        ticket: 1,
        search: Search {
            folder: there.clone(),
            name: "a".into(),
            ..Search::default()
        },
    });
    // One of the two is here.
    let file = |parent: Location| Place::Inside {
        parent,
        name: "a.txt".into(),
    };
    works.push(Work::Compare([
        file(folder.as_path().into()),
        file(there.clone()),
    ]));
    for work in works {
        refused(work, "This does not work on a server yet");
    }
    assert_eq!(names_in(&folder), ["a.txt", "in"]);
    assert!(names_in(&folder.join("in")).is_empty());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn nothing_is_read_here_for_a_folder_on_a_server() {
    let (folder, there) = twins("far-read");
    // A real one here, so that it opens if it is taken for the other.
    let zip = there.join("a.zip");
    std::fs::write(folder.join("in/a.txt"), "a").expect("a file");
    shed::pack(&folder.join("a.zip"), &folder.join("in"));
    std::fs::write(folder.join("a.png"), PIXEL).expect("a file");
    let mut desk = Desk::new();
    desk.browser.read = Some(Arc::new(|path, _| panic!("{} is read", path.display())));
    desk.browser.examine = Some(Arc::new(|files, _, _| panic!("{files:?} are looked at")));
    desk.browser.edit = Some(Arc::new(|path| panic!("{} is edited", path.display())));
    desk.browser.archives = Some(Arc::new(shed::puts(&[])));
    let answer = |desk: &Desk| {
        let wait = Duration::from_secs(20);
        desk.browser.answers.recv_timeout(wait).expect("an answer")
    };
    desk.browser.edit(EditRequest {
        ticket: 4,
        task: EditTask::Open {
            folder: there.clone(),
            file: "a.txt".into(),
        },
    });
    assert!(matches!(answer(&desk), Answer::Edited(4, Err(_))));
    for folder in [&there, &zip] {
        desk.browser.read(ReadRequest {
            ticket: 1,
            folder: folder.clone(),
            file: "a.txt".into(),
            way: crate::Way::Whole,
            room: (100, 100),
        });
        assert!(matches!(answer(&desk), Answer::Read(1, Err(_))));
    }
    desk.browser.examine(ExamineRequest {
        ticket: 2,
        files: Selected {
            folder: there.clone(),
            names: vec!["a.txt".into()],
        },
        stop: Arc::default(),
    });
    assert!(matches!(answer(&desk), Answer::Examined(2, Err(_))));
    for (from, comes) in [(folder.as_path().into(), true), (there.clone(), false)] {
        desk.browser.picture(PictureRequest {
            ticket: PictureTicket(3),
            folder: from,
            file: "a.png".into(),
            width: 10,
            height: 10,
        });
        let Answer::Pictured(_, picture) = answer(&desk) else {
            panic!("no answer about the picture");
        };
        assert_eq!(picture.is_some(), comes);
        assert!(matches!(answer(&desk), Answer::Kept));
    }

    // The folder itself does not open, and the one here is not shown for it.
    for folder in [there, zip] {
        desk.browser.window.visit(folder);
        desk.wait_for("does not connect to servers");
        assert!(!desk.shows("a.txt"));
        assert_eq!(State::of(&desk.browser.window).folder, None);
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_folder_on_a_server_is_neither_watched_nor_kept_to_open_at_the_start() {
    let text = Box::new(FakeText::default());
    let mut ui = Ui::new(text, size(1200., 800.), 2., div().size_full());
    let mut window = Window::new(&mut ui, Vec::new(), View::default(), FileView::default());
    window.visit(far("/srv"));
    let info = FrameInfo {
        frame: 0,
        time: Instant::now(),
    };
    for _ in 0..2 {
        while let Some(request) = window.next_list() {
            assert_eq!(request.place, Place::At(far("/srv")));
            let folder = Folder {
                trail: vec![Crumb {
                    label: "srv".into(),
                    path: far("/srv"),
                }],
                entries: Default::default(),
                parents: Vec::new(),
                now: 0,
                archive: None,
                left_out: 0,
            };
            window.listed(&mut ui, request.ticket, Ok(folder));
        }
        // The other pane gets the folder of this one.
        window.key(&mut ui, &"cmd-\\".parse().expect("a key"));
        window.frame(&mut ui, &info);
    }
    assert_eq!((window.path(), window.folders().count()), (None, 0));
    let state = State::of(&window);
    let other = state.other.expect("the other pane");
    assert_eq!((state.folder, other.folder), (None, None));
}

#[test]
fn a_new_search_ends_the_one_before() {
    let mut desk = Desk::new();
    let (send, going) = searches(&mut desk);
    search_for(&mut desk, "one");
    desk.wait_for("Searching…");
    search_for(&mut desk, "two");
    wait_until(&mut desk, "one is left", |_| {
        going.load(Ordering::SeqCst) == 1
    });
    send.send(hit("of two.txt")).unwrap();
    desk.wait_for("of two.txt");
    assert!(desk.shows("Search: two") && desk.shows("Searching… 1 item"));
    // One that cannot begin leaves the one that goes on.
    search_for(&mut desk, "(");
    assert!(desk.shows("Name: unclosed group"));
    desk.press("escape");
    send.send(hit("more of two.txt")).unwrap();
    desk.wait_for("more of two.txt");
}

#[test]
fn a_search_that_the_window_does_not_take_leaves_the_one_that_goes_on() {
    let mut desk = Desk::new();
    let (send, going) = searches(&mut desk);
    search_for(&mut desk, "one");
    desk.press("cmd-shift-f");
    desk.ui.edit(EditCommand::Enter);
    // The panel closes before the host gets to the search.
    let escape: Key = "escape".parse().expect("a key");
    assert!(desk.ui.key(&escape) || desk.browser.key(&mut desk.ui, &escape));
    desk.frame();
    send.send(hit("of one.txt")).unwrap();
    desk.wait_for("of one.txt");
    assert_eq!(going.load(Ordering::SeqCst), 1);
}

#[test]
fn a_window_that_cannot_search_says_so() {
    let mut desk = Desk::new();
    search_for(&mut desk, "x");
    assert!(desk.shows("This window does not search"));
}

#[test]
fn the_next_start_opens_the_folder_and_not_the_results() {
    let mut desk = Desk::new();
    let folder = |desk: &Desk| State::of(&desk.browser.window).folder;
    wait_until(&mut desk, "a folder", |desk| folder(desk).is_some());
    let before = folder(&desk);
    let (_send, _going) = searches(&mut desk);
    search_for(&mut desk, "x");
    desk.wait_for("Searching…");
    let state = State::of(&desk.browser.window);
    assert_eq!((state.folder, state.other), (before, None));
}

#[test]
fn a_press_on_stop_ends_the_work_that_the_row_shows() {
    let mut desk = Desk::new();
    let slow: Permit = Arc::new(|path, _, told| while told(path, Some(Ok(()))) {});
    desk.browser.permit = Some(slow);
    let (root, [folder]) = folders("stop", ["it"]);
    for name in ["a", "b"] {
        let files = Selected {
            folder: folder.as_str().into(),
            names: vec![name.into()],
        };
        let change = crate::Change::default();
        (desk.browser).work(&mut desk.ui, Work::Permit { files, change });
    }
    desk.wait_for("1 more to do");
    desk.click("Show all");
    desk.click("Pause");
    desk.wait_for("a. Paused");
    desk.click("Continue");
    wait_until(&mut desk, "it goes on", |desk| {
        !desk.shows("Paused: Changing the")
    });
    desk.click("Close");
    desk.click("Stop");
    desk.wait_for("Changed the");
    desk.wait_for("Changing the");
    assert!(desk.browser.is_busy(), "the other one goes on");
    desk.click("Stop");
    let end = Instant::now() + Duration::from_secs(20);
    while desk.browser.is_busy() {
        assert!(Instant::now() < end, "it does not stop");
        desk.frame();
    }
    let _ = std::fs::remove_dir_all(root);
}

struct Packed(PathBuf);

impl Packed {
    fn new(name: &str) -> Packed {
        let room = std::env::temp_dir().join(format!("oryn-browse-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(room.join("in/docs")).expect("a folder");
        std::fs::write(room.join("in/docs/a.txt"), "alpha").expect("a file");
        let room = organza_files::real_path(&room).expect("a folder");
        shed::pack(&room.join("a.zip"), &room.join("in"));
        Packed(room)
    }

    fn desk(&self) -> Desk {
        let mut desk = Desk::with(&self.0, FileView::default());
        desk.browser.notes = Some(self.0.join("notes"));
        desk.browser.archives = Some(Arc::new(shed::puts(&[])));
        desk
    }

    fn at(&self, path: &str) -> String {
        self.0.join(path).to_string_lossy().into()
    }
}

impl Drop for Packed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn listed(name: &'static str) -> impl Fn(&Desk) -> bool {
    move |desk| {
        let mut tree = desk.ui.access_tree().into_iter();
        tree.any(|node| node.role == Role::ListItem && node.label == name)
    }
}

#[test]
fn a_typed_path_opens_an_archive_and_quick_view_reads_a_file_in_it() {
    let room = Packed::new("read");
    let mut desk = room.desk();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let paths = seen.clone();
    desk.browser.read = Some(Arc::new(move |path, _| {
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        paths.lock().unwrap().push(path.to_path_buf());
        Err(format!("It says {text}"))
    }));
    wait_until(&mut desk, "the folder", listed("a.zip"));
    desk.press("cmd-l");
    desk.ui.edit(EditCommand::SelectAll);
    desk.ui
        .edit(EditCommand::Insert(room.at("a.zip/docs/a.txt")));
    desk.ui.edit(EditCommand::Enter);
    wait_until(&mut desk, "the file", listed("a.txt"));
    let folders = desk.browser.window.folders().map(Path::new);
    let folders: Vec<_> = folders.collect();
    assert_eq!(folders, [room.0.join("a.zip/docs")]);
    desk.press("f3");
    desk.wait_for("It says alpha");
    let seen = seen.lock().unwrap();
    assert!(!seen[0].exists(), "what was unpacked to look at it is gone");
}

#[test]
fn an_archive_is_listed_again_when_it_changes() {
    let room = Packed::new("again");
    let mut desk = room.desk();
    desk.browser.window.visit(room.at("a.zip"));
    wait_until(&mut desk, "the archive", listed("docs"));
    std::fs::write(room.0.join("in/new.txt"), "new").expect("a file");
    shed::pack(&room.0.join("a.zip"), &room.0.join("in"));
    wait_until(&mut desk, "the new file", listed("new.txt"));
    std::fs::remove_file(room.0.join("a.zip")).expect("it goes");
    desk.wait_for("Cannot open");
}

#[test]
fn a_file_that_does_not_come_out_of_its_archive_does_not_open() {
    let room = Packed::new("open");
    let mut desk = room.desk();
    let mut archives = shed::puts(&[]);
    archives.fails = Some("it is locked");
    desk.browser.archives = Some(Arc::new(archives));
    let file = Selected {
        folder: room.at("a.zip/docs").into(),
        names: vec!["a.txt".into()],
    };
    desk.browser.open(&file);
    desk.wait_for("Cannot open a.txt: it is locked");
    let opened = std::fs::read_dir(room.0.join("notes/opened"));
    assert_eq!(opened.expect("the folder").count(), 0);
}

impl Packed {
    fn locked(&self) -> (Desk, Arc<shed::Fake>, String) {
        let right = shed::made_up();
        let mut desk = self.desk();
        let mut archives = shed::puts(&[]);
        archives.password = Some(right.clone());
        let archives = Arc::new(archives);
        desk.browser.archives = Some(archives.clone());
        desk.browser.utilities = Some(Arc::new(Pretended::default()));
        desk.browser.read = Some(Arc::new(|path, _| {
            let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
            Err(format!("It says {text}"))
        }));
        wait_until(&mut desk, "the folder", listed("a.zip"));
        (desk, archives, right)
    }
}

impl Desk {
    fn answer(&mut self, typed: &str) {
        self.wait_for("Enter the password");
        self.ui.edit(EditCommand::Insert(typed.into()));
        self.ui.edit(EditCommand::Enter);
        self.frame();
    }
}

const ASKED: &str = "Enter the password";

#[test]
fn a_locked_archive_opens_with_its_password_and_forgets_it_when_it_is_left() {
    let room = Packed::new("locked");
    let (mut desk, archives, right) = room.locked();
    let wrong = shed::made_up();
    desk.browser.utilities = Some(Arc::new(Pretended {
        refuses: Some(wrong.clone()),
    }));
    let known = || archives.known.lock().unwrap().len();
    desk.browser.window.visit(room.at("a.zip/docs"));
    desk.answer(&wrong);
    desk.wait_for("Wrong password");
    assert!(!listed("a.txt")(&desk) && known() == 0);
    desk.ui.edit(EditCommand::SelectAll);
    desk.answer(&right);
    wait_until(&mut desk, "the file", listed("a.txt"));
    assert!(!desk.shows(ASKED) && known() == 1);
    desk.press("down");
    desk.press("f3");
    desk.wait_for("It says alpha");
    desk.press("escape");
    desk.browser.window.visit(room.at(""));
    wait_until(&mut desk, "the folder", listed("a.zip"));
    wait_until(&mut desk, "nothing known", |_| known() == 0);

    desk.browser.window.visit(room.at("a.zip"));
    desk.wait_for(ASKED);
    desk.press("escape");
    desk.wait_for("it is locked with a password");
    assert!(listed("a.zip")(&desk), "the folder before stays");
}

#[test]
fn quick_view_asks_for_the_password_of_a_file_that_has_its_own() {
    let room = Packed::new("own-lock");
    let (mut desk, _archives, right) = room.locked();
    desk.browser.window.visit(room.at("a.zip/docs"));
    desk.answer(&shed::made_up());
    wait_until(&mut desk, "the file", listed("a.txt"));
    desk.press("down");
    desk.press("f3");
    desk.wait_for("is locked with another password");
    desk.answer(&right);
    desk.wait_for("It says alpha");
}

#[test]
fn a_file_that_a_locked_archive_does_not_have_is_told_and_the_window_closes() {
    let room = Packed::new("copy");
    let (mut desk, _archives, right) = room.locked();
    let file = Selected {
        folder: room.at("a.zip/docs").into(),
        names: vec!["gone.txt".into()],
    };
    desk.browser.open(&file);
    desk.answer(&right);
    desk.wait_for("Cannot open gone.txt: it is not in the archive any more");
    desk.browser.closing(&mut desk.ui);
    assert!(desk.browser.locks.is_none());
}

#[test]
fn a_window_that_closes_waits_for_no_password() {
    let room = Packed::new("closes");
    let (mut desk, archives, _) = room.locked();
    let files = Selected {
        folder: room.at("").into(),
        names: vec!["a.zip".into()],
    };
    desk.browser.work(&mut desk.ui, Work::Extract(files));
    desk.wait_for(ASKED);
    let start = Instant::now();
    desk.browser.closing(&mut desk.ui);
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(archives.known.lock().unwrap().is_empty());
    assert!(!room.0.join("a").exists());
}

type Kept = Result<Vec<OwnCommand>, String>;

#[derive(Default)]
struct Own {
    list: Mutex<Vec<OwnCommand>>,
    ran: Mutex<Vec<(String, RunAt)>>,
    visits: Mutex<Vec<PathBuf>>,
}

struct Slow(bool);

impl Started for Slow {
    fn has_ended(&mut self) -> bool {
        self.0
    }

    fn stop(&mut self) {
        self.0 = true;
    }

    fn how_it_went(self: Box<Self>) -> Option<String> {
        Some("It was stopped".into())
    }
}

struct Quick;

impl Started for Quick {
    fn has_ended(&mut self) -> bool {
        true
    }

    fn stop(&mut self) {}

    fn how_it_went(self: Box<Self>) -> Option<String> {
        None
    }
}

impl KeepCommands for Own {
    fn read(&self) -> Kept {
        Ok(self.list.lock().unwrap().clone())
    }

    fn put(&self, before: Option<&str>, command: &OwnCommand) -> Kept {
        if command.line == "bad" {
            return Err("It is not kept".into());
        }
        let mut list = self.list.lock().unwrap();
        list.retain(|own| Some(&own.name[..]) != before);
        list.push(command.clone());
        Ok(list.clone())
    }

    fn remove(&self, name: &str) -> Kept {
        let mut list = self.list.lock().unwrap();
        list.retain(|own| own.name != name);
        Ok(list.clone())
    }

    fn start(&self, name: &str, at: &RunAt) -> Result<Box<dyn Started>, String> {
        self.ran.lock().unwrap().push((name.into(), at.clone()));
        match name {
            "Slow" => Ok(Box::new(Slow(false))),
            "Quick" => Ok(Box::new(Quick)),
            _ => Err("There is no such program".into()),
        }
    }
}

impl KeepFolders for Own {
    fn visited(&self, folder: &Path) {
        self.visits.lock().unwrap().push(folder.into());
    }

    fn often(&self, _: &str, most: usize) -> Vec<PathBuf> {
        let visits = self.visits.lock().unwrap();
        visits.iter().take(most).cloned().collect()
    }

    fn forget(&self) -> Result<(), String> {
        let mut visits = self.visits.lock().unwrap();
        match std::mem::take(&mut *visits).len() {
            0 => Err("There are none".into()),
            _ => Ok(()),
        }
    }
}

fn own(name: &str) -> OwnCommand {
    OwnCommand {
        name: name.into(),
        line: "program".into(),
    }
}

fn with_own(names: &[&str], shortcuts: &[(&str, &str)]) -> (Desk, Arc<Own>) {
    let kept = Arc::new(Own::default());
    *kept.list.lock().unwrap() = names.iter().map(|name| own(name)).collect();
    let shortcuts = shortcuts.iter();
    let shortcuts: Shortcuts = shortcuts
        .map(|(name, key)| (name.to_string(), vec![key.to_string()]))
        .collect();
    let saved = Mutex::new(shortcuts.clone());
    let mut desk = Desk::new();
    let start = Start {
        commands: Some(kept.clone()),
        folders: Some(kept.clone()),
        shortcuts,
        keep_keys: Some(Box::new(move |changes| {
            let mut saved = saved.lock().unwrap();
            for (name, keys) in changes {
                match keys {
                    Some(keys) => saved.insert(name.clone(), keys.clone()),
                    None => saved.remove(name),
                };
            }
            Ok(saved.clone())
        })),
        ..Start::default()
    };
    desk.browser.begin(&mut desk.ui, start);
    let end = Instant::now() + Duration::from_secs(20);
    while desk.browser.own.len() < names.len() || kept.visits.lock().unwrap().is_empty() {
        assert!(Instant::now() < end, "the commands do not come");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    (desk, kept)
}

#[test]
fn an_own_command_runs_with_its_key_and_can_be_stopped() {
    let keys = [("run:Slow", "f9"), ("run:Quick", "f11"), ("run:Bad", "f12")];
    let (mut desk, kept) = with_own(&["Slow", "Quick", "Bad"], &keys);
    desk.press("f9");
    assert!(desk.shows("“Slow” is running"));
    desk.press("cmd-p");
    assert!(desk.shows("Stop Slow"));
    desk.ui.edit(EditCommand::Enter);
    desk.wait_for("It was stopped");
    desk.press("cmd-p");
    assert!(!desk.shows("Stop Slow"));
    desk.press("escape");
    desk.press("f11");
    desk.wait_for("“Quick” is done");
    desk.press("f12");
    desk.wait_for("There is no such program");
    let ran = kept.ran.lock().unwrap();
    assert_eq!(ran.len(), 3);
    assert!(ran[0].1.folder.is_absolute());
    desk.browser.stop_run(99);
    desk.browser.ran(&mut desk.ui, 99, None);
    assert!(desk.shows("There is no such program"));
}

#[test]
fn a_shortcut_goes_along_with_the_name_of_its_command() {
    let (mut desk, _) = with_own(&["Quick"], &[("run:Quick", "f9")]);
    let (ui, browser) = (&mut desk.ui, &mut desk.browser);
    let put = |before: Option<&str>, command| Work::PutCommand {
        before: before.map(String::from),
        command,
    };
    let bad = OwnCommand {
        line: "bad".into(),
        ..own("Other")
    };
    browser.work(ui, put(Some("Quick"), bad));
    assert!(browser.shortcuts.contains_key("run:Quick"));
    browser.work(ui, put(Some("Quick"), own("New ")));
    assert_eq!(browser.shortcuts.keys().collect::<Vec<_>>(), ["run:New"]);
    browser.work(ui, put(None, own("Two")));
    assert_eq!(browser.own, [own("New "), own("Two")]);
    browser.work(ui, Work::DropCommand("Two".into()));
    assert_eq!(browser.shortcuts.len(), 1);
    browser.work(ui, Work::DropCommand("New".into()));
    assert!(browser.shortcuts.is_empty());
}

#[test]
fn folders_are_counted_when_they_are_opened_and_forgotten_when_asked() {
    let (mut desk, kept) = with_own(&[], &[]);
    let here = kept.visits.lock().unwrap()[0].clone();
    let name = here.file_name().unwrap().to_string_lossy().into_owned();
    desk.press("cmd-j");
    let listed = |desk: &Desk| {
        let mut tree = desk.ui.access_tree().into_iter();
        tree.any(|n| n.role == Role::ListItem && n.label == name && n.help.contains(&name))
    };
    let end = Instant::now() + Duration::from_secs(20);
    while !listed(&desk) {
        assert!(Instant::now() < end, "it is not listed");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    desk.press("escape");
    desk.browser.work(&mut desk.ui, Work::ForgetFolders);
    assert!(desk.shows("The folders that you use often are forgotten"));
    desk.browser.work(&mut desk.ui, Work::ForgetFolders);
    assert!(desk.shows("The folders are not forgotten. There are none"));
}

#[derive(Default)]
struct KeptFiles(Mutex<Vec<(PathBuf, bool)>>);

impl KeepFiles for KeptFiles {
    fn used(&self, files: &[PathBuf], changed: bool) {
        let used = files.iter().map(|file| (file.clone(), changed));
        self.0.lock().unwrap().extend(used);
    }

    fn forget(&self) -> Result<(), String> {
        match self.0.lock().unwrap().drain(..).count() {
            0 => Err("There are none".into()),
            _ => Ok(()),
        }
    }
}

#[test]
fn files_that_are_used_are_kept_and_forgotten_when_asked() {
    let mut desk = Desk::new();
    desk.wait_for(" item");
    assert!(!desk.shows("Recent"));
    let kept = Arc::new(KeptFiles::default());
    desk.browser.files = Some(kept.clone());
    desk.browser
        .show_settings(&mut desk.ui, Settings::default());
    desk.frame();
    let tree = desk.ui.access_tree();
    assert!(tree.iter().any(|n| n.label == "Recent"));
    desk.browser.openers = Some(Arc::new(Opened::default()));
    let root = std::env::temp_dir().join(format!("oryn-used-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("new.txt");
    let folder = root.as_path().into();
    let name = "new.txt".into();
    let make = Work::NewFile { folder, name };
    let edit = Work::OpenInEditor(vec![file.clone()]);
    let with = Work::OpenWith {
        files: vec![file.clone()],
        program: "gimp".into(),
    };
    for (work, changed) in [(make, true), (edit, false), (with, false)] {
        desk.browser.work(&mut desk.ui, work);
        let end = Instant::now() + Duration::from_secs(20);
        while kept.0.lock().unwrap().last() != Some(&(file.clone(), changed)) {
            assert!(Instant::now() < end, "it is not kept");
            thread::sleep(Duration::from_millis(2));
            desk.frame();
        }
        kept.0.lock().unwrap().clear();
    }
    std::fs::remove_dir_all(root).unwrap();
    kept.used(&[file], false);
    desk.browser.window.say(&mut desk.ui, "");
    desk.browser.work(&mut desk.ui, Work::ForgetRecent);
    assert!(!desk.shows("The lists are not cleared"));
    desk.browser.work(&mut desk.ui, Work::ForgetRecent);
    assert!(desk.shows("The lists are not cleared. There are none"));
}

#[derive(Default)]
struct KeptTabs(Mutex<[Vec<PathBuf>; 2]>);

impl KeepTabs for KeptTabs {
    fn read(&self) -> [Vec<PathBuf>; 2] {
        self.0.lock().unwrap().clone()
    }

    fn keep(&self, pinned: [Vec<PathBuf>; 2]) -> Result<(), String> {
        if pinned[0].is_empty() {
            return Err("The disk is full".into());
        }
        *self.0.lock().unwrap() = pinned;
        Ok(())
    }
}

#[test]
fn pinned_tabs_are_kept_and_there_again() {
    let mut desk = Desk::new();
    desk.wait_for(" item");
    desk.browser.show_pins(&mut desk.ui);
    desk.browser.keep_pins(&mut desk.ui, Default::default());
    let kept = Arc::new(KeptTabs::default());
    desk.browser.tabs = Some(kept.clone());
    let pinned = [vec!["/some/Plans".into()], vec!["/other".into()]];
    let work = Work::KeepPins(pinned);
    desk.browser.work(&mut desk.ui, work);
    assert_eq!(kept.read()[0], [PathBuf::from("/some/Plans")]);
    assert_eq!(kept.read()[1], [PathBuf::from("/other")]);
    let work = Work::KeepPins(Default::default());
    desk.browser.work(&mut desk.ui, work);
    assert!(desk.shows("The pinned tabs will not be here next time. The disk is full"));
    desk.press("escape");
    desk.browser.show_pins(&mut desk.ui);
    desk.frame();
    let tree = desk.ui.access_tree();
    assert!(tree.iter().any(|n| n.label == "Plans, pinned"));
}

#[test]
fn a_window_that_keeps_nothing_says_so() {
    let mut desk = Desk::new();
    let at = RunAt {
        folder: std::env::temp_dir(),
        ..RunAt::default()
    };
    desk.wait_for(" item");
    let name = String::from("None");
    desk.browser.work(&mut desk.ui, Work::Run { name, at });
    for work in [
        Work::SetKeys(Vec::new()),
        Work::DropCommand("None".into()),
        Work::PutCommand {
            before: None,
            command: own("None"),
        },
    ] {
        desk.browser.window.say(&mut desk.ui, "nothing");
        desk.browser.work(&mut desk.ui, work);
        desk.frame();
        assert!(desk.shows("does not keep them"), "{:?}", desk.labels());
    }
}

struct Leaf {
    file: PathBuf,
    drawn: Mutex<Vec<usize>>,
    closed: AtomicBool,
}

impl Pages for Leaf {
    fn sizes(&self) -> &[(f32, f32)] {
        &[(100., 100.), (100., 100.)]
    }

    fn draw(&self, page: usize, _: u32) -> Result<Image, String> {
        assert!(self.file.exists(), "it is still unpacked");
        self.drawn.lock().unwrap().push(page);
        Ok(Image::new(1, 1, vec![255; 4]).expect("a picture"))
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

#[test]
fn the_pages_of_a_file_in_an_archive_are_drawn_while_it_is_shown_and_then_it_goes() {
    let room = Packed::new("pages");
    let mut desk = room.desk();
    let leaf = Arc::new(Mutex::new(None));
    let made = leaf.clone();
    desk.browser.read = Some(Arc::new(move |path, _| {
        let leaf = Arc::new(Leaf {
            file: path.into(),
            drawn: Mutex::default(),
            closed: AtomicBool::new(false),
        });
        *made.lock().unwrap() = Some(leaf.clone());
        Ok(Found::Contents(Contents::Pages(leaf)))
    }));
    desk.browser.window.visit(room.at("a.zip/docs"));
    wait_until(&mut desk, "the file", listed("a.txt"));
    desk.press("down");
    desk.press("f3");
    let drawn = |leaf: &Leaf| leaf.drawn.lock().unwrap().clone();
    wait_until(&mut desk, "both pages", |_| {
        leaf.lock()
            .unwrap()
            .as_ref()
            .is_some_and(|leaf| drawn(leaf).len() == 2)
    });
    let leaf = leaf.lock().unwrap().take().expect("the pages");
    assert!(!leaf.closed.load(Ordering::SeqCst));
    desk.press("escape");
    assert!(leaf.closed.load(Ordering::SeqCst));
    wait_until(&mut desk, "the end of the file", |_| !leaf.file.exists());
    assert_eq!(drawn(&leaf), [0, 1]);
}

#[derive(Default)]
struct Pretended {
    refuses: Option<String>,
}

impl Utilities for Pretended {
    fn run(&self, job: &crate::Job, _: &AtomicBool, tell: &mut dyn FnMut(Finding)) {
        if let crate::Job::Unlock { password, .. } = job {
            return tell(match self.refuses.as_deref() == Some(password.text()) {
                true => Finding::Refused("Wrong password. Try again.".into()),
                false => Finding::Done { left_out: 0 },
            });
        }
        assert!(matches!(job, crate::Job::FindCopies { .. }), "as asked");
        tell(Finding::Done { left_out: 0 });
    }

    fn may_go(&self, _: &crate::Spares, _: usize) -> Result<(), String> {
        Ok(())
    }

    fn is_as_seen(&self, _: &Path, _: Option<crate::Seen>) -> Result<(), String> {
        Ok(())
    }

    fn rewrite(&self, file: &crate::Rewrite) -> Result<crate::Rewrite, String> {
        Ok(file.clone())
    }

    fn list(&self, _: &[crate::Sum]) -> Vec<u8> {
        Vec::new()
    }
}

#[test]
fn a_utility_answers_in_its_dialog_and_one_that_breaks_says_so() {
    let (root, _) = folders("utility", ["alone", "beside"]);
    let mut desk = Desk::with(&root, FileView::default());
    desk.wait_for("alone");
    desk.press("cmd-shift-u");
    desk.wait_for("This window cannot do it");
    desk.press("escape");
    desk.browser.utilities = Some(Arc::new(Pretended::default()));
    desk.press("cmd-shift-u");
    desk.wait_for("There are no duplicates");
    desk.press("escape");
    desk.press("cmd-a");
    desk.press("cmd-shift-k");
    desk.wait_for("Something in Oryn went wrong");
    std::fs::remove_dir_all(root).expect("it goes");
}

#[test]
fn a_column_counts_as_a_folder_of_the_user_once_it_is_entered() {
    let (root, [folder]) = folders("often-columns", ["above/entered-later"]);
    let folder = PathBuf::from(folder);
    std::fs::write(folder.join("first.txt"), "a").expect("a file");
    let above = folder.parent().expect("the folder above");
    let (mut desk, kept) = with_own(&[], &[]);
    desk.press("cmd-3");
    desk.browser.window.visit(above);
    desk.wait_for("entered-later");
    desk.press("down");
    desk.wait_for("first.txt");
    desk.press("right");
    let end = Instant::now() + Duration::from_secs(20);
    let visits = || {
        let mut visits = kept.visits.lock().unwrap().clone();
        visits.retain(|visit| visit.starts_with(&root));
        visits
    };
    while !visits().contains(&folder) {
        assert!(Instant::now() < end, "it does not count");
        thread::sleep(Duration::from_millis(2));
        desk.frame();
    }
    assert_eq!(visits(), [above.to_path_buf(), folder.clone()]);
    let _ = std::fs::remove_dir_all(root);
}

#[derive(Default)]
struct FakeGit {
    places: Mutex<Vec<PathBuf>>,
    branch: Mutex<Option<String>>,
    looks: AtomicUsize,
}

impl Repositories for FakeGit {
    fn find(&self, _: &Path) -> Vec<PathBuf> {
        self.places.lock().expect("the places").clone()
    }

    fn look(&self, _: &Path, _: &AtomicBool) -> Option<GitState> {
        self.looks.fetch_add(1, Ordering::Relaxed);
        let branch = self.branch.lock().expect("a branch").clone()?;
        Some(GitState {
            head: GitHead {
                branch,
                ..GitHead::default()
            },
            ..GitState::default()
        })
    }
}

#[test]
fn a_repository_is_looked_at_with_its_folder_and_again_when_git_changes_it() {
    let (room, [folder, place, refs]) = folders("git", ["folder", "place", "refs"]);
    let git = Arc::new(FakeGit::default());
    let set = |branch: &str| *git.branch.lock().expect("it") = Some(branch.into());
    set("one");
    let mut desk = Desk::with(Path::new(&folder), FileView::default());
    desk.browser.git = Some(git.clone());
    wait_until(&mut desk, "no repository", |desk| {
        desk.browser.looks.is_at_rest(&folder)
    });
    assert!(!desk.shows("Git branch"));
    assert_eq!(git.looks.load(Ordering::Relaxed), 0);

    let go_to = |places: &[&String]| {
        let places = places.iter().map(PathBuf::from).collect();
        *git.places.lock().expect("it") = places;
    };
    go_to(&[&place]);
    std::fs::write(Path::new(&folder).join("new"), "").expect("a file");
    desk.wait_for("Git branch one");
    set("two");
    std::fs::write(Path::new(&place).join("HEAD"), "").expect("a file");
    desk.wait_for("Git branch two");

    set("three");
    go_to(&[&refs]);
    std::fs::write(Path::new(&folder).join("other"), "").expect("a file");
    desk.wait_for("Git branch three");
    set("four");
    std::fs::write(Path::new(&refs).join("main"), "").expect("a file");
    desk.wait_for("Git branch four");

    go_to(&[]);
    std::fs::write(Path::new(&folder).join("more"), "").expect("a file");
    wait_until(&mut desk, "it is gone", |desk| !desk.shows("Git branch"));
    drop(room);
}

#[test]
fn a_folder_that_is_left_is_not_looked_at_any_more() {
    let (_room, [folder, other]) = folders("git-left", ["folder", "other"]);
    let git = Arc::new(FakeGit::default());
    let mut desk = Desk::with(Path::new(&folder), FileView::default());
    desk.browser.git = Some(git);
    wait_until(&mut desk, "a look", |desk| {
        desk.browser.looks.is_at_rest(&folder)
    });
    desk.browser.window.visit(&other[..]);
    wait_until(&mut desk, "the other", |desk| {
        desk.browser.looks.is_at_rest(&other)
    });
    assert!(!desk.browser.looks.is_at_rest(&folder));
}

struct Copies;

impl Seals for Copies {
    fn seal(&self, file: &Path, to: &Path, _: &Seal, step: &mut Step) -> Result<(), String> {
        assert!(step(1));
        std::fs::copy(file, to).map(drop).map_err(|e| e.to_string())
    }

    fn unseal(&self, file: &Path, to: &Path, _: &Unseal, step: &mut Step) -> Result<(), String> {
        assert!(step(1));
        std::fs::copy(file, to).map(drop).map_err(|e| e.to_string())
    }
}

#[test]
fn files_are_encrypted_and_decrypted_and_a_key_is_chosen() {
    let mut desk = Desk::new();
    desk.browser.seals = Some(Arc::new(Copies));
    let (root, [folder]) = folders("seal", ["in"]);
    std::fs::write(Path::new(&folder).join("a.txt"), "a").expect("a file");
    select_in(&mut desk, &folder);
    let one = |name: &str| Selected {
        folder: folder.as_str().into(),
        names: vec![name.into()],
    };
    let with = Seal::Passphrase(Secret::new("abc"));
    let files = one("a.txt");
    desk.browser
        .work(&mut desk.ui, Work::Encrypt { files, with });
    desk.wait_for("Encrypted 1 item");
    let with = Unseal::Passphrase(Secret::new("abc"));
    let files = one("a.txt.age");
    desk.browser
        .work(&mut desk.ui, Work::Decrypt { files, with });
    desk.wait_for("Decrypted 1 file");
    assert!(Path::new(&folder).join("a 2.txt").exists());
    let ask = Work::ChooseFile {
        ticket: 1,
        title: "A file with a private key".into(),
        start: folder.clone(),
    };
    desk.browser.work(&mut desk.ui, ask);
    let (_, dialog) = desk.ui.take_file_dialog().expect("it asks");
    assert_eq!(dialog.title.as_deref(), Some("A file with a private key"));
    assert_eq!(dialog.folder.as_deref(), Some(Path::new(&folder)));
    let _ = std::fs::remove_dir_all(root);
}

#[derive(Default)]
struct Searches(Mutex<Vec<SavedSearch>>);

impl KeepSearches for Searches {
    fn read(&self) -> Result<Vec<SavedSearch>, String> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn put(&self, before: Option<&str>, search: &SavedSearch) -> Result<Vec<SavedSearch>, String> {
        let mut list = self.0.lock().unwrap();
        list.retain(|saved| Some(&saved.name[..]) != before);
        list.push(search.clone());
        Ok(list.clone())
    }

    fn remove(&self, name: &str) -> Result<Vec<SavedSearch>, String> {
        self.0.lock().unwrap().retain(|saved| saved.name != name);
        self.read()
    }
}

#[test]
fn saved_searches_stand_in_the_sidebar_and_search_again() {
    let mut desk = Desk::new();
    let saved = |name: &str| SavedSearch {
        name: name.into(),
        search: Search {
            folder: std::env::temp_dir().into(),
            name: "x".into(),
            ..Search::default()
        },
    };
    let kept = Arc::new(Searches::default());
    kept.0.lock().unwrap().push(saved("Exes"));
    let start = Start {
        searches: Some(kept.clone()),
        ..Start::default()
    };
    desk.browser.begin(&mut desk.ui, start);
    let (send, _) = searches(&mut desk);
    desk.wait_for("Exes");
    desk.click("Exes");
    send.send(hit("first.txt")).unwrap();
    desk.wait_for("first.txt");
    let (before, search) = (Some("Exes".into()), saved("Other"));
    let work = Work::PutSearch { before, search };
    desk.browser.work(&mut desk.ui, work);
    desk.frame();
    assert!(desk.shows("Other") && !desk.shows("Exes"));
    let work = Work::DropSearch("Other".into());
    desk.browser.work(&mut desk.ui, work);
    desk.frame();
    assert!(!desk.shows("Other") && kept.0.lock().unwrap().is_empty());
}

#[test]
fn a_window_that_keeps_no_searches_says_so() {
    let mut desk = Desk::new();
    let put = Work::PutSearch {
        before: None,
        search: SavedSearch::default(),
    };
    for work in [put, Work::DropSearch("a".into())] {
        desk.browser.work(&mut desk.ui, work);
        desk.frame();
        assert!(desk.shows("This window does not keep them"));
        desk.press("escape");
    }
}

fn far_folder(call: &Call) -> FarFolder {
    let file = |name: &str| FarFile {
        name: name.into(),
        ..FarFile::default()
    };
    FarFolder {
        path: call.path.clone(),
        files: vec![file("there.txt"), file(".hidden")],
        left_out: 1,
    }
}

#[test]
fn copies_go_the_way_that_the_settings_say_from_then_on() {
    let mut desk = Desk::new();
    let ways = desk.browser.ways.clone();
    assert!(!ways.checks.load(Ordering::Acquire));
    let settings = Settings {
        check_copies: true,
        limit: crate::SpeedLimit(25),
        ..only(None)
    };
    desk.browser.show_settings(&mut desk.ui, settings);
    assert!(ways.checks.load(Ordering::Acquire));
    assert_eq!(ways.limit.rate(), 25_000_000);
    desk.browser.set = Some(Box::new(|_| Ok(())));
    desk.browser
        .set(&mut desk.ui, Setting::Limit(crate::SpeedLimit(0)));
    assert_eq!(ways.limit.rate(), 0);
}

struct NeverSame;

impl CheckCopies for NeverSame {
    fn is_same(&self, _: &Path, _: &Path, _: &mut crate::host::Step) -> std::io::Result<bool> {
        Ok(false)
    }
}

#[test]
fn one_copy_is_checked_when_its_dialog_says_so() {
    let mut desk = Desk::new();
    desk.browser.checks = Some(Arc::new(NeverSame));
    let (root, [from, to]) = folders("checked", ["from", "to"]);
    std::fs::write(PathBuf::from(&from).join("a.txt"), "a").expect("a file");
    let send = |checks| Work::Send {
        files: Selected {
            folder: from.as_str().into(),
            names: vec!["a.txt".into()],
        },
        moves: false,
        to: PathBuf::from(&to),
        checks,
    };
    let copy = PathBuf::from(&to).join("a.txt");
    desk.browser.work(&mut desk.ui, send(Some(true)));
    desk.wait_for("Nothing copied. a.txt: the copy of a.txt is not the same as the original, so it was removed");
    assert!(!copy.exists());
    desk.browser.work(&mut desk.ui, send(None));
    desk.wait_for("Copied 1 item to to");
    assert!(copy.exists());
    std::fs::remove_dir_all(root).expect("the folder goes");
}

#[test]
fn what_failed_is_put_again() {
    let mut desk = Desk::new();
    let (root, [from, to]) = folders("again", ["from", "to"]);
    let file = PathBuf::from(&from).join("a.txt");
    std::fs::write(&file, "a").expect("a file");
    let again = Again {
        files: vec![file],
        to: PathBuf::from(&to),
        moves: false,
        checks: None,
    };
    desk.browser.work(&mut desk.ui, Work::Again(again));
    desk.wait_for("Copied 1 item to to");
    assert!(PathBuf::from(&to).join("a.txt").exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_folder_on_a_server_comes_after_the_questions_about_it() {
    let (mut desk, kept) = with_own(&[], &[]);
    desk.browser.visit = Some(Arc::new(|call, _| match &call.reply {
        None => Err(Hurdle::Ask(Question::Password { wrong: false })),
        Some(reply) => {
            assert_eq!(*reply, Reply::Password(Secret::new("hunter2")));
            Ok(far_folder(call))
        }
    }));
    desk.browser.window.visit(far("/srv"));
    desk.wait_for("Password for me");
    desk.ui.edit(EditCommand::Insert("hunter2".into()));
    desk.ui.edit(EditCommand::Enter);
    desk.wait_for("there.txt");
    assert!(desk.shows("1 item") && desk.shows("1 left out"));
    assert!(desk.shows("sftp://me@box") && !desk.shows(".hidden"));
    assert!(desk.browser.watched.is_empty() && desk.browser.calls.is_empty());
    let state = std::env::temp_dir().join(format!("oryn-far-state-{}", std::process::id()));
    State::of(&desk.browser.window)
        .save(&state)
        .expect("a file");
    let text = std::fs::read_to_string(&state).expect("a file");
    let _ = std::fs::remove_file(state);
    // Nor is it among the folders that are used often.
    let visits = format!("{:?}", kept.visits.lock().unwrap());
    for secret in ["hunter2", "box", "srv"] {
        assert!(!text.contains(secret), "{text}");
        assert!(!visits.contains(secret), "{visits}");
    }
}

#[test]
fn a_server_that_hangs_holds_up_nothing_and_is_given_up() {
    let mut desk = Desk::new();
    let (answers, wait) = channel();
    let wait = Mutex::new(wait);
    let stopped = Arc::new(AtomicBool::new(false));
    let told = stopped.clone();
    desk.browser.visit = Some(Arc::new(move |call, stop| {
        let _: Result<(), _> = wait.lock().expect("one at a time").recv();
        told.store(stop.load(Ordering::Relaxed), Ordering::Relaxed);
        Ok(far_folder(call))
    }));
    desk.browser.window.visit(far("/srv"));
    desk.wait_for("Opening sftp://me@box/srv…");
    desk.browser
        .key(&mut desk.ui, &"escape".parse().expect("a key"));
    desk.frame();
    assert!(!desk.shows("Opening"));
    assert!(desk.browser.calls.is_empty());
    answers.send(()).expect("it waits");
    let late = desk.browser.answers.recv_timeout(Duration::from_secs(20));
    let mut late = late.expect("the late answer");
    while !matches!(late, Answer::Visited(..)) {
        late = (desk.browser.answers.recv_timeout(Duration::from_secs(20))).expect("the answer");
    }
    desk.browser.take(&mut desk.ui, late);
    desk.frame();
    assert!(stopped.load(Ordering::Relaxed), "the host was told to stop");
    assert!(!desk.shows("there.txt"));
}
