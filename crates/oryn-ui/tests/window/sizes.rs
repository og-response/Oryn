use std::path::Path;
use std::sync::atomic::Ordering;

use organza::style::{Display, Style};
use organza::{KeyModifiers, PointerButton, Role};
use oryn_ui::{
    Disk, Finding, Job, JobRequest, Mode, Portion, Setting, Settings, Space, Weight, Work,
};

use crate::stage::{COMMAND, Stage};

const KEY: KeyModifiers = KeyModifiers {
    shift: true,
    ..COMMAND
};

fn weight(bytes: u64, files: u64) -> Weight {
    Weight {
        bytes,
        files,
        ..Weight::default()
    }
}

fn portion(name: &str, folder: bool, weight: Weight) -> Portion {
    Portion {
        name: name.into(),
        folder,
        weight,
    }
}

fn space() -> Finding {
    let partial = Weight {
        partial: true,
        ..weight(1000, 1)
    };
    let mount = Weight {
        elsewhere: true,
        ..weight(0, 0)
    };
    let holds = Weight {
        elsewhere: true,
        ..weight(500, 2)
    };
    Finding::Space(Space {
        portions: vec![
            portion("Photos", true, weight(750_000, 3)),
            portion("c.pdf", false, weight(247_500, 1)),
            portion("Work", true, partial),
            portion("Holds", true, holds),
            portion("Mount", true, mount),
        ],
        whole: Weight {
            partial: true,
            ..weight(999_000, 7)
        },
        disk: Some(Disk {
            free: 20_000_000_000,
            total: 500_000_000_000,
        }),
    })
}

impl Stage {
    pub fn says(&self, words: &str) -> bool {
        let mut nodes = self.ui.overlays();
        nodes.push(self.ui.root());
        while let Some(node) = nodes.pop() {
            let hidden = |style: &Style| style.display == Display::None;
            if self.ui.style(node).is_some_and(hidden) {
                continue;
            }
            if self.ui.text(node) == Some(words) {
                return true;
            }
            nodes.extend(self.ui.children(node));
        }
        false
    }

    pub fn work_for(&mut self) -> JobRequest {
        self.window.next_job().expect("something to count")
    }

    pub fn bring(&mut self, job: &JobRequest, findings: impl IntoIterator<Item = Finding>) {
        for finding in findings {
            self.window.finding(&mut self.ui, job.ticket, finding);
        }
        self.frame();
        self.frame();
    }

    fn weigh(&mut self) -> JobRequest {
        self.key_with("s", KEY);
        self.work_for()
    }

    fn press_row(&mut self, name: &str) {
        let tree = self.ui.access_tree().into_iter();
        let mut rows =
            tree.filter(|n| n.role == Role::Button && n.label == name && !n.help.is_empty());
        let at = rows.next().expect(name).bounds.center();
        self.click_at(at);
        self.frame();
    }

    pub fn is_asked(&self) -> bool {
        let tree = self.ui.access_tree();
        tree.iter().any(|n| n.role == Role::Dialog)
    }

    fn pick_beside(&mut self, what: &str) {
        self.press_with(PointerButton::Secondary, organza::point(700., 600.));
        let item = self.node(Role::MenuItem, what).expect(what);
        self.click_at(item.bounds.center());
        self.frame();
    }

    fn end_count(&mut self, job: &JobRequest, weights: Vec<(usize, Option<Weight>)>) {
        let done = Finding::Done { left_out: 0 };
        self.bring(job, [Finding::Weighed(weights), done]);
    }

    fn set_always(&mut self, folder_sizes: bool) {
        let settings = Settings {
            folder_sizes,
            ..Settings::default()
        };
        self.window.set_settings(&mut self.ui, settings, None);
        self.frame();
    }
}

fn paths(job: &JobRequest) -> Vec<String> {
    match &job.job {
        Job::WeighEach(paths) => paths.iter().map(|p| slashes(p)).collect(),
        other => panic!("not sizes: {other:?}"),
    }
}

pub fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn is_weighed(job: &JobRequest, path: &str) -> bool {
    job.job == Job::Weigh(path.into())
}

#[test]
fn disk_space_shows_what_takes_the_room() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.weigh();
    assert!(is_weighed(&job, "/home"));
    stage.bring(&job, [Finding::Seen(5)]);
    assert!(stage.says("Looking at 5 files"));
    stage.bring(&job, [space(), Finding::Done { left_out: 0 }]);
    for words in [
        "≥ 999 KB in 7 files. 20 GB of 500 GB on the disk are free. Not all of it could be read",
        "75%",
        "750 KB",
        "3 files",
        "<1%",
        "≥ 1 KB",
        "1 file, not all could be read",
        "2 files, without another disk in it",
        "Has another disk, which is not counted",
        "File",
    ] {
        assert!(stage.says(words), "{words}");
    }
    stage.key("enter");
    assert!(!stage.is_asked());
    assert!(job.stop.load(Ordering::Relaxed));
}

