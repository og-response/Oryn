use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use oryn_words::tr;

use crate::sidebar::{PlaceGroup, PlaceKind, SidebarPlace};
use crate::work::Went;

#[derive(Default)]
struct Kept {
    items: Vec<PathBuf>,
    leaving: HashMap<PathBuf, PathBuf>,
}

#[derive(Clone, Default)]
pub(crate) struct Shelf(Rc<RefCell<Kept>>);

impl Shelf {
    pub fn items(&self) -> Vec<PathBuf> {
        self.0.borrow().items.clone()
    }

    pub fn len(&self) -> usize {
        self.0.borrow().items.len()
    }

    pub fn add(&self, files: Vec<PathBuf>) -> usize {
        let kept = &mut *self.0.borrow_mut();
        let mut known: HashSet<PathBuf> = kept.items.iter().cloned().collect();
        let before = kept.items.len();
        let new = files.into_iter().filter(|file| known.insert(file.clone()));
        kept.items.extend(new);
        kept.items.len() - before
    }

    pub fn remove(&self, file: &Path) {
        self.0.borrow_mut().items.retain(|item| item != file);
    }

    pub fn clear(&self) {
        *self.0.borrow_mut() = Kept::default();
    }

    pub fn let_go(&self, files: &[PathBuf], to: &Path) {
        let leaving = files.iter().map(|file| (file.clone(), to.into()));
        self.0.borrow_mut().leaving.extend(leaving);
    }

    pub fn follow(&self, went: &[Went]) {
        let kept = &mut *self.0.borrow_mut();
        if kept.items.is_empty() {
            return;
        }
        let steps = Steps::of(went);
        let mut known = HashSet::new();
        let Kept { items, leaving } = kept;
        items.retain_mut(|item| {
            let mut next = 0;
            while let Some((at, step)) = steps.after(item, next) {
                let to = leaving.get(item).map(PathBuf::as_path);
                if to.is_some() && to == step.to.parent() {
                    return false;
                }
                let rest = item.strip_prefix(&step.from).unwrap_or(Path::new(""));
                *item = match rest.as_os_str().is_empty() {
                    true => step.to.clone(),
                    false => step.to.join(rest),
                };
                next = at + 1;
            }
            known.insert(item.clone())
        });
        leaving.retain(|file, _| known.contains(file));
    }

    pub fn beside(&self, mut groups: Vec<PlaceGroup>) -> Vec<PlaceGroup> {
        for group in &mut groups {
            (group.places).retain(|place| place.kind != PlaceKind::Shelf);
        }
        let count = self.len();
        if let Some(group) = groups.first_mut().filter(|_| count > 0) {
            let place = SidebarPlace {
                kind: PlaceKind::Shelf,
                label: tr!("Shelf").into(),
                path: String::new(),
                note: count.to_string(),
                room: None,
                pinned: false,
            };
            let special =
                |place: &SidebarPlace| matches!(place.kind, PlaceKind::Home | PlaceKind::Recent);
            let after = group.places.iter().rposition(special);
            group.places.insert(after.map_or(0, |i| i + 1), place);
        }
        groups
    }
}

struct Steps<'a> {
    all: &'a [Went],
    from: HashMap<&'a Path, Vec<usize>>,
}

impl<'a> Steps<'a> {
    fn of(all: &'a [Went]) -> Steps<'a> {
        let mut from: HashMap<&Path, Vec<usize>> = HashMap::new();
        for (at, went) in all.iter().enumerate().filter(|(_, went)| !went.thrown) {
            from.entry(&went.from).or_default().push(at);
        }
        Steps { all, from }
    }

    fn after(&self, file: &Path, next: usize) -> Option<(usize, &'a Went)> {
        let steps = file.ancestors().filter_map(|path| self.from.get(path));
        let later = steps.filter_map(|at| at.get(at.partition_point(|&at| at < next)));
        later.min().map(|&at| (at, &self.all[at]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    fn went(from: &str, to: &str, thrown: bool) -> Went {
        Went {
            from: from.into(),
            to: to.into(),
            thrown,
        }
    }

    #[test]
    fn a_file_is_kept_once_and_in_the_order_it_came() {
        let shelf = Shelf::default();
        assert_eq!(shelf.add(paths(&["/b", "/a", "/b"])), 2);
        assert_eq!(shelf.add(paths(&["/a", "/c"])), 1);
        assert_eq!(shelf.items(), paths(&["/b", "/a", "/c"]));
        shelf.remove(Path::new("/a"));
        assert_eq!(shelf.items(), paths(&["/b", "/c"]));
        shelf.clear();
        assert_eq!(shelf.len(), 0);
    }

    #[test]
    fn files_are_followed_and_those_that_leave_go() {
        let shelf = Shelf::default();
        shelf.follow(&[went("/a", "/b", false)]);
        shelf.add(paths(&["/a/one", "/a/two", "/three", "/four"]));
        shelf.follow(&[went("/a", "/b", false), went("/four", "/trash/four", true)]);
        assert_eq!(
            shelf.items(),
            paths(&["/b/one", "/b/two", "/three", "/four"])
        );
        shelf.let_go(&paths(&["/three", "/b/one"]), Path::new("/to"));
        shelf.follow(&[went("/three", "/to/three", false)]);
        assert_eq!(shelf.items(), paths(&["/b/one", "/b/two", "/four"]));
        shelf.follow(&[went("/b/two", "/b/new", false)]);
        assert_eq!(shelf.items(), paths(&["/b/one", "/b/new", "/four"]));
    }

    #[test]
    fn names_that_are_swapped_are_followed_step_by_step() {
        let shelf = Shelf::default();
        shelf.add(paths(&["/a", "/b"]));
        shelf.follow(&[
            went("/a", "/part", false),
            went("/b", "/a", false),
            went("/part", "/b", false),
        ]);
        assert_eq!(shelf.items(), paths(&["/b", "/a"]));
    }

    #[test]
    fn a_file_that_was_skipped_is_followed_when_it_gets_another_name() {
        let shelf = Shelf::default();
        shelf.add(paths(&["/from/a"]));
        shelf.let_go(&paths(&["/from/a"]), Path::new("/to"));
        shelf.follow(&[]);
        shelf.follow(&[went("/from/a", "/from/b", false)]);
        assert_eq!(shelf.items(), paths(&["/from/b"]));
    }

    #[test]
    fn what_leaves_with_its_folder_goes_too() {
        let shelf = Shelf::default();
        let both = paths(&["/from/folder", "/from/folder/file"]);
        shelf.add(both.clone());
        shelf.let_go(&both, Path::new("/to"));
        shelf.follow(&[went("/from/folder", "/to/folder", false)]);
        assert_eq!(shelf.len(), 0);
    }

    #[test]
    fn a_file_that_takes_the_place_of_another_is_there_once() {
        let shelf = Shelf::default();
        shelf.add(paths(&["/from/a", "/to/a"]));
        shelf.follow(&[
            went("/to/a", "/trash/a", true),
            went("/from/a", "/to/a", false),
        ]);
        assert_eq!(shelf.items(), paths(&["/to/a"]));
    }
}
