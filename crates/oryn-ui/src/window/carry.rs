use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use organza::{NodeId, Point, PointerButton, PressEvent, Rect, Ui};
use oryn_words::{tr, translated};

use super::jobs::{IN_ARCHIVE, can_change};
use super::pane::Pick;
use super::{Window, folder_at};
use crate::carry::{Goal, Hold};
use crate::folder::Place;
use crate::location::Location;
use crate::spring::Hover;
use crate::view::Mode;
use crate::work::{ON_SERVER, Work};

#[derive(Default)]
pub(super) struct Carry {
    hold: Option<Hold>,
    waits: Option<Pick>,
    clicked: bool,
    at: Point,
    over: Option<Goal>,
    hover: Hover,
    shown: bool,
}

struct Taker {
    node: NodeId,
    place: Place,
    label: String,
}

const LOOK_AGAIN: Duration = Duration::from_millis(50);

impl Window {
    pub(super) fn grab(&mut self) {
        (self.carry.hold, self.carry.waits) = (None, None);
    }

    pub(super) fn press_tile(&mut self, ui: &mut Ui, index: usize, press: PressEvent, held: bool) {
        debug_assert_eq!(press.button, PointerButton::Primary);
        let open = self.pane.open();
        let Some(&entry) = open.order.get(index) else {
            return;
        };
        let keys = press.modifiers;
        let pick = match (keys.shift, keys.command) {
            (true, keep) => Pick::Range { keep },
            (false, true) => Pick::Toggle,
            (false, false) => Pick::Only,
        };
        let plain = pick == Pick::Only;
        let twice = plain && self.carry.clicked && press.count > 1;
        self.carry.clicked = plain && !twice;
        let among = open.selection.contains(entry);
        let waits = held && !twice && (!plain || among && open.selection.count() > 1);
        let files = if among && !twice {
            open.files(open.chosen())
        } else {
            open.files(std::iter::once(entry))
        };
        self.carry.hold = Some(Hold {
            files,
            list: self.pane.files.list(),
            pressed: open.place_of(entry),
            among,
            packed: open.archive.is_some(),
        });
        self.carry.waits = waits.then_some(pick);
        self.pane.columns.press();
        if !waits {
            self.pick(ui, index, pick);
        }
        if twice {
            self.open_selected(ui);
        }
    }

    pub(super) fn release(&mut self, ui: &mut Ui) {
        if let Some(pick) = self.carry.waits.take() {
            self.pick_pressed(ui, pick);
        }
    }

    fn pick_pressed(&mut self, ui: &mut Ui, pick: Pick) {
        let (open, list) = (self.pane.open(), self.pane.files.list());
        let hold = self.carry.hold.as_ref();
        let hold = hold.filter(|hold| hold.list == list);
        let entry = hold.and_then(|hold| open.find(&hold.pressed));
        if let Some(index) = entry.and_then(|entry| open.index_of(entry)) {
            self.pick(ui, index, pick);
        }
    }

    pub(super) fn carry(&mut self, ui: &mut Ui, at: Point) {
        self.carry.at = at;
        self.carry.clicked = false;
        let waited = self.carry.waits.take().is_some();
        if waited && self.carry.hold.as_ref().is_some_and(|hold| !hold.among) {
            self.pick_pressed(ui, Pick::Only);
        }
    }

    /// Whether the goal is a folder on a server, which takes no files so far.
    fn is_far(&self, goal: &Goal) -> bool {
        match goal {
            Goal::Folder { path, .. } => path.here().is_none(),
            Goal::Files { list, .. } => {
                let mut panes = self.panes().filter(|pane| pane.files.list() == *list);
                panes.any(|pane| pane.open().is_far())
            }
        }
    }

    pub(super) fn carry_out(&mut self, ui: &mut Ui) {
        let Some(hold) = &self.carry.hold else {
            return;
        };
        if hold.packed {
            self.jobs.tell(translated(IN_ARCHIVE).into());
            return self.show_status(ui);
        }
        let Some(files) = hold.files.paths() else {
            self.jobs.tell(translated(ON_SERVER).into());
            return self.show_status(ui);
        };
        ui.drag_files_out(files);
    }

    pub(super) fn carry_over(&mut self, goal: Option<Goal>) {
        self.carry.over = goal;
    }

    pub(super) fn put_down(&mut self, ui: &mut Ui, goal: &Goal, moves: bool) {
        let hold = self.carry.hold.as_ref();
        if hold.is_some_and(|hold| hold.is_far() || self.is_far(goal)) {
            self.carry.hold = None;
            self.jobs.tell(translated(ON_SERVER).into());
            return self.show_status(ui);
        }
        let taker = self.taker(goal, true);
        if let (Some(to), Some(hold)) = (taker, self.carry.hold.take())
            && let Some(files) = hold.files.paths()
        {
            let moves = moves && !hold.packed;
            self.jobs.ask(Work::Put {
                files,
                to: to.place,
                moves,
            });
        }
    }

    pub(super) fn take_in(&mut self, ui: &mut Ui, goal: &Goal, files: Vec<PathBuf>) {
        match self.taker(goal, false) {
            Some(to) => self.jobs.ask(Work::Put {
                files,
                to: to.place,
                moves: false,
            }),
            None => {
                let why = match self.is_far(goal) {
                    true => translated(ON_SERVER),
                    false => tr!("Files cannot be put here"),
                };
                self.jobs.tell(why.into());
                self.show_status(ui);
            }
        }
    }

