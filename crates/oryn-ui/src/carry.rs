//! Files that are dragged with the pointer: where a press takes hold of them,
//! the places that take them, and what the window shows meanwhile. Which files
//! they are and where they go is the window's to say.

use std::cell::Cell;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{DragPhase, El, NodeId, Point, Rect, Size, Slot, Ui, div, point, text};

use crate::folder::Place;
use crate::kit::{Kit, at, show};
use crate::message::{Inbox, Message};
use crate::system::folded;
use crate::theme::SHADOW;
use crate::work::Selected;

/// How far a press moves before it is a drag, as Organza has it.
const FAR: f32 = 4.;
/// The label keeps this far from the pointer, and is no wider than this.
const BESIDE: f32 = 14.;
const WIDTH: f32 = 300.;
const HEIGHT: f32 = 28.;

/// What the pointer carries of this window: the files that the last press took
/// hold of.
struct Own;

/// A place in the window where files can be let go.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Goal {
    /// The files of a pane: this tile, or beside them all.
    Files { list: NodeId, tile: Option<NodeId> },
    /// A control that leads to a folder.
    Folder {
        control: NodeId,
        label: String,
        path: String,
    },
}

impl Goal {
    /// The node under the pointer.
    pub fn node(&self) -> NodeId {
        match self {
            Goal::Files { list, tile } => tile.unwrap_or(*list),
            Goal::Folder { control, .. } => *control,
        }
    }
}

/// Has `el` take files that are let go on it. `goal` says what it is from its node.
pub(crate) fn takes_files(
    el: El,
    inbox: &Inbox,
    goal: impl Fn(&Ui, NodeId) -> Goal + Clone + 'static,
) -> El {
    let (over, own, others) = (goal.clone(), goal.clone(), goal);
    let (hears_over, hears_own, hears_others) = (inbox.clone(), inbox.clone(), inbox.clone());
    el.on_drop_over(move |ui, node, over_it| {
        let goal = over_it.then(|| over(ui, node));
        hears_over.send(ui, Message::Over(goal));
    })
    .on_drop::<Own>(move |ui, node, _, _| {
        let (goal, moves) = (own(ui, node), ui.modifiers().shift);
        hears_own.send(ui, Message::PutDown { goal, moves });
    })
    .on_drop::<organza::Files>(move |ui, node, files, _| {
        let (goal, files) = (others(ui, node), files.0.clone());
        hears_others.send(ui, Message::TakeIn { goal, files });
    })
}

/// Has a control take files for the folder at `path`.
pub(crate) fn leads_to(el: El, inbox: &Inbox, label: &str, path: &str) -> El {
    let (label, path) = (label.to_string(), path.to_string());
    takes_files(el, inbox, move |_, control| Goal::Folder {
        control,
        label: label.clone(),
        path: path.clone(),
    })
}

/// Whether the button is down on a tile since a press there, and how it went on.
#[derive(Clone, Default)]
pub(crate) struct Grip(Rc<Cell<Option<(Point, bool)>>>);

impl Grip {
    /// Whether the pointer holds the tile. A press by a screen reader does not.
    pub fn holds(&self) -> bool {
        self.0.get().is_some()
    }

    /// Lets the files be dragged by the tile `el`.
    pub fn on(&self, el: El, inbox: &Inbox) -> El {
        let (grip, inbox, goes_out) = (self.0.clone(), inbox.clone(), inbox.clone());
        let el = el.on_drag_out(move |ui, _| goes_out.send(ui, Message::CarryOut));
        el.drag_value(Own).on_drag(move |ui, _, drag| {
            let (from, far) = grip.get().unwrap_or((drag.pos, false));
            let far = far || (drag.pos.x - from.x).hypot(drag.pos.y - from.y) > FAR;
            let held = drag.phase != DragPhase::End;
            grip.set(held.then_some((from, far)));
            match (held, far) {
                (true, true) => inbox.send(ui, Message::Carry(drag.pos)),
                (false, false) => inbox.send(ui, Message::Release),
                _ => {}
            }
        })
    }
}

/// The files that the last press took hold of.
pub(crate) struct Hold {
    pub files: Selected,
    /// The list of the pane that they are in.
    pub list: NodeId,
    /// The one under the pointer.
    pub pressed: Place,
    /// Whether it was selected before the press.
    pub among: bool,
    /// Whether they are results of a search, which go to other applications alone.
    pub found: bool,
    /// Whether they are in an archive, so that no other application can open them.
    pub packed: bool,
}

