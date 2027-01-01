use std::time::{Duration, Instant};

use organza::{NodeId, Ui};

use super::pane::Pane;
use super::{Lists, Window, entered, has_picture, selected_folder};
use crate::details;
use crate::files::Files;
use crate::folder::{Crumb, Folder, Open, Place};
use crate::location::Location;
use crate::message::Step;
use crate::pictures::Pictures;
use crate::tags::Tags;
use crate::tiles::{COLUMN, Tiles};
use crate::view::{FileView, Mode};

const BETWEEN_LISTS: Duration = Duration::from_millis(100);
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

struct Column {
    place: Place,
    label: String,
    open: Open,
    tiles: Tiles,
    asked: Option<u32>,
    stale: bool,
    leads_to: Option<Location>,
}

impl Column {
    fn path(&self) -> Location {
        self.place.location()
    }

    fn is_ready(&self) -> bool {
        self.open.is_here() && self.open.gone.is_none()
    }

    fn wants_list(&self) -> bool {
        self.asked.is_none() && (self.stale || !self.open.is_here())
    }

    fn ask(&mut self, lists: &mut Lists) {
        self.stale = false;
        self.asked = Some(lists.ask_beside(self.place.clone(), self.open.is_here()));
    }

    fn take(&mut self, folder: Result<Folder, String>, view: &FileView) {
        self.asked = None;
        if self.is_ready() {
            self.open.refresh(folder);
            return;
        }
        self.open = match folder {
            Ok(folder) => Open::new(folder, view.arrangement()),
            Err(why) => {
                let (label, path) = (self.label.clone(), self.path());
                Open::unread(Crumb { label, path }, why)
            }
        };
        self.leads_to = None;
    }

    fn show(&mut self, ui: &mut Ui, files: &Files) {
        self.tiles.refill(ui, &self.open);
        files.name_tiles(ui, &self.tiles, &self.label);
    }

    fn lead_to(&mut self, ui: &mut Ui, below: &Location) {
        if !self.open.is_here() || self.leads_to.as_ref() == Some(below) {
            return;
        }
        self.leads_to = Some(below.clone());
        let name = self.open.path().toward(below);
        let index = name.and_then(|name| self.open.rest_on(&name));
        if let Some(index) = index {
            self.tiles.reveal(ui, index);
        }
        self.tiles.mark(ui, &self.open);
    }
}

#[derive(Default)]
pub(super) struct Columns {
    before: Vec<Column>,
    after: Option<Column>,
    left: Option<(Open, bool)>,
    last_list: Option<Instant>,
    pressed: bool,
    pub follow: bool,
    still_until: Option<Instant>,
    in_reach: Option<(usize, f32, f32)>,
    tells: bool,
    told: bool,
    picture: Pictures,
}

impl Columns {
    fn iter(&self) -> impl Iterator<Item = &Column> {
        self.before.iter().chain(&self.after)
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut Column> {
        self.before.iter_mut().chain(&mut self.after)
    }

    pub fn opens_mut(&mut self) -> impl Iterator<Item = &mut Open> {
        let left = self.left.iter_mut().map(|(open, _)| open);
        let columns = self.before.iter_mut().chain(&mut self.after);
        columns.map(|column| &mut column.open).chain(left)
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        let here = self.iter().filter(|column| column.open.is_here());
        here.filter_map(|column| column.open.path().here())
    }

    pub fn changed(&mut self, path: &Location) {
        for column in self.iter_mut() {
            column.stale |= column.open.path().is_same(path);
        }
    }

    pub fn waits_for(&self, ticket: u32) -> bool {
        self.iter().any(|column| column.asked == Some(ticket))
    }

    pub fn leave(&mut self, mut left: Option<(Open, bool)>) {
        if let Some((open, _)) = &mut left {
            open.sizes.pause();
        }
        self.left = left;
    }

    pub fn press(&mut self) {
        self.pressed = true;
        self.follow = false;
    }

    pub fn go_on(&mut self) {
        (self.pressed, self.still_until) = (false, None);
    }

    pub fn tell_again(&mut self) {
        self.told = false;
    }

    pub fn picture(&mut self) -> &mut Pictures {
        &mut self.picture
    }

    pub fn clear(&mut self, ui: &mut Ui) {
        for column in self.before.drain(..).chain(self.after.take()) {
            column.tiles.remove(ui);
        }
        self.picture.clear(ui);
        (self.in_reach, self.told, self.left) = (None, false, None);
    }
}

impl Pane {
    pub fn in_columns(&self) -> bool {
        let open = self.open();
        self.view.mode == Mode::Columns && open.is_here() && open.is_folder() && !open.is_far()
    }

