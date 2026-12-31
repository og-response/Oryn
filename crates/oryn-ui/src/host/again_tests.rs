use super::super::again::look_again;
use super::tests::{Room, desk};
use super::*;
use crate::{FoundHit, Hit, LookAgain, Went};

fn hit(room: &Room, path: &str) -> FoundHit {
    let path = room.at(path);
    FoundHit::new(Hit {
        parent: path.parent().expect("it").to_string_lossy().into(),
        name: path.file_name().expect("it").to_string_lossy().into_owned(),
        ..Hit::default()
    })
}

fn look(room: &Room, found: &[FoundHit], went: Vec<Went>) -> Vec<FoundHit> {
    look_again(LookAgain {
        ticket: 1,
        folder: room.at("In").to_string_lossy().into_owned(),
        here: false,
        found: found.to_vec(),
        went,
    })
}

fn shown(room: &Room, found: &[FoundHit]) -> Vec<String> {
    let there = found.iter().filter(|found| found.there);
    let path = |found: &FoundHit| {
        let path = Path::new(&found.hit.parent).join(&found.hit.name);
        let path = path.strip_prefix(room.at("")).expect("in it").to_owned();
        path.to_string_lossy().replace('\\', "/")
    };
    there.map(path).collect()
}

fn rename(room: &Room, names: &[(&str, &str)]) -> Task {
    let whole = |name: &str| room.at(name).to_string_lossy().into_owned();
    let names = names.iter().map(|&(old, new)| (whole(old), whole(new)));
    Task::Rename {
        folder: PathBuf::new(),
        names: names.collect(),
    }
}

struct Scene {
    room: Room,
    desk: Desk,
    found: Vec<FoundHit>,
}

impl Scene {
    fn new(files: &[&str], hits: &[&str]) -> Scene {
        let room = Room::new(files);
        let found: Vec<_> = hits.iter().map(|path| hit(&room, path)).collect();
        let found = look(&room, &found, Vec::new());
        assert_eq!(shown(&room, &found), hits);
        Scene {
            room,
            desk: desk(None).0,
            found,
        }
    }

    fn after(&mut self, task: Task) -> Vec<String> {
        let outcome = self.desk.work(task);
        assert_eq!(outcome.troubles.count, 0, "{}", outcome.words);
        self.found = look(&self.room, &self.found, outcome.went);
        shown(&self.room, &self.found)
    }
}

#[test]
fn a_result_goes_with_its_new_name_and_comes_back() {
    let mut scene = Scene::new(&["In/a", "In/x/b"], &["In/a", "In/x/b"]);
    let task = rename(&scene.room, &[("In/a", "In/.c")]);
    assert_eq!(scene.after(task), ["In/.c", "In/x/b"]);
    assert!(scene.found[0].hit.hidden);
    assert_eq!(scene.after(Task::Undo(None)), ["In/a", "In/x/b"]);
    assert!(!scene.found[0].hit.hidden);
}

#[test]
fn results_in_a_folder_go_with_it() {
    let hits = ["In/x", "In/x/y/b"];
    let mut scene = Scene::new(&["In/x/y/b"], &hits);
    let task = rename(&scene.room, &[("In/x", "In/z"), ("In/x/y/b", "In/x/y/c")]);
    assert_eq!(scene.after(task), ["In/z", "In/z/y/c"]);
    assert_eq!(scene.after(Task::Undo(None)), hits);
}

#[test]
fn what_leaves_the_folder_or_goes_to_the_trash_leaves_the_results_until_undo() {
    let hits = ["In/a", "In/x/b", "In/x/c"];
    let mut scene = Scene::new(&["In/a", "In/x/b", "In/x/c", "Out/"], &hits);
    let task = scene.room.put(&["In/a"], "Out", true);
    assert_eq!(scene.after(task), ["In/x/b", "In/x/c"]);
    let task = Task::Trash(scene.room.paths(&["In/x"]));
    assert_eq!(scene.after(task), [""; 0]);
    assert!(scene.found[1].thrown && !scene.found[0].thrown);
    assert_eq!(scene.after(Task::Undo(None)), ["In/x/b", "In/x/c"]);
    assert_eq!(scene.after(Task::Undo(None)), hits);
}

#[test]
fn a_trash_in_the_searched_folder_brings_nothing_back() {
    let scene = Scene::new(&["In/a"], &["In/a"]);
    let went = Went {
        from: scene.room.at("In/a"),
        to: scene.room.at("In/bin/a"),
        thrown: true,
    };
    scene.room.write("In/bin/a", "a");
    let found = look(&scene.room, &scene.found, vec![went]);
    assert_eq!(shown(&scene.room, &found), [""; 0]);
}

#[test]
fn files_that_change_names_with_each_other_keep_their_rows() {
    let hits = ["In/a", "In/b"];
    let mut scene = Scene::new(&["In/a", "In/b"], &hits);
    scene.room.write("In/b", "longer than the other");
    let task = rename(&scene.room, &[("In/a", "In/b"), ("In/b", "In/a")]);
    assert_eq!(scene.after(task), ["In/b", "In/a"]);
    assert_eq!(scene.found[1].hit.size, 21);
}

#[test]
fn what_is_gone_leaves_and_what_stays_is_read_again() {
    let mut scene = Scene::new(&["In/a", "In/b", "In/c"], &["In/a", "In/b", "In/c"]);
    fs::remove_file(scene.room.at("In/a")).expect("it goes");
    fs::remove_file(scene.room.at("In/c")).expect("it goes");
    scene.room.write("In/b", "changed");
    scene.room.write("In/c/", "");
    scene.found = look(&scene.room, &scene.found, Vec::new());
    assert_eq!(shown(&scene.room, &scene.found), ["In/b", "In/c"]);
    assert_eq!(scene.found[1].hit.size, 7);
    assert!(scene.found[1].hit.modified > 0);
    assert!(scene.found[2].hit.folder && !scene.found[1].hit.folder);
}

#[test]
fn a_file_is_listed_once_and_only_where_the_search_looked() {
    let scene = Scene::new(&["In/a", "In/x/a"], &["In/a", "In/x/a"]);
    let twice = [&scene.found[..], &scene.found[..1]].concat();
    let found = look(&scene.room, &twice, Vec::new());
    assert_eq!(shown(&scene.room, &found), ["In/a", "In/x/a"]);
}

#[test]
fn a_file_that_goes_into_a_folder_below_leaves_a_search_in_one_folder() {
    let scene = Scene::new(&["In/a", "In/b", "In/x/"], &["In/a", "In/b"]);
    let look = |found: Vec<FoundHit>, went| {
        look_again(LookAgain {
            ticket: 1,
            folder: scene.room.at("In").to_string_lossy().into_owned(),
            here: true,
            found,
            went,
        })
    };
    let went = Went {
        from: scene.room.at("In/a"),
        to: scene.room.at("In/x/a"),
        thrown: false,
    };
    fs::rename(&went.from, &went.to).expect("it goes");
    let found = look(scene.found.clone(), vec![went]);
    assert_eq!(shown(&scene.room, &found), ["In/b"]);
    let found = look(found, Vec::new());
    assert_eq!(shown(&scene.room, &found), ["In/b"], "it stays away");
}

#[test]
fn a_file_that_stays_is_not_lost_when_its_folder_is_written_in_another_way() {
    let scene = Scene::new(&["In/a"], &["In/a"]);
    let found = look_again(LookAgain {
        ticket: 1,
        folder: "/another/name/of/it".into(),
        here: false,
        found: scene.found.clone(),
        went: Vec::new(),
    });
    assert_eq!(shown(&scene.room, &found), ["In/a"]);
}
