//! The window: it holds the state, changes it when a message comes, and tells
//! the parts that show what changed.

mod jobs;

use std::collections::VecDeque;

use organza::{
    App, FrameInfo, Image, Key, NodeId, PointerButton, PressEvent, Rect, Size, Slot, Ui, div,
};

use crate::details::{self, Details};
use crate::files::{self, Files};
use crate::folder::{Arrival, Folder, Open, Place, Tab, Travel};
use crate::header::{Header, Look};
use crate::icons::Icons;
use crate::kind::is_picture;
use crate::kit::{Kit, at, page};
use crate::menus;
use crate::message::{Inbox, Message, Step, for_key};
use crate::panels::ViewPanel;
use crate::pictures::{PictureRequest, PictureTicket, Pictures};
use crate::sidebar::{self, PlaceGroup, Sidebar};
use crate::status::{Offer, Status};
use crate::system::MAC;
use crate::view::{FileView, ICON, Mode, View, sort_clicked};
use jobs::Jobs;

/// The least width that the files get. What stands beside them gives way.
const FILES: f32 = 480.;

/// A folder the host should list. It answers with [`Window::listed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRequest {
    pub ticket: u32,
    pub place: Place,
    /// Whether the folder is listed again only because it changed.
    pub again: bool,
}

/// Oryn's window. The host runs its frames, takes its requests after each one
/// and brings the answers back.
pub struct Window {
    icons: Icons,
    inbox: Inbox,
    places: Vec<PlaceGroup>,
    view: View,
    /// How the files are shown.
    files: FileView,
    parts: Parts,
    tabs: Vec<Tab>,
    current: usize,
    /// Whether the tab in front may be out of view.
    tabs_moved: bool,
    /// The number of the last listing or picture asked for.
    ticket: u32,
    lists: VecDeque<ListRequest>,
    thumbs: Pictures,
    preview: Pictures,
    panel: Option<ViewPanel>,
    jobs: Jobs,
    /// The size of the window at the last frame, and its pixels for a point.
    size: Size,
    scale: f32,
    /// Where the buttons of macOS were at the last frame.
    buttons: Option<Rect>,
    beside: Beside,
}

/// What stands beside the files.
#[derive(Clone, Copy, Default, PartialEq)]
struct Beside {
    sidebar: bool,
    details: bool,
    /// Whether the details have room.
    wide: bool,
}

impl Beside {
    /// What the view asks for, as far as there is room.
    fn new(view: &View, size: Size) -> Beside {
        let room = size.w - FILES;
        let sidebar = view.sidebar && room >= sidebar::WIDTH;
        let taken = if sidebar { sidebar::WIDTH } else { 0. };
        let wide = room - taken >= details::WIDTH;
        Beside {
            sidebar,
            details: view.details && wide,
            wide,
        }
    }

    fn look(self) -> Look {
        if self.sidebar {
            Look::Plain
        } else {
            Look::Capsules
        }
    }
}

/// The parts of the window that show the state.
struct Parts {
    kit: Kit,
    root: Option<NodeId>,
    sidebar: Sidebar,
    header: Header,
    files: Files,
    details: Details,
    status: Status,
}

/// How a press or a key changes the selection.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Only,
    Toggle,
    /// From the anchor to here, in place of the selection or added to it.
    Range {
        keep: bool,
    },
}

