use std::rc::Rc;

use organza::Ui;

use super::Window;
use super::pane::Pane;
use crate::folder::Open;
use crate::git::GitState;

impl Window {
    pub fn set_git(&mut self, ui: &mut Ui, folder: &str, state: Option<GitState>) {
        let state = state.map(Rc::new);
        let mut changed = false;
        for pane in self.panes_mut() {
            changed |= pane.set_git(folder, state.as_ref());
        }
        if changed {
            for pane in self.panes().filter(|pane| pane.shown) {
                pane.show_tags(ui, &self.tags);
            }
            self.show_status(ui);
        }
    }
}

impl Pane {
    fn set_git(&mut self, folder: &str, state: Option<&Rc<GitState>>) -> bool {
        let tabs = self.tabs.iter_mut().map(|tab| &mut tab.open);
        let mut changed = false;
        for open in tabs.chain(self.columns.opens_mut()) {
            changed |= set(open, folder, state);
        }
        changed
    }
}

fn set(open: &mut Open, folder: &str, state: Option<&Rc<GitState>>) -> bool {
    let is_it = open.is_folder() && open.path().here() == Some(folder);
    if !is_it || open.git.as_ref() == state {
        return false;
    }
    open.git = state.cloned();
    true
}
