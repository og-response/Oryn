use std::cell::Cell;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{DragPhase, El, NodeId, Point, Rect, Size, Slot, Ui, div, point, text};

use crate::folder::Place;
use crate::kit::{Kit, at, show};
use crate::location::Location;
use crate::message::{Inbox, Message};
use crate::system::folded;
use crate::theme::SHADOW;
use crate::work::Selected;

const FAR: f32 = 4.;
const BESIDE: f32 = 14.;
const WIDTH: f32 = 300.;
const HEIGHT: f32 = 28.;

struct Own;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Goal {
    Files {
        list: NodeId,
        tile: Option<NodeId>,
    },
    Folder {
        control: NodeId,
        label: String,
        path: Location,
    },
}

impl Goal {
    pub fn node(&self) -> NodeId {
        match self {
            Goal::Files { list, tile } => tile.unwrap_or(*list),
            Goal::Folder { control, .. } => *control,
        }
    }
}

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

pub(crate) fn leads_to(el: El, inbox: &Inbox, label: &str, path: &Location) -> El {
    let (label, path) = (label.to_string(), path.clone());
    takes_files(el, inbox, move |_, control| Goal::Folder {
        control,
        label: label.clone(),
        path: path.clone(),
    })
}

#[derive(Clone, Default)]
pub(crate) struct Grip(Rc<Cell<Option<(Point, bool)>>>);

impl Grip {
    pub fn holds(&self) -> bool {
        self.0.get().is_some()
    }

    pub fn on(&self, el: El, inbox: &Inbox) -> El {
        let (grip, inbox, goes_out) = (self.0.clone(), inbox.clone(), inbox.clone());
        let el = el.on_drag_out(move |ui, _| goes_out.send(ui, Message::CarryOut));
        el.drag_value(Own).on_drag(move |ui, _, drag| {
            let (from, far) = grip.get().unwrap_or((drag.pos, false));
            let far = far || (drag.pos.x - from.x).hypot(drag.pos.y - from.y) > FAR;
            let held = drag.phase != DragPhase::End;
            grip.set(held.then_some((from, far)));
            if drag.phase == DragPhase::Start {
                return inbox.send(ui, Message::Grab);
            }
            match (held, far) {
                (true, true) => inbox.send(ui, Message::Carry(drag.pos)),
                (false, false) => inbox.send(ui, Message::Release),
                _ => {}
            }
        })
    }
}

pub(crate) struct Hold {
    pub files: Selected,
    pub list: NodeId,
    pub pressed: Place,
    pub among: bool,
    pub packed: bool,
}

impl Hold {
    /// Whether the files are on a server, from where nothing is taken so far.
    pub fn is_far(&self) -> bool {
        self.files.folder.here().is_none()
    }

    /// Whether the files are in `folder` already, or it is one of them.
    pub fn stays_in(&self, folder: &Location) -> bool {
        let own = &self.files.folder;
        let is_own = match (folder.here(), own.here()) {
            (Some(path), Some(own)) => !own.is_empty() && same(Path::new(path), Path::new(own)),
            _ => folder == own,
        };
        is_own || self.has(folder)
    }

    /// Whether `folder` is one of the files.
    pub fn has(&self, folder: &Location) -> bool {
        let (Some(path), Some(own)) = (folder.here(), self.files.folder.here()) else {
            let mut names = self.files.names.iter();
            return names.any(|name| self.files.folder.join(name) == *folder);
        };
        let path = Path::new(path);
        if own.is_empty() {
            let mut files = self.files.names.iter().map(Path::new);
            return files.any(|file| same(file, path));
        }
        let is_there = |path: &Path| same(path, Path::new(own));
        let is_one = |name: &OsStr| {
            let name = folded(&name.to_string_lossy());
            self.files.names.iter().any(|own| folded(own) == name)
        };
        path.parent().is_some_and(is_there) && path.file_name().is_some_and(is_one)
    }
}

#[derive(Default)]
pub(crate) struct Marks {
    frame: Slot,
    label: Slot,
    words: Slot,
}

impl Marks {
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
            .child(text("").slot(&self.words).truncate_middle().min_w_0())
            .hidden();
        [frame, label]
    }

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

fn in_sight(ui: &Ui, node: NodeId) -> Option<Rect> {
    let up = std::iter::successors(ui.parent(node), |&node| ui.parent(node));
    let around = up.filter_map(|node| ui.bounds(node));
    Some(around.fold(ui.bounds(node)?, |part, around| part.intersect(&around)))
}

fn same(a: &Path, b: &Path) -> bool {
    let folded = |path: &Path| PathBuf::from(folded(&path.to_string_lossy()));
    folded(a) == folded(b)
}
