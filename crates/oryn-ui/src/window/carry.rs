use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use organza::{NodeId, Point, PointerButton, PressEvent, Rect, Ui};
use oryn_words::{tr, translated};

use super::jobs::{IN_ARCHIVE, can_change};
use super::pane::Pick;
use super::{Window, folder_at};
use crate::carry::{Goal, Hold};
use crate::folder::{Place, tag_at};
use crate::view::Mode;
use crate::work::Work;

#[derive(Default)]
pub(super) struct Carry {
    hold: Option<Hold>,
    waits: Option<Pick>,
    clicked: bool,
    at: Point,
    over: Option<Goal>,
    shown: bool,
}

struct Taker {
    node: NodeId,
    place: Place,
    label: String,
}

const LOOK_AGAIN: Duration = Duration::from_millis(50);

impl Window {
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

    pub(super) fn carry_out(&mut self, ui: &mut Ui) {
        let Some(hold) = &self.carry.hold else {
            return;
        };
        if hold.packed {
            self.jobs.tell(translated(IN_ARCHIVE).into());
            return self.show_status(ui);
        }
        ui.drag_files_out(hold.files.paths());
    }

    pub(super) fn carry_over(&mut self, goal: Option<Goal>) {
        self.carry.over = goal;
    }

    pub(super) fn put_down(&mut self, goal: &Goal, moves: bool) {
        let moves = moves && self.pane.open().archive.is_none();
        let taker = self.taker(goal, true);
        if let (Some(to), Some(hold)) = (taker, self.carry.hold.take()) {
            self.jobs.ask(Work::Put {
                files: hold.files.paths(),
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
                self.jobs.tell(tr!("Files cannot be put here").into());
                self.show_status(ui);
            }
        }
    }

    fn is_packed(&self, path: &str) -> bool {
        let archives = self.panes().filter_map(|pane| pane.open().archive.as_ref());
        let mut archives = archives.map(Path::new);
        archives.any(|archive| Path::new(path).starts_with(archive))
    }

    fn taker(&self, goal: &Goal, own: bool) -> Option<Taker> {
        let taker = match goal {
            Goal::Folder { path, .. } if tag_at(path).is_some() || self.is_packed(path) => {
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
                        place: Place::At(open.path().into()),
                        label: open.label().into(),
                    },
                }
            }
        };
        let hold = self.carry.hold.as_ref();
        let stays = own && hold.is_none_or(|hold| hold.stays_in(&taker.place.path()));
        (!stays).then_some(taker)
    }

    pub(super) fn show_carry(&mut self, ui: &mut Ui) {
        let window = Rect::new(0., 0., self.size.w, self.size.h);
        let is_here = ui.pointer().is_some_and(|at| window.contains(at));
        let own = ui.dragged().is_some() && is_here;
        self.carry
            .over
            .take_if(|goal| ui.bounds(goal.node()).is_none());
        let shows = own || self.carry.over.is_some();
        if !shows && !std::mem::take(&mut self.carry.shown) {
            return;
        }
        self.carry.shown = shows;
        let taker = self.carry.over.as_ref();
        let taker = taker.and_then(|goal| self.taker(goal, own));
        let node = taker.as_ref().map(|taker| taker.node);
        self.parts.marks.frame(ui, node);
        let hold = self.carry.hold.as_ref().filter(|_| own);
        let words = hold.map(|hold| {
            let what = hold.files.words();
            let moves = ui.modifiers().shift && self.pane.open().archive.is_none();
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