impl Parts {
    fn mount(ui: &mut Ui, kit: Kit, places: &[PlaceGroup], look: Look) -> Parts {
        let mut sidebar = Sidebar::new(kit.clone());
        let header = Header::new(kit.clone(), look);
        let details = Details::new(kit.clone());
        let status = Status::new(kit.clone());
        let middle = Slot::default();
        let main = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .child(header.el())
            .child(
                div()
                    .slot(&middle)
                    .flex_1()
                    .min_h_0()
                    .flex_row()
                    .child(details.el()),
            )
            .child(status.el());
        let (keys, buttons) = (kit.inbox.clone(), kit.inbox.clone());
        let body = Slot::default();
        let (files, keyboard) = (body.clone(), body.clone());
        let page = page(&kit.colors)
            .child(sidebar.el(places))
            .child(main)
            // Organza ends the focus with Escape, so the page has to hear it first.
            .on_key(move |ui, _, key| {
                let escape = key.name == "escape";
                if escape {
                    // Now, so that what is typed after it is not in the search.
                    ui.focus(at(&files));
                    keys.send(ui, Message::Escape);
                }
                escape
            })
            .on_press(move |ui, _, press| {
                let message = match press.button {
                    PointerButton::Back => Message::Back,
                    PointerButton::Forward => Message::Forward,
                    _ => {
                        // The files keep the keyboard, whatever is pressed beside them.
                        if ui.focused_input().is_none() {
                            ui.focus(at(&keyboard));
                        }
                        return false;
                    }
                };
                buttons.send(ui, message);
                true
            });
        Parts {
            root: ui.append(ui.root(), page),
            sidebar,
            header,
            files: Files::mount(ui, kit.clone(), at(&middle), body),
            details,
            status,
            kit,
        }
    }
}

