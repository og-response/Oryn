//! The window: it holds the state, changes it when a message comes, and tells
//! the parts that show what changed.

use std::collections::VecDeque;

use organza::{App, FrameInfo, Key, NodeId, PointerButton, PressEvent, Size, Ui, div};

use crate::details::{self, Details};
use crate::files::{Files, thumb};
use crate::folder::{Arrival, Folder, Place, Tab, Travel};
use crate::icons::Icons;
use crate::kind::is_picture;
use crate::kit::{Kit, page};
use crate::message::{Inbox, Message, Step, for_key};
use crate::panels::{Item, ViewPanel, open_menu};
use crate::pictures::{Picture, PictureRequest, PictureTicket, Pictures};
use crate::sidebar::{self, PlaceGroup, Sidebar};
use crate::status::Status;
use crate::strip::Strip;
use crate::toolbar::Toolbar;
use crate::view::{ICON, Mode, View};

/// The least width that the files get. What stands beside them gives way.
const FILES: f32 = 480.;

/// A folder the host should list. It answers with [`Window::listed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRequest {
    pub ticket: u32,
    pub place: Place,
}

/// Oryn's window. The host runs its frames, takes its requests after each one
/// and brings the answers back.
pub struct Window {
    icons: Icons,
    inbox: Inbox,
    places: Vec<PlaceGroup>,
    view: View,
    parts: Parts,
    tabs: Vec<Tab>,
    current: usize,
    /// The number of the last listing or set of pictures asked for.
    ticket: u32,
    lists: VecDeque<ListRequest>,
    thumbs: Pictures,
    preview: Pictures,
    panel: Option<Panel>,
    /// The size of the window at the last frame.
    size: Size,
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

/// The parts of the window that show the state.
struct Parts {
    kit: Kit,
    root: Option<NodeId>,
    sidebar: Sidebar,
    strip: Strip,
    toolbar: Toolbar,
    files: Files,
    details: Details,
    status: Status,
}

enum Panel {
    View(Box<ViewPanel>),
    Menu(NodeId),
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
    fn mount(ui: &mut Ui, kit: Kit, places: &[PlaceGroup]) -> Parts {
        let mut parts = Parts {
            root: None,
            sidebar: Sidebar::new(kit.clone()),
            strip: Strip::new(kit.clone()),
            toolbar: Toolbar::new(kit.clone()),
            files: Files::new(kit.clone()),
            details: Details::new(kit.clone()),
            status: Status::new(kit.clone()),
            kit,
        };
        let middle = div()
            .flex_1()
            .min_h_0()
            .flex_row()
            .child(parts.files.el())
            .child(parts.details.el());
        let main = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .child(parts.strip.el())
            .child(parts.toolbar.el())
            .child(middle)
            .child(parts.status.el());
        let (keys, buttons) = (parts.kit.inbox.clone(), parts.kit.inbox.clone());
        let page = page(&parts.kit.colors)
            .child(parts.sidebar.el(places))
            .child(main)
            // Organza ends the focus with Escape, so the page has to hear it first.
            .on_key(move |ui, _, key| {
                let escape = key.name == "escape";
                if escape {
                    keys.send(ui, Message::Escape);
                }
                escape
            })
            .on_press(move |ui, _, press| {
                let message = match press.button {
                    PointerButton::Back => Message::Back,
                    PointerButton::Forward => Message::Forward,
                    _ => return false,
                };
                buttons.send(ui, message);
                true
            });
        parts.root = ui.append(ui.root(), page);
        parts
    }
}

impl Window {
    /// Builds the window in an empty page. It shows nothing until [`Window::visit`].
    pub fn new(ui: &mut Ui, places: Vec<PlaceGroup>, view: View) -> Window {
        let (icons, inbox) = (Icons::new(ui), Inbox::default());
        let view = View {
            icon: view.icon.clamp(ICON.0, ICON.1),
            ..view
        };
        let kit = Kit::new(view.theme, icons.clone(), inbox.clone());
        let mut window = Window {
            parts: Parts::mount(ui, kit, &places),
            icons,
            inbox,
            places,
            view,
            tabs: vec![Tab::default()],
            current: 0,
            ticket: 0,
            lists: VecDeque::new(),
            thumbs: Pictures::new(),
            preview: Pictures::new(),
            panel: None,
            size: ui.viewport(),
            beside: Beside::default(),
        };
        window.show_all(ui);
        window
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// Changes how everything looks. Another theme builds the window again.
    pub fn set_view(&mut self, ui: &mut Ui, view: View) {
        self.close_panel(ui);
        let offset = self.parts.files.offset(ui);
        self.view = View {
            icon: view.icon.clamp(ICON.0, ICON.1),
            ..view
        };
        if let Some(root) = self.parts.root {
            ui.remove(root);
        }
        let kit = Kit::new(view.theme, self.icons.clone(), self.inbox.clone());
        self.parts = Parts::mount(ui, kit, &self.places);
        self.tabs[self.current].open.offset = offset;
        self.show_all(ui);
    }

    /// Goes to the folder at `path`.
    pub fn visit(&mut self, path: impl Into<String>) {
        self.ask(Place::At(path.into()), Travel::To);
    }

    /// The next folder to list.
    pub fn next_list(&mut self) -> Option<ListRequest> {
        self.lists.pop_front()
    }

    /// The next picture to make. Ask only when there is room to make it: what
    /// has left the view by then is not asked for.
    pub fn next_picture(&mut self) -> Option<PictureRequest> {
        let (ticket, (width, height)) = self.preview.next().or_else(|| self.thumbs.next())?;
        let open = &self.tabs[self.current].open;
        Some(PictureRequest {
            ticket,
            folder: open.path().into(),
            file: open.entries.get(ticket.entry as usize).name.into(),
            width,
            height,
        })
    }

    /// Brings the answer to a [`ListRequest`]: the folder, or why it cannot be shown.
    pub fn listed(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        let Some(index) = self.tabs.iter().position(|t| t.is_waiting_for(ticket)) else {
            return;
        };
        let front = index == self.current;
        let tab = &mut self.tabs[index];
        let offset = if front {
            self.parts.files.offset(ui)
        } else {
            tab.open.offset
        };
        match tab.arrive(folder, self.view.sort, offset) {
            Some(arrival) if front => self.show_folder(ui, arrival),
            Some(arrival) => {
                self.tabs[index].open.offset = arrival.offset;
                self.show_tabs(ui);
            }
            None => self.show_status(ui),
        }
    }

    /// Brings the answer to a [`PictureRequest`]. Without a picture the file keeps its symbol.
    pub fn pictured(&mut self, ui: &mut Ui, ticket: PictureTicket, picture: Option<Picture>) {
        let open = &self.tabs[self.current].open;
        if self.thumbs.is(ticket.set) {
            if self.thumbs.arrived(ui, ticket, picture) {
                self.parts
                    .files
                    .show_picture(ui, open, ticket.entry, &self.thumbs);
            }
        } else if self.preview.arrived(ui, ticket, picture) {
            self.parts
                .details
                .show_picture(ui, &self.preview, ticket.entry);
        }
    }

    fn ask(&mut self, place: Place, travel: Travel) {
        self.ticket += 1;
        self.tabs[self.current].waits_for(self.ticket, travel);
        self.lists.push_back(ListRequest {
            ticket: self.ticket,
            place,
        });
    }

    fn travel(&mut self, travel: Travel) {
        if let Some(place) = self.tabs[self.current].next(travel) {
            self.ask(place, travel);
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
            Message::Show(mode) => {
                self.view.mode = mode;
                self.restyle(ui);
                self.parts.toolbar.show_view(ui, &self.view);
            }
            Message::RowHeight(row) => {
                self.view.row = row;
                self.restyle(ui);
            }
            Message::IconSize(size) => {
                self.view.icon = size.clamp(ICON.0, ICON.1);
                self.restyle(ui);
            }
            Message::Sort(key) => {
                self.view.sort = self.view.sort.clicked(key);
                self.tabs[self.current].open.sort(self.view.sort);
                self.parts.files.show_titles(ui, &self.view);
                self.parts.files.refill();
                self.show_options(ui);
            }
            Message::ToggleSidebar => {
                self.view.sidebar = !self.view.sidebar;
                self.show_beside(ui);
            }
            Message::ToggleDetails => {
                self.view.details = !self.view.details;
                self.show_beside(ui);
                self.show_selection(ui);
            }
            Message::ToggleViewPanel => {
                let button = self.parts.toolbar.view_button();
                self.close_panel(ui);
                let panel = ViewPanel::open(ui, &self.parts.kit, button, &self.view);
                self.panel = Some(Panel::View(Box::new(panel)));
            }
            Message::ClosePanel => self.close_panel(ui),
            Message::Press(press) => self.press(ui, press),
            Message::PressTile(node) => {
                if let Some(index) = self.parts.files.tile_of(node) {
                    self.pick(ui, index, Pick::Only);
                }
            }
            Message::Step { step, extend } => self.step(ui, step, extend),
            Message::Open => self.open_selected(),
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
            Message::Escape if self.panel.is_some() => self.close_panel(ui),
            Message::Escape => {
                if self.tabs[self.current].open.filter.is_empty() {
                    self.update(ui, Message::ClearSelection);
                } else {
                    self.parts.toolbar.clear_search(ui);
                    self.update(ui, Message::Filter(String::new()));
                }
                self.parts.files.focus(ui);
            }
            Message::Filter(filter) => {
                let open = &mut self.tabs[self.current].open;
                if open.filter != filter {
                    open.filter(filter);
                    self.parts.files.refill();
                    self.show_selection(ui);
                }
            }
            Message::FocusFilter => self.parts.toolbar.focus_search(ui),
        }
    }

    fn press(&mut self, ui: &mut Ui, press: PressEvent) {
        let open = &mut self.tabs[self.current].open;
        let index = self.parts.files.tile_at(press.local, open.order.len());
        let held = press.modifiers;
        if press.button == PointerButton::Secondary {
            match index {
                Some(index) if !open.selection.contains(open.order[index]) => {
                    self.pick(ui, index, Pick::Only);
                }
                Some(_) => {}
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
                    self.open_selected();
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
        let open = &self.tabs[self.current].open;
        let from = open
            .selection
            .cursor
            .and_then(|cursor| open.index_of(cursor));
        let Some(index) = self.parts.files.stepped(from, step, open.order.len()) else {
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
        self.parts
            .files
            .reveal(ui, &self.tabs[self.current].open, &self.view, index);
        self.parts.files.focus(ui);
    }

    /// Opens the selected folder. Files do not open yet.
    fn open_selected(&mut self) {
        let open = &self.tabs[self.current].open;
        let Some(entry) = open
            .selection
            .single()
            .map(|i| open.entries.get(i as usize))
        else {
            return;
        };
        if entry.folder {
            let place = Place::Inside {
                parent: open.path().into(),
                name: entry.name.into(),
            };
            self.ask(place, Travel::To);
        }
    }

    fn open_file_menu(&mut self, ui: &mut Ui, at: organza::Point) {
        use Item::{Act, Danger, Line};
        let open = &self.tabs[self.current].open;
        let single = open
            .selection
            .single()
            .map(|i| open.entries.get(i as usize));
        let (label, items) = if open.selection.count() > 0 {
            let opens = single.filter(|file| file.folder).map(|_| Message::Open);
            let items = vec![
                Act("Open", "↩", opens),
                Act("Quick View", "F3", None),
                Line,
                Act("Copy to…", "F5", None),
                Act("Move to…", "F6", None),
                Act("Add to Shelf", "", None),
                Line,
                Act("Rename", "F2", None),
                Act("Compress", "", None),
                Line,
                Danger("Move to Trash", "F8"),
                Line,
                Act("All commands", "⌘P", None),
            ];
            ("Selected files", items)
        } else {
            let items = vec![
                Act("New folder", "F7", None),
                Act("Open in Terminal", "F9", None),
                Line,
                Act("List", "⌘1", Some(Message::Show(Mode::List))),
                Act("Grid", "⌘2", Some(Message::Show(Mode::Grid))),
                Act("Select all", "⌘A", Some(Message::SelectAll)),
                Line,
                Act("Search everywhere", "⇧⌘F", None),
                Act("All commands", "⌘P", None),
            ];
            ("Folder", items)
        };
        self.close_panel(ui);
        self.panel = Some(Panel::Menu(open_menu(
            ui,
            &self.parts.kit,
            label,
            at,
            &items,
        )));
    }

    fn close_panel(&mut self, ui: &mut Ui) {
        match self.panel.take() {
            Some(Panel::View(panel)) => ui.close_overlay(panel.node),
            Some(Panel::Menu(menu)) => ui.close_overlay(menu),
            None => {}
        }
    }

    fn leave_tab(&mut self, ui: &Ui) {
        self.tabs[self.current].open.offset = self.parts.files.offset(ui);
    }

    fn close_tab(&mut self, ui: &mut Ui, index: usize) {
        if self.tabs.len() < 2 || index >= self.tabs.len() {
            return;
        }
        self.leave_tab(ui);
        self.tabs.remove(index);
        if index < self.current || self.current == self.tabs.len() {
            self.current -= 1;
        }
        self.show_tab(ui);
    }

    /// Shows the whole state on parts that were just mounted.
    fn show_all(&mut self, ui: &mut Ui) {
        self.parts.files.restyle(ui, &self.view);
        self.show_beside(ui);
        self.show_tab(ui);
    }

    /// What the view asks for beside the files, as far as there is room.
    fn room(&self) -> Beside {
        let room = self.size.w - FILES;
        let sidebar = self.view.sidebar && room >= sidebar::WIDTH;
        let taken = if sidebar { sidebar::WIDTH } else { 0. };
        let wide = room - taken >= details::WIDTH;
        Beside {
            sidebar,
            details: self.view.details && wide,
            wide,
        }
    }

    fn show_beside(&mut self, ui: &mut Ui) {
        self.beside = self.room();
        let Beside {
            sidebar,
            details,
            wide,
        } = self.beside;
        self.parts.sidebar.show(ui, sidebar);
        self.parts.strip.offer_sidebar(ui, !self.view.sidebar);
        self.parts.details.show(ui, details);
        self.parts.toolbar.show_view(ui, &self.view);
        self.parts.toolbar.fit(ui, wide);
        self.parts.status.fit(ui, wide);
        self.show_path(ui);
    }

    fn show_path(&self, ui: &mut Ui) {
        let trail = &self.tabs[self.current].open.trail;
        self.parts.toolbar.show_path(ui, trail, self.beside.wide);
    }

    /// Shows the tab in front as it was left.
    fn show_tab(&mut self, ui: &mut Ui) {
        let open = &mut self.tabs[self.current].open;
        open.sort(self.view.sort);
        let offset = open.offset;
        self.show_folder(
            ui,
            Arrival {
                offset,
                cursor: None,
            },
        );
    }

    fn show_tabs(&self, ui: &mut Ui) {
        let labels: Vec<&str> = self.tabs.iter().map(|tab| tab.open.label()).collect();
        self.parts.strip.show(ui, &labels, self.current);
    }

    fn show_folder(&mut self, ui: &mut Ui, arrival: Arrival) {
        self.show_tabs(ui);
        self.show_path(ui);
        let tab = &self.tabs[self.current];
        let (back, forward) = (tab.next(Travel::Back), tab.next(Travel::Forward));
        let toolbar = &self.parts.toolbar;
        toolbar.show_steps(ui, back.is_some(), forward.is_some());
        toolbar.show_search(ui, &tab.open);
        self.parts.sidebar.mark(ui, tab.open.path());
        self.parts.files.refill();
        self.parts
            .files
            .scroll_to(ui, &tab.open, &self.view, arrival.offset);
        if let Some(index) = arrival.cursor {
            self.parts.files.reveal(ui, &tab.open, &self.view, index);
        }
        self.parts.files.focus(ui);
        self.restart_pictures(ui);
        self.show_selection(ui);
    }

    /// Shows the files with the options of the view as they are now.
    fn restyle(&mut self, ui: &mut Ui) {
        self.parts.files.restyle(ui, &self.view);
        self.restart_pictures(ui);
        self.show_options(ui);
    }

    fn show_options(&self, ui: &mut Ui) {
        if let Some(Panel::View(panel)) = &self.panel {
            panel.show(ui, &self.view);
        }
    }

    /// Lets go of the pictures of another folder.
    fn restart_pictures(&mut self, ui: &mut Ui) {
        self.ticket += 2;
        let pixels = |(w, h): (f32, f32)| ((w * ui.scale()) as u32, (h * ui.scale()) as u32);
        let frame = thumb(self.view.icon);
        let (thumb, preview) = (
            pixels((frame.width, frame.height)),
            pixels(details::PICTURE),
        );
        self.thumbs.restart(ui, self.ticket - 1, thumb);
        self.preview.restart(ui, self.ticket, preview);
    }

    fn show_status(&self, ui: &mut Ui) {
        let tab = &self.tabs[self.current];
        self.parts
            .status
            .show(ui, &tab.open, tab.trouble.as_deref());
    }

    fn show_selection(&mut self, ui: &mut Ui) {
        self.tabs[self.current].trouble = None;
        let open = &self.tabs[self.current].open;
        self.parts.files.mark(ui, open);
        let shown = open
            .selection
            .single()
            .filter(|&i| self.beside.details && is_picture(open.entries.get(i as usize).name));
        self.preview.want(ui, shown);
        self.parts.details.select(ui, open, &self.preview);
        self.show_status(ui);
    }
}

impl App for Window {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        if self.size != ui.viewport() {
            // A panel stands where its button or the pointer was.
            self.size = ui.viewport();
            self.close_panel(ui);
            if self.room() != self.beside {
                self.show_beside(ui);
                self.show_selection(ui);
            }
        }
        while let Some(message) = self.inbox.next() {
            self.update(ui, message);
        }
        let open = &self.tabs[self.current].open;
        if self.parts.files.settle(ui, open, &self.view, &self.thumbs)
            && self.view.mode == Mode::Grid
        {
            let near = self.parts.files.near(open).iter().copied();
            let file = |i: &u32| open.entries.get(*i as usize);
            self.thumbs.want(
                ui,
                near.filter(|i| !file(i).folder && is_picture(file(i).name)),
            );
        }
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let message = for_key(key).filter(|message| {
            // The last tab goes with the window, by the menu of the system.
            !matches!(message, Message::CloseThisTab) || self.tabs.len() > 1
        });
        let used = message.is_some();
        if let Some(message) = message {
            self.inbox.send(ui, message);
        }
        used
    }
}
