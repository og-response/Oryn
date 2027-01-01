use std::time::{Duration, Instant};

use organza::{Ui, point};

use super::Window;
use super::menu::Takes;
use crate::folder::{Place, Travel};
use crate::location::Location;
use crate::menus;

const HOLD: Duration = Duration::from_millis(500);
pub(super) const MOST: usize = 15;

pub(super) struct Hold {
    travel: Travel,
    until: Option<Instant>,
}

impl Window {
    pub(super) fn hold_step(&mut self, ui: &mut Ui, held: Option<Travel>) {
        self.hold = held.map(|travel| Hold {
            travel,
            until: None,
        });
        if self.hold.is_some() {
            ui.request_frame();
        }
    }

    pub(super) fn settle_steps(&mut self, ui: &mut Ui, now: Instant) {
        let Some(hold) = &mut self.hold else {
            return;
        };
        let until = *hold.until.get_or_insert(now + HOLD);
        if now < until {
            return ui.wake_at(until);
        }
        let travel = hold.travel;
        self.hold = None;
        ui.cancel_click();
        self.list_steps(ui, travel);
    }

    pub(super) fn list_steps(&mut self, ui: &mut Ui, travel: Travel) {
        let paths: Vec<&Location> = self.pane.tab().steps(travel).take(MOST).collect();
        if paths.is_empty() {
            return;
        }
        let button = self.parts.header.toolbar.step(travel);
        let at = ui.bounds(button).map_or(point(0., 0.), |button| {
            point(button.x, button.y + button.h + 4.)
        });
        let kit = &self.parts.kit;
        let menu = menus::steps(kit, travel, &names(&paths));
        let paths = paths.into_iter().cloned().collect();
        self.open_menu(ui, at, menu, Takes::Steps(self.right, travel, paths));
    }

    pub(super) fn go_steps(&mut self, travel: Travel, count: usize) {
        let place = self.pane.tab().steps(travel).nth(count).cloned();
        if let Some(path) = place {
            self.ask_for(Place::At(path), travel);
            self.pane.tab_mut().skips = count;
        }
    }
}

fn names(paths: &[&Location]) -> Vec<String> {
    let name = |path: &Location| match (path.tag(), path.here()) {
        (Some(tag), _) => tag.to_string(),
        (_, Some(_)) => path.name(),
        // A name alone could be one of this computer.
        _ => path.to_string(),
    };
    let names: Vec<String> = paths.iter().map(|path| name(path)).collect();
    let is_alone = |at: usize| {
        let mut others = names.iter().zip(paths);
        !others.any(|(name, path)| *name == names[at] && *path != paths[at])
    };
    let full = |(at, path): (usize, &&Location)| match path.above() {
        Some(above) if path.here().is_some() && !is_alone(at) => {
            format!("{} ({})", names[at], above.name())
        }
        _ => names[at].clone(),
    };
    paths.iter().enumerate().map(full).collect()
}
