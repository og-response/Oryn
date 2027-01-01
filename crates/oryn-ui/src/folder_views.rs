use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use organza_files::Sort;

use crate::view::{FileView, Mode, RowHeight};
use crate::work::{Steps, Went};

const LIMIT: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub mode: Mode,
    pub sort: Sort,
    pub row: RowHeight,
    pub icon: f32,
}

impl Look {
    pub fn of(view: &FileView) -> Look {
        let &FileView {
            mode,
            sort,
            row,
            icon,
            ..
        } = view;
        Look {
            mode,
            sort,
            row,
            icon,
        }
    }

    pub fn on(self, view: FileView) -> FileView {
        FileView {
            mode: self.mode,
            sort: self.sort,
            row: self.row,
            icon: self.icon,
            ..view
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderViews(Rc<RefCell<Vec<(PathBuf, Look)>>>);

impl FolderViews {
    pub fn new(mut all: Vec<(PathBuf, Look)>) -> FolderViews {
        all.drain(..all.len().saturating_sub(LIMIT));
        FolderViews(Rc::new(RefCell::new(all)))
    }

    pub fn all(&self) -> Vec<(PathBuf, Look)> {
        self.0.borrow().clone()
    }

    pub(crate) fn of(&self, folder: &str) -> Option<Look> {
        let all = self.0.borrow();
        let own = all.iter().find(|(path, _)| path == Path::new(folder));
        own.map(|(_, look)| *look)
    }

    pub(crate) fn set(&self, folder: &str, look: Look) {
        self.forget(folder);
        let all = &mut *self.0.borrow_mut();
        all.push((folder.into(), look));
        all.drain(..all.len().saturating_sub(LIMIT));
    }

    pub(crate) fn forget(&self, folder: &str) {
        let all = &mut *self.0.borrow_mut();
        all.retain(|(path, _)| path != Path::new(folder));
    }

    pub(crate) fn follow(&self, went: &[Went]) {
        let all = &mut *self.0.borrow_mut();
        if all.is_empty() {
            return;
        }
        let steps = Steps::of(went);
        for (path, _) in all {
            let mut next = 0;
            while let Some((at, step)) = steps.after(path, next) {
                *path = step.carry(path);
                next = at + 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(icon: f32) -> Look {
        Look::of(&FileView {
            icon,
            ..FileView::default()
        })
    }

    #[test]
    fn a_folder_has_one_look_until_it_is_forgotten() {
        let views = FolderViews::default();
        views.set("/Фото", look(80.));
        views.set("/b", look(90.));
        views.set("/Фото", look(100.));
        assert_eq!(views.of("/Фото"), Some(look(100.)));
        assert_eq!(views.all().len(), 2);
        views.forget("/Фото");
        assert_eq!(views.of("/Фото"), None);
    }

    #[test]
    fn the_oldest_go_when_there_are_too_many() {
        let views = FolderViews::default();
        (0..=LIMIT).for_each(|i| views.set(&format!("/{i}"), look(80.)));
        assert_eq!(views.all().len(), LIMIT);
        assert!(views.of("/0").is_none() && views.of("/1").is_some());
    }

    #[test]
    fn a_folder_that_gets_another_name_keeps_its_look() {
        let went = [Went {
            from: "/a".into(),
            to: "/b".into(),
            thrown: false,
        }];
        let views = FolderViews::default();
        views.follow(&went);
        views.set("/a/inner", look(80.));
        views.follow(&went);
        assert_eq!(views.of("/b/inner"), Some(look(80.)));
    }
}