    pub fn tell_facts(&mut self, tells: bool) {
        self.columns.tells = tells;
        self.columns.told = false;
    }

    pub fn has_list(&self, list: NodeId) -> bool {
        self.shelf(list).is_some()
    }

    pub fn shelf(&self, list: NodeId) -> Option<(&Open, &Tiles)> {
        let own = (self.open(), &self.files.tiles);
        let columns = self.columns.iter().map(|c| (&c.open, &c.tiles));
        let mut all = std::iter::once(own).chain(columns);
        all.find(|(_, tiles)| tiles.list() == list)
    }

    pub fn column_at(&self, path: &Location) -> Option<NodeId> {
        let mut columns = self.columns.iter().filter(|column| column.is_ready());
        let column = columns.find(|column| column.open.path().is_same(path));
        column.map(|column| column.tiles.list())
    }

    pub fn has_column(&self, list: NodeId) -> bool {
        self.columns.iter().any(|c| c.tiles.list() == list)
    }

    pub fn enter_column(&mut self, ui: &mut Ui, list: NodeId) -> bool {
        let is_it = |column: &Column| column.is_ready() && column.tiles.list() == list;
        if let Some(column) = self.columns.after.take_if(|column| is_it(column)) {
            let mut old = self.shift(ui, column);
            old.open.rest();
            old.show(ui, &self.files);
            self.columns.before.push(old);
            return true;
        }
        let Some(index) = self.columns.before.iter().position(is_it) else {
            return false;
        };
        let mut below = self.columns.before.split_off(index).into_iter();
        let Some(column) = below.next() else {
            return false;
        };
        let after = self.columns.after.take();
        let old = self.shift(ui, column);
        let mut below = below.chain([old]).chain(after);
        let next = below.next();
        below.for_each(|column| column.tiles.remove(ui));
        if let Some(mut next) = next {
            let above = self.open().path();
            let path = next.path();
            next.place = match above.toward(&path) {
                Some(name) => Place::Inside {
                    parent: above.clone(),
                    name,
                },
                None => Place::At(path),
            };
            next.leads_to = None;
            next.open.rest();
            next.show(ui, &self.files);
            self.columns.after = Some(next);
        }
        true
    }

    fn shift(&mut self, ui: &mut Ui, column: Column) -> Column {
        let offset = self.files.tiles.offset(ui);
        let stale = column.stale || column.asked.is_some();
        let (mut open, stale) = self.tab_mut().shift(column.open, stale, offset);
        open.sizes.pause();
        let tiles = self.files.trade(ui, column.tiles);
        self.columns.picture.clear(ui);
        self.columns.told = false;
        self.name(ui);
        Column {
            label: open.label().into(),
            place: Place::At(open.path().clone()),
            open,
            tiles,
            asked: None,
            stale,
            leads_to: None,
        }
    }

