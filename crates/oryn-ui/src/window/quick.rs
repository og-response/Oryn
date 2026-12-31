//! Which file Quick View shows, and how its contents come.

use std::time::{Duration, Instant};

use organza::Ui;
use oryn_words::tr;

use super::pane::Pick;
use super::{Window, entered};
use crate::contents::{Contents, ReadRequest, Way};
use crate::folder::{Moves, Open, Place};
use crate::format;
use crate::kind::{Kind, kind};
use crate::message::Reach;
use crate::quick::QuickView;
use crate::work::{Selected, Work};

/// How long a file is read before Quick View says so. Most are here sooner.
const SOON: Duration = Duration::from_millis(300);

/// The file in Quick View.
pub(super) struct Quick {
    view: QuickView,
    /// The path of the folder that the file is in. Each result of a search has its
    /// own, and so has each file with a tag.
    folder: String,
    file: String,
    /// Its place among the files, or where it was.
    index: usize,
    /// Its size and its date when it was asked for, unless it went.
    facts: Option<(u64, i64)>,
    way: Way,
    /// Whether it has a source that is not what is shown.
    source: bool,
    /// Whether its bytes are not what is shown already.
    bytes: bool,
    /// The room there was when it was asked for.
    room: (u32, u32),
    state: State,
}

enum State {
    /// The host should read it.
    Wanted,
    /// The host reads it. With the time when Quick View says so, once a frame has set it.
    Asked(u32, Option<Instant>),
    /// There is nothing to wait for.
    Shown,
}

impl Window {
    /// Shows the selected file. Of several it is the one of the cursor.
    pub(super) fn open_quick(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let selected = |&index: &usize| open.selection.contains(open.order[index]);
        let first = || (0..open.order.len()).find(selected);
        let Some(index) = open.cursor().filter(selected).or_else(first) else {
            return;
        };
        if self.quick.is_some() {
            return;
        }
        self.quick = Some(Quick {
            view: QuickView::open(ui, &self.parts.kit),
            folder: String::new(),
            file: String::new(),
            index,
            facts: None,
            way: Way::Whole,
            source: false,
            bytes: false,
            room: (0, 0),
            state: State::Shown,
        });
        self.look_at(ui, index);
    }