    fn is_packed(&self, location: &Location) -> bool {
        let Some(path) = location.here() else {
            return false;
        };
        let archives = self.panes().filter_map(|pane| pane.open().archive.as_ref());
        let mut archives = archives.map(Path::new);
        archives.any(|archive| Path::new(path).starts_with(archive))
    }

    fn taker(&self, goal: &Goal, own: bool) -> Option<Taker> {
        if self.is_far(goal) {
            return None;
        }
        let taker = match goal {
            Goal::Folder { path, .. } if path.tag().is_some() || self.is_packed(path) => {
                return None;
            }
            Goal::Folder {
                control,
                label,
                path,
            } => Taker {
                node: *control,
                place: Place::At(path.clone()),
                label: label.clone(),
            },
            Goal::Files { list, tile } => {
                let mut panes = self.panes().filter(|pane| pane.shown);
                let pane = panes.find(|pane| pane.has_list(*list))?;
                let (open, tiles) = pane.shelf(*list)?;
                if open.archive.is_some() {
                    return None;
                }
                let on = tile.and_then(|tile| {
                    let index = tiles.tile_at(Some(tile), Point::default())?;
                    let entry = *open.order.get(index)?;
                    let label = open.entries.get(entry as usize).name.into();
                    let place = folder_at(open, entry)?;
                    Some(Taker {
                        node: tile,
                        place,
                        label,
                    })
                });
                match on {
                    Some(folder) => folder,
                    None if !can_change(open) => return None,
                    None => Taker {
                        node: match tiles.layout() {
                            Mode::Columns => tiles.root(),
                            Mode::List | Mode::Grid => pane.files.root(),
                        },
                        place: Place::At(open.path().clone()),
                        label: open.label().into(),
                    },
                }
            }
        };
        let hold = self.carry.hold.as_ref();
        let to = taker.place.location();
        let stays = |hold: &Hold| hold.is_far() || hold.stays_in(&to);
        let stays = own && hold.is_none_or(stays);
        (!stays).then_some(taker)
    }

    fn spring_open(&mut self, ui: &mut Ui, own: bool, now: Instant) {
        let goal = self.carry.over.as_ref();
        let opens = goal.and_then(|goal| self.opens_at(ui, goal, own));
        let path = opens.as_ref().map(|(_, place)| place.location());
        let due = self.carry.hover.is_due(path, self.settings.spring, now);
        if let Some(next) = self.carry.hover.next() {
            ui.wake_at(next);
        }
        let Some((list, place)) = opens.filter(|_| due) else {
            return;
        };
        if self.activate(ui, list) {
            self.pane.columns.follow = true;
            self.go_to(ui, place);
        }
    }

    fn opens_at(&self, ui: &Ui, goal: &Goal, own: bool) -> Option<(NodeId, Place)> {
        let folder = self.taker(goal, false)?;
        let path = folder.place.location();
        let hold = self.carry.hold.as_ref();
        if folder.node != goal.node() || own && hold.is_none_or(|h| h.has(&path)) {
            return None;
        }
        let mut panes = self.panes().filter(|pane| pane.shown);
        let list = match goal {
            Goal::Files { list, .. } => *list,
            Goal::Folder { control, .. } => {
                let pane = panes.find(|pane| pane.files.holds(ui, *control));
                pane.unwrap_or(&self.pane).files.list()
            }
        };
        let mut shelves = self.panes().filter_map(|pane| pane.shelf(list));
        let is_open = shelves.any(|(open, _)| open.path().is_same(&path));
        (!is_open).then_some((list, folder.place))
    }

    pub(super) fn show_carry(&mut self, ui: &mut Ui, now: Instant) {
        let window = Rect::new(0., 0., self.size.w, self.size.h);
        let is_here = ui.pointer().is_some_and(|at| window.contains(at));
        let dragged = ui.dragged().is_some();
        let own = dragged && is_here && self.carry.hold.is_some();
        self.carry
            .over
            .take_if(|goal| ui.bounds(goal.node()).is_none());
        let shows = own || !dragged && self.carry.over.is_some();
        if !shows && !std::mem::take(&mut self.carry.shown) {
            return;
        }
        self.carry.shown = shows;
        self.carry.over.take_if(|_| !shows);
        self.spring_open(ui, own, now);
        let taker = self.carry.over.as_ref();
        let taker = taker.and_then(|goal| self.taker(goal, own));
        let node = taker.as_ref().map(|taker| taker.node);
        self.parts.marks.frame(ui, node);
        let hold = self.carry.hold.as_ref().filter(|_| own);
        let words = hold.map(|hold| {
            let what = hold.files.words();
            let moves = ui.modifiers().shift && !hold.packed;
            match &taker {
                Some(to) if moves => {
                    tr!("Move {what} to {place}", what = what, place = to.label)
                }
                Some(to) => tr!("Copy {what} to {place}", what = what, place = to.label),
                None => what,
            }
        });
        let words = words.as_deref().map(|words| (words, self.carry.at));
        self.parts.marks.say(ui, words, self.size);
        if own {
            ui.wake_at(Instant::now() + LOOK_AGAIN);
        }
    }
}