    pub fn arrange_columns(&mut self, ui: &mut Ui) {
        let on = self.in_columns();
        if !on && self.columns.iter().next().is_none() {
            self.columns.left = None;
            return;
        }
        let Pane {
            tabs,
            current,
            files,
            view,
            columns,
            ..
        } = self;
        let open = &tabs[*current].open;
        let above = match open.trail.split_last() {
            Some((_, above)) if on => above,
            _ => &[],
        };
        let is_same = |(column, crumb): &(&Column, &Crumb)| column.path() == crumb.path;
        let same = columns.before.iter().zip(above).take_while(is_same).count();
        for column in columns.before.drain(same..) {
            column.tiles.remove(ui);
        }
        let mut left = columns.left.take();
        let mut add = |ui: &mut Ui, index, label: &str, place: Place| {
            let is_it = |(left, _): &mut (Open, bool)| {
                left.is_folder() && left.gone.is_none() && left.path().is_same(&place.location())
            };
            let (open, stale) = left.take_if(is_it).unwrap_or_default();
            let mut column = Column {
                place: place.clone(),
                label: label.into(),
                open,
                tiles: files.add_column(ui, index, view),
                asked: None,
                stale,
                leads_to: None,
            };
            column.open.rest();
            column.show(ui, files);
            column
        };
        for (index, crumb) in above.iter().enumerate().skip(same) {
            let column = add(ui, index, &crumb.label, Place::At(crumb.path.clone()));
            columns.before.push(column);
        }
        let chosen = selected_folder(open).filter(|_| on);
        if columns.after.as_ref().map(|column| &column.place) != chosen.as_ref() {
            if let Some(column) = columns.after.take() {
                column.tiles.remove(ui);
            }
            columns.after = chosen.map(|place| {
                let entry = open.selection.single().unwrap_or_default();
                let name = open.entries.get(entry as usize).name;
                add(ui, above.len() + 1, name, place)
            });
        }
        for column in columns.iter_mut() {
            if column.open.arrange(view.arrangement()) {
                column.show(ui, files);
            }
        }
        let below = above.iter().skip(1).map(|crumb| &crumb.path);
        let below = below.chain([open.path()]);
        for (column, below) in columns.before.iter_mut().zip(below) {
            column.lead_to(ui, below);
        }
    }

    pub fn list_columns(&mut self, ui: &mut Ui, lists: &mut Lists, now: Instant) {
        let range = self.columns_in_view(ui);
        let columns = &mut self.columns;
        let before = columns.before.iter_mut().enumerate();
        let seen = before.filter(|(index, _)| range.contains(index));
        for (_, column) in seen.filter(|(_, column)| column.wants_list()) {
            column.ask(lists);
        }
        if let Some(column) = columns.after.as_mut().filter(|c| c.wants_list()) {
            let next = columns.last_list.map(|last| last + BETWEEN_LISTS);
            let next = next.filter(|_| !column.open.is_here());
            if let Some(next) = next.filter(|&next| next > now) {
                return ui.wake_at(next);
            }
            columns.last_list = Some(now);
            column.ask(lists);
        }
    }

    fn columns_in_view(&self, ui: &Ui) -> std::ops::Range<usize> {
        let Some(strip) = self.files.strip(ui) else {
            return 0..0;
        };
        let first = strip.offset.x / COLUMN;
        let end = (strip.offset.x + strip.view.w) / COLUMN;
        first as usize..end.ceil() as usize
    }

    pub fn column_listed(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        let mut columns = self.columns.iter_mut();
        if let Some(column) = columns.find(|column| column.asked == Some(ticket)) {
            column.take(folder, &self.view);
            column.show(ui, &self.files);
        }
    }

    pub fn settle_columns(&mut self, ui: &mut Ui, tags: &Tags, now: Instant) {
        self.arrange_columns(ui);
        self.show_facts(ui);
        self.reach_columns(ui, now);
        let range = self.columns_in_view(ui);
        let no_pictures = Pictures::default();
        for (index, column) in self.columns.before.iter_mut().enumerate() {
            if range.contains(&index) {
                (column.tiles).settle(ui, &column.open, &self.view, &no_pictures, tags);
            }
        }
        if let Some(column) = &mut self.columns.after {
            (column.tiles).settle(ui, &column.open, &self.view, &no_pictures, tags);
        }
    }

    fn told_entry(&self) -> Option<u32> {
        let alone = self.in_columns() && self.columns.tells && self.columns.after.is_none();
        self.open().selection.single().filter(|_| alone)
    }

    fn show_facts(&mut self, ui: &mut Ui) {
        if std::mem::replace(&mut self.columns.told, true) {
            return;
        }
        let entry = self.told_entry();
        let open = &self.tabs[self.current].open;
        let picture = entry.filter(|&entry| has_picture(open, entry));
        self.columns.picture.want(ui, picture);
        self.files.facts.show(ui, entry.is_some());
        if entry.is_some() {
            self.files.facts.select(ui, open, &self.columns.picture);
        }
    }

