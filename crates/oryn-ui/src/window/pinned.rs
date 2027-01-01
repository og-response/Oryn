use organza::{Point, Ui};
use oryn_words::{tr, translated};

use super::Window;
use super::menu::Takes;
use super::pane::Pane;
use crate::folder::{Place, Tab};
use crate::location::Location;
use crate::menus;
use crate::tab_act::TabAct;
use crate::work::{ON_SERVER, Work};

impl Window {
    pub fn open_pins(&mut self, ui: &mut Ui, pins: [Vec<String>; 2]) {
        let [left, right] = pins;
        let (mine, others) = match self.right {
            true => (right, left),
            false => (left, right),
        };
        self.pane.bring_pins(mine);
        match &mut self.other {
            Some(other) => other.bring_pins(others),
            None => self.pins_aside = others,
        }
        self.show_tabs(ui);
    }

    pub(super) fn pins(&self) -> [Vec<String>; 2] {
        let mine = self.pane.pins();
        let others = match &self.other {
            Some(other) => other.pins(),
            None => self.pins_aside.clone(),
        };
        match self.right {
            true => [others, mine],
            false => [mine, others],
        }
    }

    pub(super) fn can_on_tab(&self, index: Option<usize>, act: TabAct) -> bool {
        let pane = &self.pane;
        let index = index.unwrap_or(pane.current);
        let Some(tab) = pane.tabs.get(index) else {
            return false;
        };
        match act {
            TabAct::Pin => tab.pin.is_none() && tab.open.takes_files(),
            TabAct::Unpin => tab.pin.is_some(),
            TabAct::GoHome => (tab.pin.as_ref()).is_some_and(|home| {
                tab.path().is_some_and(|path| path.here() != Some(home)) || tab.leaves()
            }),
            TabAct::CloseOthers | TabAct::CloseRight => {
                (0..pane.tabs.len()).any(|other| pane.goes(other, index, act))
            }
        }
    }

    pub(super) fn act_on_tab(&mut self, ui: &mut Ui, index: Option<usize>, act: TabAct) {
        if !self.can_on_tab(index, act) {
            let tab = self.pane.tabs.get(index.unwrap_or(self.pane.current));
            if act == TabAct::Pin && tab.is_some_and(|tab| tab.open.is_far()) {
                self.say(ui, translated(ON_SERVER));
            }
            return;
        }
        let index = index.unwrap_or(self.pane.current);
        match act {
            TabAct::Pin | TabAct::Unpin => {
                self.hold_tab(ui);
                self.pane.turn_pin(index);
                self.show_tabs(ui);
                if ui.focused().is_none() {
                    self.pane.files.focus(ui);
                }
                self.jobs.ask(Work::KeepPins(self.pins()));
            }
            TabAct::GoHome => {
                self.bring_to_front(ui, index);
                if let Some(home) = self.pane.tab().pin.clone() {
                    self.go_to(ui, Place::At(home.into()));
                }
            }
            TabAct::CloseOthers | TabAct::CloseRight => {
                self.hold_tab(ui);
                self.pane.leave_tab(ui);
                if self.pane.goes(self.pane.current, index, act) {
                    self.pane.current = index;
                }
                let mut gone: Vec<usize> = (0..self.pane.tabs.len()).collect();
                gone.retain(|&other| self.pane.goes(other, index, act));
                for other in gone.into_iter().rev() {
                    self.pane.remove_tab(other);
                }
                self.show_tab(ui);
            }
        }
    }

    pub(super) fn open_tab_menu(&mut self, ui: &mut Ui, index: usize, at: Point) {
        let on = (index != self.pane.current).then_some(index);
        let acts = TabAct::ALL.map(|act| (act, self.can_on_tab(on, act)));
        let closes = self.pane.tabs.len() > 1 && !self.pane.is_pinned(index);
        let reopens = !self.pane.closed.is_empty();
        let kit = &self.parts.kit;
        let menu = menus::tab(kit, on, &acts, closes, reopens);
        self.open_menu(ui, at, menu, Takes::Tab(index, self.tab_now(index)));
    }

    pub(super) fn tell_pinned(&mut self, ui: &mut Ui) {
        self.jobs
            .tell(tr!("This tab is pinned. Unpin it to close it.").into());
        self.show_status(ui);
    }
}

impl Pane {
    pub fn is_pinned(&self, index: usize) -> bool {
        self.tabs[index].pin.is_some()
    }

    pub fn pinned(&self) -> usize {
        let pinned = self.tabs.iter().take_while(|tab| tab.pin.is_some());
        pinned.count()
    }

    fn pins(&self) -> Vec<String> {
        self.tabs.iter().filter_map(|tab| tab.pin.clone()).collect()
    }

    fn goes(&self, other: usize, kept: usize, act: TabAct) -> bool {
        let far = match act {
            TabAct::CloseRight => other > kept,
            _ => other != kept,
        };
        far && !self.is_pinned(other)
    }

    fn move_tab(&mut self, from: usize, to: usize) {
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.current = match self.current {
            current if current == from => to,
            current if from < current && current <= to => current - 1,
            current if to <= current && current < from => current + 1,
            current => current,
        };
    }

    fn turn_pin(&mut self, index: usize) {
        let pinned = self.pinned();
        let tab = &mut self.tabs[index];
        if tab.pin.take().is_some() {
            return self.move_tab(index, pinned - 1);
        }
        tab.pin = tab.open.path().here().map(String::from);
        if tab.pin.is_some() {
            self.move_tab(index, pinned);
        }
    }

    pub fn bring_pins(&mut self, homes: Vec<String>) {
        for home in homes {
            let to = self.pinned();
            let open = &self.tabs[self.current];
            if open.pin.is_none() && open.path().and_then(Location::here) == Some(&home) {
                self.tabs[self.current].pin = Some(home);
                self.move_tab(self.current, to);
            } else {
                self.tabs.insert(to, Tab::asleep(home));
                self.current += usize::from(to <= self.current);
            }
        }
    }
}