impl Window {
    /// Builds the window in an empty page. It shows nothing until [`Window::visit`].
    pub fn new(ui: &mut Ui, places: Vec<PlaceGroup>, view: View, files: FileView) -> Window {
        let (icons, inbox) = (Icons::new(ui), Inbox::default());
        let kit = Kit::new(view.theme, icons.clone(), inbox.clone());
        let beside = Beside::new(&view, ui.viewport());
        let mut window = Window {
            parts: Parts::mount(ui, kit, &places, beside.look()),
            icons,
            inbox,
            places,
            view,
            files: FileView {
                icon: files.icon.clamp(ICON.0, ICON.1),
                ..files
            },
            tabs: vec![Tab::default()],
            current: 0,
            tabs_moved: true,
            ticket: 0,
            lists: VecDeque::new(),
            thumbs: Pictures::default(),
            preview: Pictures::default(),
            panel: None,
            jobs: Jobs::default(),
            size: ui.viewport(),
            scale: ui.scale(),
            buttons: ui.window_buttons(),
            beside,
        };
        window.show_all(ui);
        window
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn file_view(&self) -> FileView {
        self.files
    }

    /// Shows other places in the sidebar.
    pub fn set_places(&mut self, ui: &mut Ui, places: Vec<PlaceGroup>) {
        if places != self.places {
            self.places = places;
            self.parts.sidebar.fill(ui, &self.places);
            let open = &self.tabs[self.current].open;
            self.parts.sidebar.mark(ui, open.path());
        }
    }

    /// Changes how the window looks. Another theme builds the window again.
    pub fn set_view(&mut self, ui: &mut Ui, view: View) {
        self.close_panel(ui);
        self.cancel_all(ui);
        let offset = self.parts.files.offset(ui);
        self.view = view;
        if let Some(root) = self.parts.root {
            ui.remove(root);
        }
        let kit = Kit::new(view.theme, self.icons.clone(), self.inbox.clone());
        let look = Beside::new(&self.view, self.size).look();
        self.parts = Parts::mount(ui, kit, &self.places, look);
        self.tabs[self.current].open.offset = offset;
        self.show_all(ui);
    }

    /// Goes to the folder at `path`.
    pub fn visit(&mut self, path: impl Into<String>) {
        let path = path.into();
        let tab = &mut self.tabs[self.current];
        tab.trouble = None;
        // The open folder again is no step.
        let travel = if tab.open.path() == path {
            Travel::Stay
        } else {
            Travel::To
        };
        self.ask_for(Place::At(path), travel);
    }

    /// The path of the folder in front.
    pub fn path(&self) -> Option<&str> {
        let open = &self.tabs[self.current].open;
        open.is_here().then(|| open.path())
    }

    /// The folders of all tabs, by their paths.
    pub fn folders(&self) -> impl Iterator<Item = &str> {
        let open = self.tabs.iter().map(|tab| &tab.open);
        open.filter(|open| open.is_here()).map(Open::path)
    }

    /// Says that something changed in the folder at `path`. The tab in front
    /// asks for its files again, and another tab does when it comes to the front.
    pub fn changed(&mut self, path: &str) {
        for tab in self.tabs.iter_mut().filter(|tab| tab.open.path() == path) {
            tab.went_stale();
        }
        self.list_again();
    }

    /// The next folder to list.
    pub fn next_list(&mut self) -> Option<ListRequest> {
        self.lists.pop_front()
    }

    /// The next picture to make. Ask only when there is room to make it: what
    /// has left the view by then is not asked for.
    pub fn next_picture(&mut self) -> Option<PictureRequest> {
        let ticket = PictureTicket(self.ticket + 1);
        let next = self.preview.next(ticket);
        let (entry, (width, height)) = next.or_else(|| self.thumbs.next(ticket))?;
        self.ticket += 1;
        let open = &self.tabs[self.current].open;
        Some(PictureRequest {
            ticket,
            folder: open.path().into(),
            file: open.entries.get(entry as usize).name.into(),
            width,
            height,
        })
    }

    /// Brings the answer to a [`ListRequest`]: the folder, or why it cannot be shown.
    pub fn listed(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        // What the user did so far is meant for the files on the screen.
        self.hear(ui);
        let mut tabs = self.tabs.iter().enumerate();
        let Some((index, travel)) = tabs.find_map(|(i, tab)| Some((i, tab.waiting(ticket)?)))
        else {
            return;
        };
        if travel == Travel::Stay {
            self.refresh(ui, index, folder);
            return self.list_again();
        }
        let front = index == self.current;
        let tab = &mut self.tabs[index];
        let offset = if front {
            self.parts.files.offset(ui)
        } else {
            tab.open.offset
        };
        match tab.arrive(folder, self.files.sort, offset) {
            Some(arrival) if front => self.show_folder(ui, arrival),
            Some(arrival) => {
                self.tabs[index].open.offset = arrival.offset;
                self.hold_tab(ui);
                self.show_tabs(ui);
            }
            None => {
                self.show_steps(ui);
                self.show_status(ui);
                self.list_again();
            }
        }
    }

    /// Shows what is in the folder of a tab now, and leaves the rest as it was.
    fn refresh(&mut self, ui: &mut Ui, index: usize, folder: Result<Folder, String>) {
        let moves = self.tabs[index].refresh(folder);
        if index != self.current {
            return;
        }
        let Some(moves) = moves else {
            self.show_status(ui);
            return self.select_made(ui);
        };
        let to = |entry| moves.to_same(entry, &self.tabs[index].open.entries);
        self.thumbs.carry(ui, to);
        self.preview.carry(ui, to);
        self.parts.files.refill(ui, &self.tabs[index].open);
        self.show_selection(ui);
        self.select_made(ui);
    }

    /// Brings the answer to a [`PictureRequest`]. Without a picture the file keeps its symbol.
    pub fn pictured(&mut self, ui: &mut Ui, ticket: PictureTicket, picture: Option<Image>) {
        let (parts, picture) = (&self.parts, picture.as_ref());
        if let Some(entry) = self.thumbs.arrived(ui, ticket, picture) {
            let open = &self.tabs[self.current].open;
            parts.files.show_picture(ui, open, entry, &self.thumbs);
        } else if let Some(entry) = self.preview.arrived(ui, ticket, picture) {
            parts.details.show_picture(ui, &self.preview, entry);
        }
    }

    fn ask_for(&mut self, place: Place, travel: Travel) {
        self.ticket += 1;
        self.tabs[self.current].waits_for(self.ticket, travel);
        self.lists.push_back(ListRequest {
            ticket: self.ticket,
            place,
            again: false,
        });
    }

    /// Has the folder in front listed again if it changed.
    fn list_again(&mut self) {
        if let Some(path) = self.tabs[self.current].again().map(String::from) {
            self.ask_for(Place::At(path), Travel::Stay);
            if let Some(request) = self.lists.back_mut() {
                request.again = true;
            }
        }
    }

    fn travel(&mut self, travel: Travel) {
        if let Some(place) = self.tabs[self.current].next(travel) {
            self.ask_for(place, travel);
        }
    }

    /// Does what the user asked for since the last time.
    fn hear(&mut self, ui: &mut Ui) {
        while let Some(message) = self.inbox.next() {
            // The user has gone on.
            let trouble = self.tabs[self.current].trouble.take();
            if self.jobs.go_on() || trouble.is_some() {
                self.show_status(ui);
            }
            self.update(ui, message);
        }
    }

    fn update(&mut self, ui: &mut Ui, message: Message) {
        match message {
            Message::Visit(path) => self.visit(path),
            Message::Back => self.travel(Travel::Back),
            Message::Forward => self.travel(Travel::Forward),
            Message::Up => {
                let trail = &self.tabs[self.current].open.trail;
                if let Some(above) = trail.len().checked_sub(2).map(|i| trail[i].path.clone()) {
                    self.visit(above);
                }
            }
            Message::NewTab => {
                let path = self.tabs[self.current].open.path().to_string();
                if path.is_empty() {
                    return;
                }
                self.leave_tab(ui);
                self.current += 1;
                self.tabs.insert(self.current, Tab::default());
                self.visit(path);
                self.show_tab(ui);
            }
            Message::PickTab(index) if index != self.current && index < self.tabs.len() => {
                self.leave_tab(ui);
                self.current = index;
                self.show_tab(ui);
            }
            Message::PickTab(_) => {}
            Message::CloseTab(index) => self.close_tab(ui, index),
            Message::CloseThisTab => self.close_tab(ui, self.current),
            Message::Show(mode) => self.restyle(ui, FileView { mode, ..self.files }),
            Message::RowHeight(row) => self.restyle(ui, FileView { row, ..self.files }),
            Message::IconSize(size) => {
                let icon = size.clamp(ICON.0, ICON.1);
                self.restyle(ui, FileView { icon, ..self.files });
            }
            Message::Sort(key) => {
                self.files.sort = sort_clicked(self.files.sort, key);
                let open = &mut self.tabs[self.current].open;
                open.sort(self.files.sort);
                self.parts.files.show_titles(ui, &self.files);
                self.parts.files.refill(ui, open);
                self.reveal(ui, self.single());
                self.show_options(ui);
            }
            Message::ToggleSidebar => {
                self.view.sidebar = !self.view.sidebar;
                self.show_beside(ui);
            }
            Message::ToggleDetails => {
                self.view.details = !self.view.details;
                self.show_beside(ui);
            }
            Message::ToggleViewPanel => {
                let button = self.parts.header.toolbar.view_button();
                self.close_panel(ui);
                self.panel = Some(ViewPanel::open(ui, &self.parts.kit, button, &self.files));
            }
            Message::ClosePanel => self.close_panel(ui),
            Message::Press(tile, press) => {
                let index = self.parts.files.tile_at(tile, press.local);
                self.press(ui, index, press);
            }
            Message::Step { step, extend } => self.step(ui, step, extend),
            Message::SelectAll => {
                let open = &mut self.tabs[self.current].open;
                if let Some(&last) = open.order.last() {
                    open.selection
                        .range(&open.entries, &open.order, last, false);
                }
                self.show_selection(ui);
            }
            Message::ClearSelection => {
                self.tabs[self.current].open.selection.clear();
                self.show_selection(ui);
            }
            // What opened in this frame did not hear the key.
            Message::Escape if self.has_dialog() => self.cancel(ui),
            Message::Escape if !ui.overlays().is_empty() => self.close_overlays(ui),
            Message::Escape => {
                if self.tabs[self.current].open.filter.is_empty() {
                    self.update(ui, Message::ClearSelection);
                } else {
                    self.parts.header.toolbar.clear_search(ui);
                    self.update(ui, Message::Filter(String::new()));
                }
                self.parts.files.focus(ui);
            }
            Message::Filter(filter) => {
                let open = &mut self.tabs[self.current].open;
                if open.filter != filter {
                    open.filter(filter);
                    self.parts.files.refill(ui, open);
                    self.show_selection(ui);
                }
            }
            Message::FocusFilter => self.parts.header.toolbar.focus_search(ui),
            Message::FocusFiles if self.cursor().is_none() => self.step(ui, Step::First, false),
            Message::FocusFiles => self.parts.files.focus(ui),
            files => self.work(ui, files),
        }
    }

    fn press(&mut self, ui: &mut Ui, index: Option<usize>, press: PressEvent) {
        let open = &self.tabs[self.current].open;
        let held = press.modifiers;
        if press.button == PointerButton::Secondary {
            match index {
                Some(index) => {
                    let entry = open.order.get(index);
                    if !entry.is_some_and(|&entry| open.selection.contains(entry)) {
                        self.pick(ui, index, Pick::Only);
                    }
                }
                None => self.update(ui, Message::ClearSelection),
            }
            return self.open_file_menu(ui, press.pos);
        }
        match index {
            Some(index) if held.shift => {
                self.pick(ui, index, Pick::Range { keep: held.command });
            }
            Some(index) if held.command => self.pick(ui, index, Pick::Toggle),
            Some(index) => {
                self.pick(ui, index, Pick::Only);
                if press.count == 2 {
                    self.open_selected(ui);
                }
            }
            None if held.shift || held.command => {}
            None => self.update(ui, Message::ClearSelection),
        }
    }

    fn pick(&mut self, ui: &mut Ui, index: usize, pick: Pick) {
        let open = &mut self.tabs[self.current].open;
        let Some(&entry) = open.order.get(index) else {
            return;
        };
        match pick {
            Pick::Only => open.selection.only(&open.entries, entry),
            Pick::Toggle => open.selection.toggle(&open.entries, entry),
            Pick::Range { keep } => {
                let anchor = open
                    .selection
                    .anchor
                    .and_then(|a| open.index_of(a))
                    .unwrap_or(index);
                let range = &open.order[anchor.min(index)..=anchor.max(index)];
                open.selection.range(&open.entries, range, entry, keep);
            }
        }
        self.show_selection(ui);
    }

    fn step(&mut self, ui: &mut Ui, step: Step, extend: bool) {
        let start = self.tabs[self.current].open.start(step);
        let Some(index) = self.parts.files.stepped(start, step) else {
            return;
        };
        self.pick(
            ui,
            index,
            if extend {
                Pick::Range { keep: false }
            } else {
                Pick::Only
            },
        );
        self.parts.files.reveal(ui, index);
        self.parts.files.focus(ui);
    }

    fn open_file_menu(&mut self, ui: &mut Ui, at: organza::Point) {
        let open = &self.tabs[self.current].open;
        let kit = &self.parts.kit;
        let menu = if open.selection.count() > 0 {
            menus::files(&kit.inbox)
        } else {
            menus::folder(&kit.inbox)
        };
        kit.menus.open_menu(ui, at, menu);
    }

    fn close_overlays(&mut self, ui: &mut Ui) {
        self.close_panel(ui);
        for overlay in ui.overlays() {
            ui.close_overlay(overlay);
        }
    }

    fn close_panel(&mut self, ui: &mut Ui) {
        if let Some(panel) = self.panel.take() {
            ui.close_overlay(panel.node);
        }
    }

    fn leave_tab(&mut self, ui: &Ui) {
        self.tabs[self.current].open.offset = self.parts.files.offset(ui);
    }

    fn close_tab(&mut self, ui: &mut Ui, index: usize) {
        if self.tabs.len() < 2 || index >= self.tabs.len() {
            return;
        }
        let front = index == self.current;
        self.hold_tab(ui);
        self.tabs.remove(index);
        if index < self.current || self.current == self.tabs.len() {
            self.current -= 1;
        }
        if front {
            self.show_tab(ui);
        } else {
            self.show_tabs(ui);
            // The button that was pressed went with its tab.
            if ui.focused().is_none() {
                self.parts.files.focus(ui);
            }
        }
    }

    /// Shows the whole state on parts that were just mounted.
    fn show_all(&mut self, ui: &mut Ui) {
        self.parts.files.restyle(ui, &self.files);
        self.size_pictures(ui);
        self.show_beside(ui);
        self.show_tab(ui);
        self.show_update(ui);
    }

    fn show_beside(&mut self, ui: &mut Ui) {
        let seen = self.cursor_in_view(ui);
        self.hold_tab(ui);
        self.beside = Beside::new(&self.view, self.size);
        self.dress(ui);
        let Beside {
            sidebar,
            details,
            wide,
        } = self.beside;
        self.parts.sidebar.show(ui, sidebar);
        self.parts
            .header
            .strip
            .offer_sidebar(ui, !self.view.sidebar);
        self.parts.details.show(ui, details);
        self.show_view(ui);
        self.parts.header.toolbar.fit(ui, wide);
        self.parts.status.fit(ui, wide);
        self.show_path(ui);
        self.show_selection(ui);
        self.reveal(ui, seen);
    }

    /// Gives the top of the window the look that goes with the sidebar.
    fn dress(&mut self, ui: &mut Ui) {
        let (searches, focused) = (
            self.parts.header.toolbar.is_searching(ui),
            ui.focused().is_some(),
        );
        if self.parts.header.look() != self.beside.look() {
            // It hangs on a button that goes.
            self.close_panel(ui);
            self.parts.header.dress(ui, self.beside.look());
            self.show_tabs(ui);
            self.show_steps(ui);
            let open = &self.tabs[self.current].open;
            self.parts.header.toolbar.show_search(ui, open);
            if searches {
                self.parts.header.toolbar.focus_search(ui);
            } else if focused && ui.focused().is_none() {
                self.parts.files.focus(ui);
            }
        }
        self.parts.status.dress(ui, self.beside.look());
        self.leave_room(ui);
    }

    /// Leaves the buttons of macOS free.
    fn leave_room(&self, ui: &mut Ui) {
        self.parts.sidebar.leave_room(ui);
        self.parts.header.strip.leave_room(ui);
    }

    /// The tile the arrow keys start from.
    fn cursor(&self) -> Option<usize> {
        self.tabs[self.current].open.cursor()
    }

    /// The tile of the selected file, when it is one.
    fn single(&self) -> Option<usize> {
        let open = &self.tabs[self.current].open;
        open.selection.single().and_then(|i| open.index_of(i))
    }

    fn cursor_in_view(&self, ui: &Ui) -> Option<usize> {
        let files = &self.parts.files;
        self.cursor().filter(|&index| files.shows(ui, index))
    }

    fn reveal(&mut self, ui: &mut Ui, index: Option<usize>) {
        if let Some(index) = index {
            self.parts.files.reveal(ui, index);
        }
    }

    fn show_path(&self, ui: &mut Ui) {
        let trail = &self.tabs[self.current].open.trail;
        self.parts
            .header
            .toolbar
            .show_path(ui, trail, self.beside.wide);
    }

    /// Shows the tab in front as it was left.
    fn show_tab(&mut self, ui: &mut Ui) {
        let open = &mut self.tabs[self.current].open;
        open.sort(self.files.sort);
        let offset = open.offset;
        self.show_folder(
            ui,
            Arrival {
                offset,
                cursor: None,
            },
        );
        self.list_again();
    }

    /// Keeps the tab in front in view through the change that follows, unless
    /// the user has scrolled away from it.
    fn hold_tab(&mut self, ui: &Ui) {
        self.tabs_moved |= self.parts.header.strip.shows(ui, self.current);
    }

    fn show_tabs(&self, ui: &mut Ui) {
        let labels: Vec<&str> = self.tabs.iter().map(|tab| tab.open.label()).collect();
        self.parts.header.strip.show(ui, &labels, self.current);
    }

    fn show_folder(&mut self, ui: &mut Ui, arrival: Arrival) {
        self.tabs_moved = true;
        self.show_tabs(ui);
        self.show_path(ui);
        self.show_steps(ui);
        let open = &self.tabs[self.current].open;
        self.parts.header.toolbar.show_search(ui, open);
        self.parts.sidebar.mark(ui, open.path());
        self.parts.files.refill(ui, open);
        self.parts.files.scroll_to(ui, arrival.offset);
        self.reveal(ui, arrival.cursor);
        self.parts.files.focus(ui);
        // The pictures of another folder go.
        self.thumbs.clear(ui);
        self.preview.clear(ui);
        self.show_selection(ui);
    }

    fn show_steps(&self, ui: &mut Ui) {
        let tab = &self.tabs[self.current];
        let (back, forward) = (tab.next(Travel::Back), tab.next(Travel::Forward));
        let toolbar = &self.parts.header.toolbar;
        toolbar.show_steps(ui, back.is_some(), forward.is_some());
    }

    /// Shows the files in another way.
    fn restyle(&mut self, ui: &mut Ui, view: FileView) {
        if view == self.files {
            return;
        }
        if view.mode != self.files.mode {
            // The rows of the list have no pictures.
            self.thumbs.clear(ui);
        }
        self.files = view;
        self.parts.files.restyle(ui, &self.files);
        self.size_pictures(ui);
        self.reveal(ui, self.single());
        self.show_view(ui);
        self.show_options(ui);
    }

    fn show_view(&self, ui: &mut Ui) {
        let toolbar = &self.parts.header.toolbar;
        toolbar.show_view(ui, self.files.mode, self.view.details);
    }

    fn show_options(&self, ui: &mut Ui) {
        if let Some(panel) = &self.panel {
            panel.show(ui, &self.files);
        }
    }

    /// Has the pictures made as large as this view and this screen show them.
    fn size_pictures(&mut self, ui: &Ui) {
        let scale = ui.scale();
        let pixels = |(w, h): (f32, f32)| ((w * scale) as u32, (h * scale) as u32);
        self.thumbs.resize(pixels(files::picture(self.files.icon)));
        self.preview.resize(pixels(details::PICTURE));
    }

    fn show_status(&self, ui: &mut Ui) {
        let tab = &self.tabs[self.current];
        let mut says = self.jobs.say();
        if let Some(why) = &tab.trouble {
            // Work that goes on can be stopped all the same.
            let stop = says.and_then(|(_, offer)| offer.filter(|o| *o == Offer::Stop));
            says = Some((why, stop));
        }
        self.parts.status.show(ui, &tab.open, says);
    }

    fn show_selection(&mut self, ui: &mut Ui) {
        let open = &self.tabs[self.current].open;
        self.parts.files.mark(ui, open);
        let shown = open
            .selection
            .single()
            .filter(|&i| self.beside.details && has_picture(open, i));
        self.preview.want(ui, shown);
        self.parts.details.select(ui, open, &self.preview);
        self.show_status(ui);
    }
}

/// Whether the host is asked for a picture of the entry.
fn has_picture(open: &Open, entry: u32) -> bool {
    let file = open.entries.get(entry as usize);
    !file.folder && is_picture(file.name)
}

impl App for Window {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        if self.size != ui.viewport() {
            let seen = self.cursor_in_view(ui);
            self.size = ui.viewport();
            self.hold_tab(ui);
            if Beside::new(&self.view, self.size) != self.beside {
                self.show_beside(ui);
            }
            self.reveal(ui, seen);
        }
        if self.buttons != ui.window_buttons() {
            self.buttons = ui.window_buttons();
            self.hold_tab(ui);
            self.leave_room(ui);
        }
        if self.scale != ui.scale() {
            self.scale = ui.scale();
            self.size_pictures(ui);
        }
        self.hear(ui);
        self.settle_dialog(ui);
        let open = &self.tabs[self.current].open;
        if self.parts.files.settle(ui, open, &self.files, &self.thumbs)
            && self.files.mode == Mode::Grid
        {
            let near = self.parts.files.near(open).iter().copied();
            self.thumbs.want(ui, near.filter(|&i| has_picture(open, i)));
        }
        // The tabs were laid out with the files just now.
        if std::mem::take(&mut self.tabs_moved) {
            self.parts.header.strip.reveal(ui, self.current);
        }
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let Some(message) = for_key(key) else {
            return false;
        };
        // A press before the key may have opened something.
        self.hear(ui);
        if message == Message::CloseThisTab && self.tabs.len() == 1 {
            // The last tab goes with the window. On macOS the menu of the system closes it.
            if !MAC {
                ui.close_window();
            }
            return !MAC;
        }
        // What is open above the window has the keyboard. The View panel shows
        // the keys of the views, so they work there.
        let view = matches!(message, Message::Show(_)) && self.panel.is_some();
        if view || ui.overlays().is_empty() {
            self.inbox.send(ui, message);
            // Now, so that what is typed right after Command-F is in the search.
            self.hear(ui);
        }
        true
    }
}