    fn reach_columns(&mut self, ui: &mut Ui, now: Instant) {
        if !self.in_columns() {
            self.columns.in_reach = None;
            return;
        }
        ui.layout();
        let Some(strip) = self.files.strip(ui) else {
            return;
        };
        let count = self.columns.before.len();
        let start = count as f32 * COLUMN;
        let beside = match self.columns.after {
            Some(_) => COLUMN,
            None if self.told_entry().is_some() => details::WIDTH,
            None => 0.,
        };
        let end = start + COLUMN + beside;
        let reach = Some((count, end, strip.view.w));
        if self.columns.in_reach == reach {
            return;
        }
        if std::mem::take(&mut self.columns.pressed) {
            self.columns.still_until = Some(now + DOUBLE_CLICK);
        }
        if let Some(until) = self.columns.still_until.filter(|&until| until > now) {
            return ui.wake_at(until);
        }
        if ui.dragged().is_some() && !self.columns.follow {
            return;
        }
        self.columns.in_reach = reach;
        let last = end - strip.view.w;
        let offset = strip.offset.x.max(last).min(start.max(last));
        self.files.scroll_strip(ui, offset);
    }

    pub fn show_tags(&self, ui: &mut Ui, tags: &Tags) {
        self.files.tiles.show_tags(ui, self.open(), tags);
        for column in self.columns.iter() {
            column.tiles.show_tags(ui, &column.open, tags);
        }
    }

    pub fn name(&self, ui: &mut Ui) {
        self.files.name(ui, self.open().label());
        for column in self.columns.iter() {
            self.files.name_tiles(ui, &column.tiles, &column.label);
        }
    }

    pub fn restyle_columns(&mut self, ui: &mut Ui) {
        for column in self.columns.iter_mut() {
            column.tiles.restyle(ui, &self.view);
        }
    }
}

impl Window {
    pub(super) fn enter_column(&mut self, ui: &mut Ui, list: NodeId) -> bool {
        if !self.pane.enter_column(ui, list) {
            return false;
        }
        self.close_quick(ui);
        self.parts.keyboard.set(Some(self.pane.files.list()));
        self.tabs_moved = true;
        self.show_around(ui);
        self.show_path(ui);
        if self.typed.is_none() {
            self.pane.files.focus(ui);
        }
        self.show_selection(ui);
        self.list_again();
        let open = self.pane.open();
        let path = open.path().here().map(String::from);
        if let Some(path) = path.filter(|_| open.is_folder() && open.archive.is_none()) {
            self.lists.entered.push_back(path);
        }
        true
    }

    pub(super) fn enter_shown(&mut self, ui: &mut Ui, path: &Location) -> bool {
        let entered = self.step_to(ui, path);
        if entered {
            self.pane.tab_mut().went_stale();
            self.list_again();
        }
        entered
    }

    fn step_to(&mut self, ui: &mut Ui, path: &Location) -> bool {
        let list = self.pane.column_at(path);
        list.is_some_and(|list| self.enter_column(ui, list))
    }

    pub(super) fn step_aside(&mut self, ui: &mut Ui, step: Step) {
        let open = self.pane.open();
        let goes_in = step == Step::Right;
        let place = if goes_in {
            let single = open.selection.single();
            single.and_then(|entry| entered(open, entry))
        } else {
            let above = open.trail.iter().rev().nth(1);
            above.map(|crumb| Place::At(crumb.path.clone()))
        };
        let Some(place) = place else {
            return;
        };
        if !self.step_to(ui, &place.location()) {
            self.go_to(ui, place);
        } else if goes_in {
            self.step(ui, Step::First, false);
        }
    }

    pub(super) fn follow_focus(&mut self, ui: &mut Ui) {
        if let Some(focused) = ui.focused().filter(|&node| self.pane.has_column(node)) {
            self.enter_column(ui, focused);
        }
    }
}
