use std::time::{Duration, Instant};

use organza::{Image, Ui};
use oryn_words::tr;

use super::edit::Editing;
use super::pane::Pick;
use super::{Window, entered};
use crate::contents::{Contents, PageRequest, ReadRequest, Way};
use crate::folder::{Moves, Open, Place};
use crate::format;
use crate::kind::{Kind, kind};
use crate::location::Location;
use crate::message::Reach;
use crate::quick::{Act, QuickView};
use crate::work::{Selected, Work};

const SOON: Duration = Duration::from_millis(300);

pub(super) struct Quick {
    pub view: QuickView,
    pub folder: Location,
    pub file: String,
    pub can_edit: bool,
    pub editing: Editing,
    index: usize,
    facts: Option<(u64, i64)>,
    way: Way,
    source: bool,
    bytes: bool,
    room: (u32, u32),
    ticket: u32,
    state: State,
}

enum State {
    Wanted,
    Asked(u32, Option<Instant>),
    Shown,
}

impl Quick {
    fn forbid_edit(&mut self, ui: &mut Ui) {
        self.can_edit = false;
        self.editing = Editing::Not;
        self.view.offer_edit(ui, false);
    }
}

impl Window {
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
            folder: Location::default(),
            file: String::new(),
            can_edit: false,
            editing: Editing::Not,
            index,
            facts: None,
            way: Way::Whole,
            source: false,
            bytes: false,
            room: (0, 0),
            ticket: 0,
            state: State::Shown,
        });
        self.look_at(ui, index);
    }

    pub(super) fn close_quick(&mut self, ui: &mut Ui) {
        if let Some(quick) = self.quick.take() {
            quick.view.close(ui);
            if ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
    }

    fn look_at(&mut self, ui: &mut Ui, index: usize) {
        let Some(quick) = &mut self.quick else {
            return;
        };
        let open = self.pane.open();
        let Some(&entry) = open.order.get(index) else {
            return;
        };
        let file = open.entries.get(entry as usize);
        quick.folder = open.parent(entry).clone();
        quick.file = file.name.into();
        quick.index = index;
        quick.way = Way::Whole;
        (quick.source, quick.bytes) = (false, !file.folder);
        quick.facts = Some((file.size, file.modified));
        quick.forbid_edit(ui);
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

    pub(super) fn quick_step(&mut self, ui: &mut Ui, forward: bool) {
        let Some(quick) = self.quick.as_ref().filter(|q| !q.editing.is_on()) else {
            return;
        };
        let open = self.pane.open();
        let count = open.order.len();
        let several = open.selection.count() > 1;
        let fits = |&index: &usize| !several || open.selection.contains(open.order[index]);
        let next = if forward {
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

    pub(super) fn quick_way(&mut self, ui: &mut Ui, way: Way) {
        let Some(quick) = self.quick.as_mut().filter(|q| !q.editing.is_on()) else {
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
        quick.forbid_edit(ui);
        quick.view.mark(ui, quick.way, quick.source, quick.bytes);
        quick.view.clear(ui);
        quick.state = State::Wanted;
    }

    pub(super) fn quick_look_again(&mut self, ui: &mut Ui) {
        if let Some(quick) = &mut self.quick {
            quick.view.mark(ui, quick.way, quick.source, quick.bytes);
            quick.state = State::Wanted;
        }
    }

    pub(super) fn quick_scroll(&mut self, ui: &mut Ui, reach: Reach) {
        if let Some(quick) = &self.quick {
            quick.view.scroll(ui, reach);
        }
    }

    pub(super) fn quick_act(&mut self, ui: &mut Ui, act: Act) {
        let opens = self.quick.as_mut().map(|quick| quick.view.act(ui, act));
        if opens == Some(true) {
            self.quick_open(ui);
        }
    }

    pub(super) fn quick_open(&mut self, ui: &mut Ui) {
        let can_open = |quick: &&Quick| quick.facts.is_some() && !quick.editing.is_on();
        let Some(quick) = self.quick.as_ref().filter(can_open) else {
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
        if quick.editing.is_on() {
            quick.index = place.map_or(quick.index, |(_, index)| index);
            return;
        }
        let Some((entry, index)) = place else {
            if quick.facts.take().is_some() {
                quick.state = State::Shown;
                (quick.source, quick.bytes) = (false, false);
                quick.forbid_edit(ui);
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

    pub(super) fn quick_entry(&self) -> Option<u32> {
        let quick = self.quick.as_ref()?;
        self.pane.open().order.get(quick.index).copied()
    }

    pub(super) fn quick_moved(&mut self, was: Option<u32>, moves: &Moves) {
        let now = was.and_then(|entry| self.pane.open().index_of(moves.to(entry)?));
        if let (Some(quick), Some(index)) = (&mut self.quick, now) {
            quick.index = index;
        }
    }

    pub fn next_read(&mut self) -> Option<ReadRequest> {
        let room = self.quick_room();
        let quick = self.quick.as_mut()?;
        if !matches!(quick.state, State::Wanted) || quick.editing.is_on() {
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

    pub fn read(&mut self, ui: &mut Ui, ticket: u32, contents: Result<Contents, String>) {
        self.hear(ui);
        let Some(quick) = &mut self.quick else {
            return;
        };
        if !matches!(quick.state, State::Asked(asked, _) if asked == ticket)
            || quick.editing.is_on()
        {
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
        let is_bytes = matches!(contents, Contents::Lines { bytes: true, .. });
        quick.bytes = !(is_bytes && quick.way == Way::Whole);
        quick.view.mark(ui, quick.way, quick.source, quick.bytes);
        quick.ticket = ticket;
        quick.can_edit = contents.is_whole_text() && open.archive.is_none();
        quick.view.offer_edit(ui, quick.can_edit);
        let fact = contents.fact();
        if let Some(&entry) = open.order.get(quick.index) {
            quick.view.name(ui, &quick.file, &facts(open, entry, fact));
        }
        let bytes = quick.facts.map_or(0, |(size, _)| size);
        quick.view.show(ui, &quick.file, contents, bytes);
    }

    pub fn next_page(&mut self, ui: &Ui) -> Option<PageRequest> {
        let quick = self.quick.as_mut()?;
        let (page, width, pages) = quick.view.next_page(ui)?;
        Some(PageRequest {
            ticket: quick.ticket,
            page,
            width,
            pages,
        })
    }

    pub fn page_drawn(&mut self, ui: &mut Ui, request: &PageRequest, image: Option<Image>) {
        if let Some(quick) = &mut self.quick
            && quick.ticket == request.ticket
        {
            let (page, width) = (request.page, request.width);
            quick.view.page_drawn(ui, page, width, image);
        }
    }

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
        quick.view.settle(ui, now);
    }

    fn quick_room(&self) -> (u32, u32) {
        let room = QuickView::room(&self.parts.kit, (self.size.w, self.size.h));
        let side = |side: f32| (side * self.scale) as u32;
        (side(room.0).max(1), side(room.1).max(1))
    }
}

fn facts(open: &Open, entry: u32, more: Option<String>) -> String {
    let file = open.entries.get(entry as usize);
    let words = match kind(file.name, file.folder) {
        Kind::Folder => return tr!("Folder").into(),
        Kind::Document { words, .. } => words,
    };
    let mut facts = format!("{words}, {}", format::size(file.size));
    if let Some(more) = more {
        facts += ", ";
        facts += &more;
    }
    facts
}