impl Hold {
    /// Whether the files are in the folder at `path` already, or it is one of them.
    pub fn stays_in(&self, path: &Path) -> bool {
        let same = |a: &Path, b: &Path| {
            let folded = |path: &Path| PathBuf::from(folded(&path.to_string_lossy()));
            folded(a) == folded(b)
        };
        if self.files.folder.is_empty() {
            return self.files.paths().iter().any(|file| same(file, path));
        }
        let is_there = |path: &Path| same(path, Path::new(&self.files.folder));
        let is_one = |name: &OsStr| {
            let name = folded(&name.to_string_lossy());
            self.files.names.iter().any(|own| folded(own) == name)
        };
        is_there(path)
            || path.parent().is_some_and(is_there) && path.file_name().is_some_and(is_one)
    }
}

/// What the window shows while files are dragged: a frame around the place that
/// takes them, and a label at the pointer.
#[derive(Default)]
pub(crate) struct Marks {
    frame: Slot,
    label: Slot,
    words: Slot,
}

impl Marks {
    /// Both, to stand above all else on the page.
    pub fn els(&self, kit: &Kit) -> [El; 2] {
        let colors = &kit.colors;
        let frame = div()
            .slot(&self.frame)
            .absolute()
            .border(2.)
            .border_color(colors.accent)
            .bg(colors.accent.opacity(0.12))
            .ignore_pointer()
            .hidden();
        let label = div()
            .slot(&self.label)
            .absolute()
            .rounded(8.)
            .border(1.)
            .border_color(colors.line)
            .bg(colors.panel)
            .shadow(SHADOW, point(0., 4.), 14., 0.)
            .max_w(WIDTH)
            .h(HEIGHT)
            .px(10.)
            .flex_row()
            .items_center()
            .ignore_pointer()
            // What is done and where stay in sight beside a long name.
            .child(text("").slot(&self.words).truncate_middle().min_w_0())
            .hidden();
        [frame, label]
    }

    /// Frames what is in sight of a node, or nothing.
    pub fn frame(&self, ui: &mut Ui, node: Option<NodeId>) {
        let frame = at(&self.frame);
        show(ui, frame, Display::Block, node.is_some());
        let Some((node, around)) = node.and_then(|node| Some((node, in_sight(ui, node)?))) else {
            return;
        };
        if let Some(radius) = ui.paint(node).map(|paint| paint.radius) {
            ui.set_paint(frame, |p| p.radius = radius);
        }
        if ui.bounds(frame) == Some(around) {
            return;
        }
        ui.set_style(frame, |s| {
            s.inset.left = LengthPercentageAuto::Length(around.x);
            s.inset.top = LengthPercentageAuto::Length(around.y);
            s.size.width = Dimension::Length(around.w);
            s.size.height = Dimension::Length(around.h);
        });
    }

    /// Shows the words beside the pointer in a window of this size, or nothing.
    pub fn say(&self, ui: &mut Ui, words: Option<(&str, Point)>, window: Size) {
        let label = at(&self.label);
        show(ui, label, Display::Flex, words.is_some());
        let Some((words, pointer)) = words else {
            return;
        };
        ui.set_text(at(&self.words), words);
        let left = pointer.x + BESIDE;
        let below = pointer.y + BESIDE;
        let fits = left + WIDTH <= window.w;
        ui.set_style(label, |s| {
            let (auto, length) = (LengthPercentageAuto::Auto, LengthPercentageAuto::Length);
            s.inset.left = if fits { length(left) } else { auto };
            s.inset.right = if fits {
                auto
            } else {
                length(window.w - pointer.x + BESIDE / 2.)
            };
            s.inset.top = length(if below + HEIGHT <= window.h {
                below
            } else {
                pointer.y - BESIDE / 2. - HEIGHT
            });
        });
    }
}

/// The part of a node that is in sight.
fn in_sight(ui: &Ui, node: NodeId) -> Option<Rect> {
    let up = std::iter::successors(ui.parent(node), |&node| ui.parent(node));
    let around = up.filter_map(|node| ui.bounds(node));
    Some(around.fold(ui.bounds(node)?, |part, around| part.intersect(&around)))
}