#[test]
fn disk_space_goes_into_a_folder_and_back() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.weigh();
    stage.bring(&job, [space()]);
    stage.press_row("Photos");
    let inner = stage.work_for();
    let inside = Path::new("/home").join("Photos");
    let inside = inside.to_string_lossy();
    assert!(is_weighed(&inner, "/home/Photos"));
    assert!(job.stop.load(Ordering::Relaxed) && !inner.stop.load(Ordering::Relaxed));
    assert!(stage.says(&inside) && !stage.says("75%"));
    stage.bring(&job, [space()]);
    assert!(!stage.says("75%"), "it is of the folder before");
    stage.bring(&inner, [Finding::Space(Space::default())]);
    assert!(stage.says("This folder is empty"));
    let tree = stage.ui.access_tree().into_iter();
    let mut backs = tree
        .rev()
        .filter(|n| n.role == Role::Button && n.label == "Back");
    let back = backs.next().expect("a way back").bounds.center();
    stage.click_at(back);
    let again = stage.work_for();
    assert!(is_weighed(&again, "/home"));
    stage.bring(&again, [space()]);
    stage.click_at(back);
    assert!(stage.window.next_job().is_none(), "there is no more above");
    stage.press_row("Photos");
    stage.press_named("Open this folder");
    stage.settle();
    assert!(!stage.is_asked());
    assert_eq!(stage.window.path(), Some("/home/Photos"));
}

impl Stage {
    pub fn press_named(&mut self, label: &str) {
        let at = self.button(label).bounds.center();
        self.click_at(at);
        self.frame();
    }
}

#[test]
fn a_file_is_shown_in_its_folder() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.weigh();
    stage.bring(&job, [space()]);
    stage.press_row("c.pdf");
    stage.settle();
    assert!(!stage.is_asked());
    assert_eq!(stage.selected(), ["c.pdf"]);
    assert_eq!(stage.window.path(), Some("/home"));
}

#[test]
fn a_folder_that_cannot_be_looked_at_says_why() {
    let mut stage = Stage::new(Mode::List);
    let job = stage.weigh();
    stage.bring(&job, [Finding::Failed("it is gone".into())]);
    assert!(stage.says("it is gone"));
    stage.press_named("Close");
    assert!(!stage.is_asked());
}

#[test]
fn folders_get_their_sizes_when_asked_and_are_sorted_by_them() {
    let mut stage = Stage::new(Mode::List);
    assert!(stage.window.next_job().is_none());
    stage.pick_beside("Count folder sizes");
    let job = stage.work_for();
    assert_eq!(paths(&job), ["/home/Photos", "/home/Work"]);
    stage.frame();
    assert!(stage.says("…"));
    stage.press_named("Size");
    stage.press_named("Size");
    assert_eq!(stage.tiles()[..2], ["Photos", "Work"]);
    stage.click("Work");
    stage.bring(
        &job,
        [Finding::Weighed(vec![(1, Some(weight(7_000_000, 2)))])],
    );
    assert!(stage.says("7.0 MB") && stage.says("…"));
    stage.end_count(&job, vec![(0, None)]);
    assert!(!stage.says("…"));
    let first = stage.tiles();
    stage.press_named("Size");
    let turned = stage.tiles();
    assert_ne!(first[..2], turned[..2]);
    assert!(stage.says("1 of 5 selected, 7.0 MB"));
    assert_eq!(stage.selected(), ["Work"]);
    assert!(stage.window.next_job().is_none(), "each is counted once");
}

#[test]
fn leaving_the_folder_stops_the_count() {
    let mut stage = Stage::new(Mode::List);
    stage.pick_beside("Count folder sizes");
    let job = stage.work_for();
    assert!(!job.stop.load(Ordering::Relaxed));
    stage.double_click("Work");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert!(job.stop.load(Ordering::Relaxed));
    stage.end_count(&job, vec![(0, Some(weight(7_000_000, 1)))]);
    assert!(stage.window.next_job().is_none());
}

#[test]
fn a_folder_that_becomes_a_column_beside_goes_on_with_its_count_when_it_is_back() {
    let mut stage = Stage::new(Mode::List);
    stage.pick_beside("Count folder sizes");
    let job = stage.work_for();
    stage.key_with("3", COMMAND);
    stage.settle();
    stage.click("Work");
    stage.settle();
    assert!(!job.stop.load(Ordering::Relaxed));
    stage.bring(&job, [Finding::Weighed(vec![(1, Some(weight(4_000, 1)))])]);
    stage.key("right");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Work"));
    assert!(job.stop.load(Ordering::Relaxed));
    assert!(stage.window.next_job().is_none());
    stage.key("left");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home"));
    let rest = stage.work_for();
    assert_eq!(paths(&rest), ["/home/Photos"]);
    stage.end_count(&rest, vec![(0, Some(weight(9_000, 1)))]);
    assert!(stage.window.next_job().is_none());
}

