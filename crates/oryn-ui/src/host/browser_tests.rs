use std::sync::Mutex;

use organza::text::FakeText;
use organza::{div, size};

use super::*;

struct Desk {
    ui: Ui,
    browser: Browser,
}

impl Desk {
    fn new() -> Desk {
        let text = Box::new(FakeText::default());
        let mut ui = Ui::new(text, size(1200., 800.), 2., div().size_full());
        let folder = std::env::temp_dir();
        let browser = Browser::new(&mut ui, &folder, None, View::default(), || {});
        Desk { ui, browser }
    }

    fn frame(&mut self) {
        let info = FrameInfo {
            frame: 0,
            time: Instant::now(),
        };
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

    fn offer(&mut self, install: impl Fn() -> Result<PathBuf, String> + Send + Sync + 'static) {
        let newer = Newer {
            version: "9.9.9".into(),
            install: Arc::new(install),
        };
        self.browser.look_for_newer(move || Some(newer));
        self.wait_for("Update to 9.9.9");
    }

    fn go_on(&mut self) {
        self.browser.work(&mut self.ui, Work::Update);
        self.frame();
    }
}

fn pinned(pins: Option<&[PathBuf]>) -> Vec<(PlaceKind, String)> {
    let pinned = places(pins).swap_remove(1).places;
    pinned.into_iter().map(|p| (p.kind, p.label)).collect()
}

#[test]
fn the_folders_that_are_pinned_stand_in_place_of_the_usual_ones() {
    let usual = pinned(None);
    let labels: Vec<&str> = usual.iter().map(|(_, label)| &label[..]).collect();
    assert_eq!(labels, ["Desktop", "Documents", "Downloads", "Pictures"]);
    let pins = [home().join("Downloads"), "/tmp/Ёлка".into(), "/".into()];
    let right = [
        (PlaceKind::Downloads, "Downloads".into()),
        (PlaceKind::Folder, "Ёлка".into()),
        (PlaceKind::Folder, "/".into()),
    ];
    assert_eq!(pinned(Some(&pins)), right);
}

#[test]
fn a_user_who_took_all_folders_out_gets_none() {
    let groups = places(Some(&[]));
    let titles: Vec<&str> = groups.iter().map(|group| &group.title[..]).collect();
    assert_eq!(titles, ["", "Disks and servers"]);
}

#[test]
fn nothing_is_offered_when_nothing_is_newer() {
    let mut desk = Desk::new();
    let (sender, looked) = channel();
    desk.browser.look_for_newer(move || {
        let _ = sender.send(());
        None
    });
    looked.recv().expect("a look");
    desk.frame();
    assert!(!desk.shows("Update to"));
    desk.go_on();
    assert!(desk.browser.leaves.is_none());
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
    assert!(!desk.press("cmd-q"), "the system quits");
    desk.browser.update = Update::Getting;
    assert!(desk.press("cmd-q"));
    assert!(!desk.press("cmd-q"), "the system quits");
    desk.browser.work(&mut desk.ui, Work::Quit);
    assert!(matches!(desk.browser.leaves, Some(Leave::Quit)));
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
    });
    desk.go_on();
    assert!(desk.shows("Restart it when that is done"));
    assert!(desk.browser.leaves.is_none());
    desk.browser.closing(&mut desk.ui);
    desk.go_on();
    assert!(matches!(desk.browser.leaves, Some(Leave::Restart(_))));
    let _ = std::fs::remove_dir_all(folder);
}
