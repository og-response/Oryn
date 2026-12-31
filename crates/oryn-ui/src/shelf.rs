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
    leaving: HashSet<PathBuf>,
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

    pub fn let_go(&self, files: &[PathBuf]) {
        self.0.borrow_mut().leaving = files.iter().cloned().collect();
    }

    pub fn follow(&self, went: &[Went]) {
        let kept = &mut *self.0.borrow_mut();
        if kept.items.is_empty() {
            return;
        }
        let went = went.iter().filter(|went| !went.thrown);
        let went: HashMap<&Path, &Path> = went
            .map(|went| (went.from.as_path(), went.to.as_path()))
            .collect();
        let leaving = &mut kept.leaving;
        kept.items.retain_mut(|item| {
            let mut above = item.ancestors();
            let Some((from, to)) = above.find_map(|path| Some((path, *went.get(path)?))) else {
                return true;
            };
            if from == item.as_path() && leaving.remove(item) {
                return false;
            }
            let rest = item.strip_prefix(from).unwrap_or(Path::new(""));
            *item = match rest.as_os_str().is_empty() {
                true => to.into(),
                false => to.join(rest),
            };
            true
        });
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
        shelf.let_go(&paths(&["/three", "/b/one"]));
        shelf.follow(&[went("/three", "/to/three", false)]);
        assert_eq!(shelf.items(), paths(&["/b/one", "/b/two", "/four"]));
        shelf.follow(&[went("/b/two", "/b/new", false)]);
        assert_eq!(shelf.items(), paths(&["/b/one", "/b/new", "/four"]));
    }
}