#[test]
fn the_count_can_be_stopped_and_begun_again() {
    let mut stage = Stage::new(Mode::List);
    stage.set_always(true);
    let job = stage.work_for();
    stage.bring(&job, [Finding::Weighed(vec![(0, Some(weight(4_000, 1)))])]);
    stage.pick_beside("Stop counting folder sizes");
    assert!(job.stop.load(Ordering::Relaxed));
    assert!(stage.says("4 KB") && !stage.says("…"));
    assert!(stage.window.next_job().is_none(), "it stays stopped");
    stage.pick_beside("Count folder sizes");
    let again = stage.work_for();
    assert_eq!(paths(&again), ["/home/Photos", "/home/Work"]);
}

#[test]
fn a_folder_that_changed_is_counted_again_and_the_others_keep_their_size() {
    let mut stage = Stage::new(Mode::List);
    stage.pick_beside("Count folder sizes");
    let job = stage.work_for();
    stage.change("/home", |names| {
        names.insert(2, "New/".into());
        names[1] = "Zoo/".into();
    });
    assert!(stage.window.next_job().is_none(), "one count at a time");
    let weights = vec![(0, Some(weight(4_000, 1))), (1, Some(weight(9_000_000, 1)))];
    stage.end_count(&job, weights);
    assert!(stage.says("4 KB") && !stage.says("9.0 MB"));
    let next = stage.work_for();
    assert_eq!(paths(&next), ["/home/New", "/home/Zoo"]);
    stage.end_count(
        &next,
        vec![(0, Some(weight(0, 0))), (1, Some(weight(5_000, 1)))],
    );
    assert!(stage.says("0 KB") && stage.says("5 KB"));
    assert!(stage.window.next_job().is_none());
}

#[test]
fn hidden_folders_are_counted_only_while_they_are_shown() {
    let mut stage = Stage::new(Mode::List);
    stage.change("/home", |names| names.push(".cache/".into()));
    stage.set_always(true);
    let job = stage.work_for();
    assert_eq!(paths(&job), ["/home/Photos", "/home/Work"]);
    stage.end_count(&job, vec![(0, None), (1, None)]);
    stage.pick_beside("Show hidden files");
    let hidden = stage.work_for();
    assert_eq!(paths(&hidden), ["/home/.cache"]);
}

#[test]
fn sizes_are_always_counted_only_in_a_list_of_a_folder() {
    let mut stage = Stage::new(Mode::Grid);
    stage.set_always(true);
    assert!(stage.window.next_job().is_none());
    stage.key_with("1", COMMAND);
    stage.frame();
    assert_eq!(paths(&stage.work_for()).len(), 2);
    stage.disk.push(("/home/a.zip", vec!["in/".into()]));
    stage.window.visit("/home/a.zip");
    stage.settle();
    assert!(stage.window.next_job().is_none());
    stage.key_with("s", KEY);
    assert!(!stage.is_asked() && stage.window.next_job().is_none());
}

#[test]
fn both_panes_have_sizes_of_their_own() {
    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.settle();
    stage.set_always(true);
    let (one, two) = (stage.work_for(), stage.work_for());
    assert_eq!(paths(&one), paths(&two));
    stage.end_count(&two, vec![(0, Some(weight(4_000, 1)))]);
    assert!(stage.says("4 KB"));
    stage.end_count(&one, vec![(0, Some(weight(5_000, 1)))]);
    assert!(stage.says("4 KB") && stage.says("5 KB"));
}

#[test]
fn the_switch_asks_the_host_to_keep_it() {
    let mut stage = Stage::new(Mode::List);
    stage.open_settings(Some(true));
    stage.show_section("Files");
    while stage.window.next_work().is_some() {}
    let switch = stage.node(Role::Switch, "Always count folder sizes");
    stage.click_at(switch.expect("a switch").bounds.center());
    let work = stage.window.next_work();
    assert_eq!(work, Some(Work::Set(Setting::FolderSizes(true))));
}

#[test]
fn the_first_folder_that_is_made_in_a_folder_is_counted_too() {
    let mut stage = Stage::new(Mode::List);
    stage.disk.push(("/home/Flat", vec!["a.txt".into()]));
    stage.window.visit("/home/Flat");
    stage.settle();
    stage.set_always(true);
    assert!(stage.window.next_job().is_none());
    stage.change("/home/Flat", |names| names.insert(0, "New/".into()));
    assert_eq!(paths(&stage.work_for()), ["/home/Flat/New"]);
}

#[test]
fn a_file_is_selected_in_a_folder_that_has_a_column_already() {
    let mut stage = Stage::new(Mode::Columns);
    stage.click("Photos");
    stage.settle();
    let job = stage.weigh();
    stage.bring(&job, [space()]);
    stage.press_row("Photos");
    let inner = stage.work_for();
    let photos = Space {
        portions: vec![portion("two.jpg", false, weight(500, 1))],
        whole: weight(500, 1),
        disk: None,
    };
    stage.bring(&inner, [Finding::Space(photos)]);
    stage.press_row("two.jpg");
    stage.settle();
    assert_eq!(stage.window.path(), Some("/home/Photos"));
    let list = stage.node(Role::List, "Photos").expect("its column");
    let selected = stage.tiles_in(&list).into_iter().filter(|n| n.selected);
    let selected: Vec<_> = selected.map(|n| n.label).collect();
    assert_eq!(selected, ["two.jpg"]);
}