    pub(super) fn close_quick(&mut self, ui: &mut Ui) {
        if let Some(quick) = self.quick.take() {
            quick.view.close(ui);
            // The control that had the keyboard before may have gone.
            if ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
    }

    /// Goes to the file at `index`.
    fn look_at(&mut self, ui: &mut Ui, index: usize) {
        let Some(quick) = &mut self.quick else {
            return;
        };
        let open = self.pane.open();
        let Some(&entry) = open.order.get(index) else {
            return;
        };
        let file = open.entries.get(entry as usize);
        quick.folder = open.parent(entry).into();
        quick.file = file.name.into();
        quick.index = index;
        quick.way = Way::Whole;
        (quick.source, quick.bytes) = (false, !file.folder);
        quick.facts = Some((file.size, file.modified));
        quick.view.name(ui, file.name, &facts(open, entry, None));
        quick.view.mark(ui, quick.way, false, quick.bytes);
        if file.folder {
            quick.view.show_folder(ui);
            quick.state = State::Shown;
        } else {
            quick.view.clear(ui);
            quick.state = State::Wanted;
        }
    }

    /// Goes to the next file or to the one before, and selects it. With several
    /// selected files it goes through these and leaves them selected.
    pub(super) fn quick_step(&mut self, ui: &mut Ui, forward: bool) {
        let Some(quick) = &self.quick else {
            return;
        };
        let open = self.pane.open();
        let count = open.order.len();
        let several = open.selection.count() > 1;
        let fits = |&index: &usize| !several || open.selection.contains(open.order[index]);
        let next = if forward {
            // In place of one that went stands the next.
            let from = quick.index + usize::from(quick.facts.is_some());
            (from..count).find(fits)
        } else {
            (0..quick.index.min(count)).rev().find(fits)
        };
        let Some(next) = next else {
            return;
        };
        if !several {
            self.pick(ui, next, Pick::Only);
        }
        self.pane.reveal(ui, Some(next));
        self.look_at(ui, next);
    }

    /// Shows the file this way, or as it is when it is shown this way already.
    pub(super) fn quick_way(&mut self, ui: &mut Ui, way: Way) {
        let Some(quick) = &mut self.quick else {
            return;
        };
        let there = match way {
            Way::Whole => true,
            Way::Source => quick.source,
            Way::Bytes => quick.bytes,
        };
        if !there {
            return;
        }
        quick.way = if quick.way == way { Way::Whole } else { way };
        quick.view.mark(ui, quick.way, quick.source, quick.bytes);
        quick.view.clear(ui);
        quick.state = State::Wanted;
    }

    pub(super) fn quick_scroll(&mut self, ui: &mut Ui, reach: Reach) {
        if let Some(quick) = &self.quick {
            quick.view.scroll(ui, reach);
        }
    }

    /// Opens the file as a double click does.
    pub(super) fn quick_open(&mut self, ui: &mut Ui) {
        let Some(quick) = self.quick.as_ref().filter(|quick| quick.facts.is_some()) else {
            return;
        };
        let open = self.pane.open();
        let entry = open.order.get(quick.index);
        if let Some(place) = entry.and_then(|&entry| entered(open, entry)) {
            self.go_to(ui, place);
        } else {
            self.jobs.ask(Work::Open(Selected {
                folder: quick.folder.clone(),
                names: vec![quick.file.clone()],
            }));
        }
        self.close_quick(ui);
    }

    /// The folder was listed again: the file may have changed or gone.
    pub(super) fn quick_again(&mut self, ui: &mut Ui) {
        let Some(quick) = &mut self.quick else {
            return;
        };
        let open = self.pane.open();
        let entry = open.find(&Place::Inside {
            parent: quick.folder.clone(),
            name: quick.file.clone(),
        });
        let place = entry.and_then(|entry| Some((entry, open.index_of(entry)?)));
        let Some((entry, index)) = place else {
            if quick.facts.take().is_some() {
                quick.state = State::Shown;
                (quick.source, quick.bytes) = (false, false);
                quick.view.gone(ui, &quick.file);
            }
            return;
        };
        quick.index = index;
        let file = open.entries.get(entry as usize);
        let now = Some((file.size, file.modified));
        if quick.facts == now {
            return;
        }
        if file.folder {
            return self.look_at(ui, index);
        }
        quick.facts = now;
        quick.bytes = true;
        quick.view.name(ui, file.name, &facts(open, entry, None));
        quick.view.mark(ui, quick.way, quick.source, quick.bytes);
        quick.state = State::Wanted;
    }

    /// The entry of the file in Quick View.
    pub(super) fn quick_entry(&self) -> Option<u32> {
        let quick = self.quick.as_ref()?;
        self.pane.open().order.get(quick.index).copied()
    }

    /// More results came around the file, which was the entry `was` before.
    pub(super) fn quick_moved(&mut self, was: Option<u32>, moves: &Moves) {
        let now = was.and_then(|entry| self.pane.open().index_of(moves.to(entry)?));
        if let (Some(quick), Some(index)) = (&mut self.quick, now) {
            quick.index = index;
        }
    }

    /// The next file to read for Quick View. Ask only when there is room to read
    /// it: one that the user has passed by then is not asked for.
    pub fn next_read(&mut self) -> Option<ReadRequest> {
        let room = self.quick_room();
        let quick = self.quick.as_mut()?;
        if !matches!(quick.state, State::Wanted) {
            return None;
        }
        self.lists.ticket += 1;
        let ticket = self.lists.ticket;
        quick.state = State::Asked(ticket, None);
        quick.room = room;
        Some(ReadRequest {
            ticket,
            folder: quick.folder.clone(),
            file: quick.file.clone(),
            way: quick.way,
            room,
        })
    }

    /// Brings the answer to a [`ReadRequest`]: what is in the file, or why it cannot be read.
    pub fn read(&mut self, ui: &mut Ui, ticket: u32, contents: Result<Contents, String>) {
        self.hear(ui);
        let Some(quick) = &mut self.quick else {
            return;
        };
        if !matches!(quick.state, State::Asked(asked, _) if asked == ticket) {
            return;
        }
        quick.state = State::Shown;
        let contents = match contents {
            Ok(contents) => contents,
            Err(why) => return quick.view.say(ui, &why),
        };
        let open = self.pane.open();
        quick.source = quick.way == Way::Source
            || matches!(contents, Contents::Page { .. })
            || quick.source && quick.way == Way::Bytes;
        // One that is shown as its bytes has no other way.
        let is_bytes = matches!(contents, Contents::Lines { bytes: true, .. });
        quick.bytes = !(is_bytes && quick.way == Way::Whole);
        quick.view.mark(ui, quick.way, quick.source, quick.bytes);
        let size = match contents {
            Contents::Picture { size, .. } => Some(size),
            _ => None,
        };
        if let Some(&entry) = open.order.get(quick.index) {
            quick.view.name(ui, &quick.file, &facts(open, entry, size));
        }
        let bytes = quick.facts.map_or(0, |(size, _)| size);
        quick.view.show(ui, contents, bytes);
    }

    /// Brings Quick View up to date, in every frame.
    pub(super) fn settle_quick(&mut self, ui: &mut Ui, now: Instant) {
        let room = self.quick_room();
        let Some(quick) = &mut self.quick else {
            return;
        };
        match &mut quick.state {
            State::Shown if quick.room != room && quick.view.is_small(room) => {
                quick.state = State::Wanted;
            }
            State::Asked(_, at) => {
                let at = *at.get_or_insert(now + SOON);
                if now < at {
                    ui.wake_at(at);
                } else if quick.view.is_blank(ui) {
                    quick.view.say(ui, tr!("Reading…"));
                }
            }
            _ => {}
        }
        quick.view.settle(ui);
    }

    fn quick_room(&self) -> (u32, u32) {
        let room = QuickView::room(&self.parts.kit, (self.size.w, self.size.h));
        let side = |side: f32| (side * self.scale) as u32;
        (side(room.0).max(1), side(room.1).max(1))
    }
}

/// What stands beside the name: what the file is, its size, and that of its picture.
fn facts(open: &Open, entry: u32, picture: Option<(u32, u32)>) -> String {
    let file = open.entries.get(entry as usize);
    let words = match kind(file.name, file.folder) {
        Kind::Folder => return tr!("Folder").into(),
        Kind::Document { words, .. } => words,
    };
    let mut facts = format!("{words}, {}", format::size(file.size));
    if let Some((width, height)) = picture {
        facts += &format!(", {width} × {height}");
    }
    facts
}
