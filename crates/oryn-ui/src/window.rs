mod carry;
mod closed;
mod columns;
mod commands;
mod edit;
mod git;
mod jobs;
mod jump;
mod menu;
mod pane;
mod path;
mod pinned;
mod properties;
mod quick;
mod saved;
mod search;
mod select;
mod server;
mod steps;
mod tags;
mod terminal;
mod together;
mod utility;

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;

use organza::{
    App, FrameInfo, Glass, Image, Key, NodeId, PointerButton, PressEvent, Rect, Size, Slot, Ui, div,
};
use oryn_words::{Language, tr};

use crate::backdrop::Scene;
use crate::carry::Marks;
use crate::details::{self, Details};
use crate::extras::{ExtraButton, Extras, Ready};
use crate::files::{Files, Stand};
use crate::folder::{Arrival, Folder, Open, Place, Seek, Tab, Travel};
use crate::folder_views::FolderViews;
use crate::header::{Header, Look};
use crate::icons::Icons;
use crate::kind::{archive_stem, is_app, is_picture};
use crate::kit::{Kit, at, page};
use crate::location::Location;
use crate::menus;
use crate::message::{Inbox, Message, Step, for_key};
use crate::palette::Palette;
use crate::panels::ViewPanel;
use crate::pictures::{PictureRequest, PictureTicket, Pictures};
use crate::programs::OwnCommand;
use crate::saved::KnownSearch;
use crate::server::Reply;
use crate::settings::{Removal, Setting, Settings, ToolbarPlace};
use crate::settings_panel::{Held, Section, SettingsPanel};
use crate::shelf::Shelf;
use crate::shortcuts::Keymap;
use crate::sidebar::{self, PlaceGroup, Sidebar};
use crate::status::{Offers, Status};
use crate::strip::Label;
use crate::system::{MAC, folded};
use crate::tags::{Tags, TagsPanel};
use crate::terminal::Drawer;
use crate::theme::Backdrop;
use crate::title_bar::{Captions, TitleBar};
use crate::toolbar::{self, PathBar};
use crate::tools;
use crate::view::{FileView, ICON, OtherPane, View};
use crate::work::Work;
use carry::Carry;
use edit::Then;
use jobs::Jobs;
pub use jobs::Unfinished;
use jump::Word;
use menu::{Above, Takes};
use pane::{Pane, Pick};
use path::TypedPath;
use quick::Quick;
use steps::Hold;
use together::Sync;

const FILES: f32 = 480.;
const PANE: f32 = 440.;
const WORDS: f32 = 1040.;
const KEYS: f32 = 900.;
const KEYS_WIDTH: f32 = 140.;
const EXTRAS: f32 = 660.;
const DATES: f32 = 640.;
const PATH_STEP: f32 = 40.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRequest {
    pub ticket: u32,
    pub place: Place,
    pub again: bool,
    pub beside: bool,
    /// What the user said to the question about its server, if there was one. See
    /// [`Window::ask_about_server`].
    pub reply: Option<Reply>,
}

#[derive(Default)]
struct Lists {
    ticket: u32,
    waiting: VecDeque<ListRequest>,
    entered: VecDeque<String>,
}

impl Lists {
    fn ask(&mut self, tab: &mut Tab, place: Place, travel: Travel) {
        self.ticket += 1;
        tab.asked = place.location();
        tab.waits_for(self.ticket, travel);
        self.waiting.push_back(ListRequest {
            ticket: self.ticket,
            place,
            again: false,
            beside: false,
            reply: None,
        });
    }

    fn ask_beside(&mut self, place: Place, again: bool) -> u32 {
        self.ticket += 1;
        self.waiting.push_back(ListRequest {
            ticket: self.ticket,
            place,
            again,
            beside: true,
            reply: None,
        });
        self.ticket
    }

    fn ask_again(&mut self, tab: &mut Tab) {
        if let Some(path) = tab.again().cloned() {
            self.ask(tab, Place::At(path), Travel::Stay);
            if let Some(request) = self.waiting.back_mut() {
                request.again = true;
            }
        }
    }
}

pub struct Window {
    icons: Icons,
    inbox: Inbox,
    places: Vec<PlaceGroup>,
    shelf: Shelf,
    views: FolderViews,
    tags: Tags,
    view: View,
    parts: Parts,
    pane: Pane,
    other: Option<Pane>,
    two: bool,
    right: bool,
    tabs_moved: bool,
    typed: Option<TypedPath>,
    lists: Lists,
    preview: Pictures,
    scene: Scene,
    panel: Option<ViewPanel>,
    tags_panel: Option<TagsPanel>,
    above: Option<Above>,
    palette_takes: Option<Takes>,
    settings: Settings,
    settings_panel: Option<SettingsPanel>,
    section: Section,
    jobs: Jobs,
    carry: Carry,
    quick: Option<Quick>,
    palette: Option<Palette>,
    programs: Vec<OwnCommand>,
    searches: Vec<KnownSearch>,
    pins_aside: Vec<String>,
    hold: Option<Hold>,
    word: Word,
    sync: Option<Sync>,
    running: Vec<(u64, String)>,
    drawer: Drawer,
    size: Size,
    scale: f32,
    buttons: Option<Rect>,
    beside: Beside,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Beside {
    toolbar: ToolbarPlace,
    extras: Extras,
    keys: bool,
    two: bool,
    paths: Option<f32>,
    sidebar: bool,
    details: bool,
    two_fit: bool,
    sidebar_fit: bool,
    details_fit: bool,
    wide: bool,
    word: bool,
    dates: bool,
}

impl Beside {
    fn new(view: &View, settings: &Settings, two: bool, size: Size) -> Beside {
        let toolbar = settings.toolbar;
        let gap = view.layout.gap();
        let column = tools::column(toolbar, settings.shortcuts);
        let two_fit = size.w - column >= 2. * PANE;
        let two = two && two_fit;
        let files = if two { 2. * PANE } else { FILES };
        let sidebar_fit = size.w - column - files >= sidebar::WIDTH;
        let sidebar = view.sidebar && sidebar_fit;
        let main = size.w - if sidebar { sidebar::WIDTH } else { 0. };
        let details_fit = main - column - files >= details::WIDTH;
        let details = view.details && details_fit;
        let facts = if details { details::WIDTH } else { 0. };
        let shown = [sidebar, details, two, true].map(usize::from);
        let gaps = (1 + shown.iter().sum::<usize>()) as f32 * gap;
        let room = main - column - facts - gaps;
        let pane = if two { room / 2. } else { room };
        let paths = two && settings.pane_paths;
        let top = toolbar == ToolbarPlace::Top;
        let mut extras = settings.extras;
        if top && main < EXTRAS + extras.width(false) {
            extras = Extras::default();
        }
        let keys = settings.shortcuts && (!top || main >= KEYS + extras.width(true));
        let words = WORDS + extras.width(keys) + if keys { KEYS_WIDTH } else { 0. };
        Beside {
            toolbar,
            extras,
            keys,
            two,
            paths: paths.then_some((pane / PATH_STEP).floor() * PATH_STEP),
            sidebar,
            details,
            two_fit,
            sidebar_fit,
            details_fit,
            wide: main - FILES >= details::WIDTH,
            word: match toolbar {
                ToolbarPlace::Top => main >= words,
                ToolbarPlace::Bottom => true,
                ToolbarPlace::Left | ToolbarPlace::Right => false,
            },
            dates: pane >= DATES,
        }
    }

    fn look(self, kit: &Kit) -> Look {
        if self.sidebar && !kit.soft {
            Look::Plain
        } else {
            Look::Capsules
        }
    }
}

struct Parts {
    kit: Kit,
    root: Option<NodeId>,
    middle: Slot,
    keyboard: Rc<Cell<Option<NodeId>>>,
    passed: Rc<Cell<Option<NodeId>>>,
    sidebar: Sidebar,
    header: Header,
    details: Details,
    status: Status,
    marks: Marks,
}

impl Parts {
    fn mount(
        ui: &mut Ui,
        kit: Kit,
        places: &[PlaceGroup],
        beside: &Beside,
        drawer: &mut Drawer,
    ) -> Parts {
        let mut sidebar = Sidebar::new(kit.clone());
        let mut header = Header::new(kit.clone(), beside.look(&kit));
        let details = Details::new(kit.clone());
        let status = Status::new(kit.clone());
        let marks = Marks::default();
        let middle = Slot::default();
        let gap = kit.layout.gap();
        let main = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .child(header.el())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex_row()
                    .px(gap)
                    .child(header.tools.spot(ToolbarPlace::Left))
                    .child(
                        div()
                            .slot(&middle)
                            .flex_1()
                            .min_w_0()
                            .flex_row()
                            .gap(gap)
                            .child(details.el()),
                    )
                    .child(header.tools.spot(ToolbarPlace::Right)),
            )
            .child(drawer.el(&kit))
            .child(header.tools.spot(ToolbarPlace::Bottom))
            .child(status.el());
        let (keys, buttons) = (kit.inbox.clone(), kit.inbox.clone());
        let keyboard: Rc<Cell<Option<NodeId>>> = Rc::default();
        let (escape_to, press_to) = (keyboard.clone(), keyboard.clone());
        let passed: Rc<Cell<Option<NodeId>>> = Rc::default();
        let passes = passed.clone();
        let search = header.search.clone();
        let edge = div().absolute().left(0.).top(0.).w_full().h(gap);
        let mut ground = page(&kit.colors);
        if kit.backdrop == Backdrop::Glass {
            ground = ground.glass(Glass::Window);
        }
        if kit.soft && kit.is_islands() && kit.backdrop == Backdrop::None {
            ground = ground
                .relative()
                .child(kit.menus.ambient_light(kit.colors.fill));
        }
        let page = ground
            .child(kit.captions.moves_window(edge))
            .child(sidebar.el(places))
            .child(main)
            .children(marks.els(&kit))
            .on_key(move |ui, _, key| {
                let escape = key.name == "escape";
                if escape {
                    let searches = ui.focused().is_some() && ui.focused() == search.get();
                    escape_to.get().inspect(|&files| ui.focus(files));
                    let leaves = if searches {
                        Message::LeaveFilter
                    } else {
                        Message::Escape
                    };
                    keys.send(ui, leaves);
                }
                let passes = passes.get().filter(|_| key.name == "tab");
                if let Some(files) = passes {
                    ui.set_disabled(files, true);
                    if key.shift {
                        ui.focus_previous();
                    } else {
                        ui.focus_next();
                    }
                    ui.set_disabled(files, false);
                }
                escape || passes.is_some()
            })
            .on_press(move |ui, _, press| {
                let message = match press.button {
                    PointerButton::Back => Message::Back,
                    PointerButton::Forward => Message::Forward,
                    _ => {
                        if ui.focused_input().is_none() {
                            press_to.get().inspect(|&files| ui.focus(files));
                        }
                        return false;
                    }
                };
                buttons.send(ui, message);
                true
            });
        let root = ui.append(ui.root(), page);
        sidebar.show_meters(ui);
        (header.tools).dress(ui, beside.look(&kit), beside.toolbar, beside.extras);
        Parts {
            root,
            middle,
            keyboard,
            passed,
            sidebar,
            header,
            details,
            status,
            marks,
            kit,
        }
    }

    fn mount_files(&self, ui: &mut Ui, index: usize) -> Files {
        let (kit, middle) = (self.kit.clone(), at(&self.middle));
        Files::mount(ui, kit, middle, index)
    }
}

impl Window {
    pub fn new(ui: &mut Ui, places: Vec<PlaceGroup>, view: View, files: FileView) -> Window {
        Window::with_title_bar(ui, TitleBar::HERE, places, view, files)
    }

    pub fn with_title_bar(
        ui: &mut Ui,
        bar: TitleBar,
        places: Vec<PlaceGroup>,
        view: View,
        files: FileView,
    ) -> Window {
        let (icons, inbox) = (Icons::new(ui), Inbox::default());
        let kit = Kit::new(
            view.skin(),
            icons.clone(),
            inbox.clone(),
            Keymap::default(),
            Captions::new(bar, ui.window_maximized()),
        );
        let views = FolderViews::default();
        let settings = Settings::default();
        let beside = Beside::new(&view, &settings, false, ui.viewport());
        let mut drawer = Drawer::default();
        let parts = Parts::mount(ui, kit, &places, &beside, &mut drawer);
        let mut window = Window {
            pane: Pane::new(parts.mount_files(ui, 0), files, views.clone()),
            views,
            other: None,
            two: false,
            right: false,
            parts,
            icons,
            inbox,
            places,
            shelf: Shelf::default(),
            tags: Tags::default(),
            view,
            tabs_moved: true,
            typed: None,
            lists: Lists::default(),
            preview: Pictures::default(),
            scene: Scene::default(),
            panel: None,
            tags_panel: None,
            above: None,
            palette_takes: None,
            settings,
            settings_panel: None,
            section: Section::default(),
            jobs: Jobs::default(),
            carry: Carry::default(),
            quick: None,
            palette: None,
            programs: Vec::new(),
            running: Vec::new(),
            searches: Vec::new(),
            pins_aside: Vec::new(),
            hold: None,
            word: Word::default(),
            sync: None,
            drawer,
            size: ui.viewport(),
            scale: ui.scale(),
            buttons: ui.window_buttons(),
            beside,
        };
        window.show_all(ui);
        window.show_scene(ui);
        window
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn file_view(&self) -> FileView {
        self.pane.common_view()
    }

    pub fn folder_views(&self) -> FolderViews {
        self.views.clone()
    }

    pub fn set_folder_views(&mut self, views: FolderViews) {
        for pane in self.panes_mut() {
            pane.share_views(views.clone());
        }
        self.views = views;
    }

    pub fn other(&self) -> Option<OtherPane> {
        let other = self.other.as_ref()?;
        Some(OtherPane {
            shown: self.two,
            right: !self.right,
            files: other.common_view(),
            folder: other.tab().path().and_then(Location::here).map(Into::into),
        })
    }

    pub fn open_other(&mut self, ui: &mut Ui, other: OtherPane) {
        let Some(path) = other.folder.filter(|_| self.other.is_none()) else {
            return;
        };
        self.right = !other.right;
        let files = FileView {
            folders: self.settings.folders,
            ..other.files
        };
        self.add_pane(ui, files, path.into());
        self.two = other.shown;
        self.show_beside(ui);
    }

    pub fn set_places(&mut self, ui: &mut Ui, places: Vec<PlaceGroup>) {
        let places = self.shelf.beside(places);
        if places != self.places {
            let focused = ui.focused().is_some();
            self.parts.sidebar.change(ui, &self.places, &places);
            self.places = places;
            self.mark_place(ui);
            if focused && ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
    }

    pub fn set_settings(&mut self, ui: &mut Ui, settings: Settings, trouble: Option<&str>) {
        let before = std::mem::replace(&mut self.settings, settings);
        ui.set_zoom(self.settings.scale.zoom());
        self.look_again(ui, &before);
        self.show_scene(ui);
        let folders = self.settings.folders;
        self.panes_mut()
            .for_each(|pane| pane.put_folders(ui, folders));
        self.parts.status.offer_trash(ui, self.settings.removal);
        if self.fits_beside() != self.beside {
            self.show_beside(ui);
        }
        match (&mut self.settings_panel, trouble) {
            (Some(panel), _) => panel.show(ui, &self.settings, trouble),
            (None, Some(why)) => self.say(ui, why),
            (None, None) => {}
        }
    }

    fn tell_of_setting(&mut self, ui: &mut Ui, words: String) {
        if let Some(panel) = &mut self.settings_panel {
            return panel.show(ui, &self.settings, Some(&words));
        }
        self.jobs.tell(words);
        self.show_status(ui);
    }

    fn change(&mut self, ui: &mut Ui, setting: Setting) {
        let mut settings = self.settings.clone();
        settings.apply(&setting);
        self.jobs.ask(Work::Set(setting));
        self.set_settings(ui, settings, None);
    }

    fn look_again(&mut self, ui: &mut Ui, before: &Settings) {
        let skin = self.settings.skin();
        let view = if skin == before.skin() {
            self.view
        } else {
            self.view.with(skin)
        };
        let speaks = self.settings.speaks();
        let held = if speaks != Language::spoken() {
            Held::Language
        } else if view.accent != self.view.accent {
            Held::Accent
        } else if view.layout != self.view.layout {
            Held::Layout
        } else if view.backdrop != self.view.backdrop {
            Held::Backdrop
        } else if view != self.view {
            Held::Theme
        } else {
            return;
        };
        speaks.speak();
        let searches = self.settings_panel.as_ref().map(|panel| panel.searches);
        self.set_view(ui, view);
        if let Some(searches) = searches {
            self.show_settings(ui, searches).focus(ui, held);
        }
    }

    fn show_scene(&mut self, ui: &mut Ui) {
        ui.set_dark_glass(self.view.theme.is_dark());
        let (page, picture) = (self.parts.root, &self.settings.picture);
        self.scene.set(ui, page, self.view.skin(), picture);
    }

    fn choose_backdrop(&mut self, ui: &mut Ui) {
        if let Some(panel) = &mut self.settings_panel {
            panel.show_backdrop_again(ui, &self.settings);
        }
        self.jobs.ticket += 1;
        self.jobs.picture = Some(self.jobs.ticket);
        let folder = Path::new(&self.settings.picture).parent();
        let start = folder.map(|folder| folder.to_string_lossy().into_owned());
        let start = start.or_else(|| self.path().map(String::from));
        self.jobs.ask(Work::ChooseFile {
            ticket: self.jobs.ticket,
            title: tr!("A picture for the window").into(),
            start: start.unwrap_or_default(),
        });
    }

    fn show_settings(&mut self, ui: &mut Ui, searches: bool) -> &SettingsPanel {
        let (kit, settings) = (&self.parts.kit, &self.settings);
        let panel = SettingsPanel::open(ui, kit, settings, self.section, searches);
        self.settings_panel.insert(panel)
    }

    pub fn set_comparers(&mut self, ui: &mut Ui, comparers: Vec<String>) {
        self.settings.comparers = Some(comparers);
        if let Some(panel) = &mut self.settings_panel {
            panel.show_compare(ui, &self.settings);
        }
    }

    pub fn set_openers(&mut self, openers: Vec<String>) {
        self.settings.openers = openers;
    }

    pub fn set_view(&mut self, ui: &mut Ui, view: View) {
        self.close_panel(ui);
        self.close_tags(ui);
        self.close_settings(ui);
        self.close_quick(ui);
        self.close_palette(ui);
        self.cancel_all(ui);
        self.close_path(ui);
        self.pane.leave_tab(ui);
        self.pane.columns.clear(ui);
        if let Some(other) = &mut self.other {
            other.stand(ui, Stand::Hidden);
        }
        self.view = view;
        let captions = Captions::new(self.parts.kit.captions.bar(), ui.window_maximized());
        if let Some(root) = self.parts.root {
            ui.remove(root);
        }
        let kit = Kit::new(
            view.skin(),
            self.icons.clone(),
            self.inbox.clone(),
            self.parts.kit.keys.clone(),
            captions,
        );
        let beside = self.fits_beside();
        self.parts = Parts::mount(ui, kit, &self.places, &beside, &mut self.drawer);
        self.drawer.come_back(ui, &self.parts.kit);
        self.pane.files = self.parts.mount_files(ui, 0);
        if let Some(other) = &mut self.other {
            other.files = self.parts.mount_files(ui, usize::from(!self.right));
        }
        self.show_all(ui);
        self.show_scene(ui);
    }

    pub fn visit(&mut self, path: impl Into<Location>) {
        let path = path.into();
        let tab = self.pane.tab_mut();
        tab.trouble = None;
        let travel = if *tab.open.path() == path {
            Travel::Stay
        } else {
            Travel::To
        };
        self.ask_for(Place::At(path), travel);
    }

    pub fn path(&self) -> Option<&str> {
        self.pane.tab().path().and_then(Location::here)
    }

    pub fn folders(&self) -> impl Iterator<Item = &str> {
        let shown = self.panes().filter(|pane| pane.shown);
        shown.flat_map(|pane| {
            let tabs = pane.tabs.iter().filter_map(Tab::listed);
            tabs.chain(pane.columns.paths())
        })
    }

    fn panes(&self) -> impl Iterator<Item = &Pane> {
        std::iter::once(&self.pane).chain(&self.other)
    }

    fn panes_mut(&mut self) -> impl Iterator<Item = &mut Pane> {
        std::iter::once(&mut self.pane).chain(&mut self.other)
    }

    pub fn changed(&mut self, path: &str) {
        self.panes_mut().for_each(|pane| pane.changed(path));
        self.list_again();
        self.list_again_beside();
    }

    pub fn next_list(&mut self) -> Option<ListRequest> {
        self.lists.waiting.pop_front()
    }

    pub fn next_entered(&mut self) -> Option<String> {
        self.lists.entered.pop_front()
    }

    pub fn next_picture(&mut self) -> Option<PictureRequest> {
        let ticket = PictureTicket(self.lists.ticket + 1);
        let pixels = (self.size.w * self.scale, self.size.h * self.scale);
        let preview = self.preview.next(ticket);
        let preview = preview.map(|next| picture_request(ticket, self.pane.open(), next));
        let preview = preview.or_else(|| self.scene.next(pixels, ticket));
        let mut panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        let request = preview.or_else(|| panes.find_map(|pane| pane.next_picture(ticket)))?;
        self.lists.ticket += 1;
        Some(request)
    }

    pub fn listed(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        self.hear(ui);
        if folder.is_err() {
            self.keep_tried_tab(ticket);
        }
        self.take_listing(ui, ticket, folder);
    }

    fn take_listing(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        let mut panes = self.panes_mut();
        if let Some(pane) = panes.find(|pane| pane.columns.waits_for(ticket)) {
            return pane.column_listed(ui, ticket, folder);
        }
        drop(panes);
        self.jobs.trying.retain(|(tried, _)| *tried != ticket);
        let trouble = folder.as_ref().err().cloned();
        self.called(ui, ticket, trouble);
        let Some((index, travel)) = self.pane.waiting(ticket) else {
            return self.listed_beside(ui, ticket, folder);
        };
        if travel == Travel::Stay {
            self.refresh(ui, index, folder);
            return self.list_again();
        }
        let front = index == self.pane.current;
        let picks = self.pane.tabs[index].picks.clone();
        let arrival = self.pane.arrive(ui, index, folder);
        if arrival.is_none() && self.seek_above(false, index) {
            return;
        }
        let seek = self.pane.tabs[index].seek.take();
        self.tell_found(seek);
        self.show_options(ui);
        match arrival {
            Some(arrival) if front => {
                if let Some(name) = picks.filter(|_| arrival.cursor.is_none()) {
                    self.jobs
                        .tell(tr!("{name} is not in this folder any more", name = name));
                }
                self.show_folder(ui, arrival);
                self.list_made();
            }
            Some(_) => {
                self.hold_tab(ui);
                self.show_tabs(ui);
                self.show_status(ui);
            }
            None => {
                self.show_steps(ui);
                self.show_status(ui);
                self.list_again();
            }
        }
    }

    fn listed_beside(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        let Some(other) = &mut self.other else {
            return;
        };
        let Some((index, travel)) = other.waiting(ticket) else {
            return;
        };
        let in_view = other.shown && index == other.current;
        if travel == Travel::Stay {
            other.refresh(ui, index, folder);
            if in_view {
                self.select_made_beside(ui);
            }
        } else if let Some(arrival) = other.arrive(ui, index, folder) {
            let seek = other.tabs[index].seek.take();
            if in_view {
                other.show_folder(ui, arrival);
                self.show_path_beside(ui);
                self.list_made();
            }
            self.tell_found(seek);
            self.show_status(ui);
        } else if !self.seek_above(true, index) {
            self.stays_apart(ui, index);
        }
        self.list_again_beside();
    }

    fn refresh(&mut self, ui: &mut Ui, index: usize, folder: Result<Folder, String>) {
        let moves = self.pane.refresh(ui, index, folder);
        if index != self.pane.current {
            return;
        }
        let Some(moves) = moves else {
            self.show_status(ui);
            return self.select_made(ui);
        };
        let entries = &self.pane.open().entries;
        self.preview
            .carry(ui, |entry| moves.to_same(entry, entries));
        self.show_selection(ui);
        self.select_made(ui);
        self.renew_tags_panel(ui);
        self.quick_again(ui);
    }

    pub fn pictured(&mut self, ui: &mut Ui, ticket: PictureTicket, picture: Option<Image>) {
        let picture = picture.as_ref();
        let page = self.parts.root;
        if let Some(made) = self.scene.arrived(ui, page, ticket, picture) {
            if !made {
                let name = self.scene.name();
                let words = tr!("{name} cannot be shown behind the files", name = name);
                self.tell_of_setting(ui, words);
            }
            return;
        }
        if self
            .panes_mut()
            .any(|pane| pane.pictured(ui, ticket, picture))
        {
            return;
        }
        if let Some(entry) = self.preview.arrived(ui, ticket, picture) {
            self.parts.details.show_picture(ui, &self.preview, entry);
        }
    }

    fn ask_for(&mut self, place: Place, travel: Travel) {
        if self.pane.open().is_results() {
            return;
        }
        self.typed.iter_mut().for_each(TypedPath::overtake);
        self.lists.ask(self.pane.tab_mut(), place, travel);
    }

    fn go_to(&mut self, ui: &mut Ui, place: Place) {
        if self.pane.open().is_results() {
            self.open_beside_results(ui, place, None);
        } else if !self.enter_shown(ui, &place.location()) {
            self.ask_for(place, Travel::To);
        }
    }

    fn list_again(&mut self) {
        self.lists.ask_again(self.pane.tab_mut());
    }

    fn list_again_beside(&mut self) {
        if let Some(other) = self.other.as_mut().filter(|other| other.shown) {
            self.lists.ask_again(other.tab_mut());
        }
    }

    fn travel(&mut self, travel: Travel) {
        if let Some(place) = self.pane.tab().next(travel) {
            self.ask_for(place, travel);
        }
    }

    fn hear(&mut self, ui: &mut Ui) {
        self.check_above(ui);
        while let Some(message) = self.inbox.next() {
            let Some(message) = self.of_menu(message) else {
                continue;
            };
            if message.is_new() {
                let trouble = self.pane.tab_mut().trouble.take();
                if self.jobs.go_on() || trouble.is_some() {
                    self.show_status(ui);
                }
            }
            self.settle_path(ui, Some(&message));
            self.update(ui, message);
            self.check_above(ui);
        }
        self.forget_closed(ui);
        self.settle_path(ui, None);
        if self.pane.tab().calls().is_some() {
            self.show_status(ui);
        }
        if let Some(panel) = &mut self.settings_panel {
            panel.renew_menu(ui, &self.settings);
        }
        if self.focus_is_beside(ui) {
            self.switch_pane(ui);
        }
        self.follow_focus(ui);
        if ui.focused().is_none() && ui.overlays().is_empty() {
            self.pane.files.focus(ui);
        }
    }

    fn focus_is_beside(&self, ui: &Ui) -> bool {
        let other = self.other.as_ref().filter(|other| other.shown);
        other.is_some_and(|other| other.files.has_focus(ui))
    }

    fn activate(&mut self, ui: &mut Ui, list: NodeId) -> bool {
        let other = self.other.as_ref().filter(|other| other.shown);
        if other.is_some_and(|other| other.has_list(list)) {
            self.switch_pane(ui);
        }
        if self.pane.has_column(list) {
            self.enter_column(ui, list);
        }
        self.pane.files.list() == list
    }

    fn switch_pane(&mut self, ui: &mut Ui) {
        if !self.other.as_ref().is_some_and(|other| other.shown) {
            return;
        }
        self.close_path(ui);
        if let Some(other) = &mut self.other {
            std::mem::swap(&mut self.pane, other);
        }
        self.right = !self.right;
        self.show_panes(ui);
        self.tabs_moved = true;
        self.show_around(ui);
        if self.beside.paths.is_none() {
            self.show_path(ui);
        }
        self.show_view(ui);
        self.show_selection(ui);
        if ui.focused().is_none() || self.focus_is_beside(ui) {
            self.pane.files.focus(ui);
        }
    }

    fn toggle_panes(&mut self, ui: &mut Ui) {
        let path = self.pane.open().root().clone();
        let why = if self.two {
            None
        } else if !self.beside.two_fit {
            Some(tr!("The window is too narrow for two panes"))
        } else if self.other.is_none() && path.is_nowhere() {
            Some(tr!("Two panes need an open folder"))
        } else {
            None
        };
        if let Some(why) = why {
            self.jobs.tell(why.into());
            return self.show_status(ui);
        }
        if self.other.is_none() {
            self.add_pane(ui, self.pane.common_view(), path);
        }
        self.two = !self.two;
        self.show_beside(ui);
    }

    fn add_pane(&mut self, ui: &mut Ui, view: FileView, path: Location) {
        let files = self.parts.mount_files(ui, usize::from(!self.right));
        let mut pane = Pane::new(files, view, self.views.clone());
        pane.files.restyle(ui, &pane.view);
        pane.size_pictures(ui);
        pane.stand(ui, Stand::Hidden);
        self.lists.ask(pane.tab_mut(), Place::At(path), Travel::To);
        pane.bring_pins(std::mem::take(&mut self.pins_aside));
        self.other = Some(pane);
    }

    fn update(&mut self, ui: &mut Ui, message: Message) {
        if self.refuses(ui, &message) {
            return;
        }
        let view = self.pane.view;
        match message {
            Message::Visit(path) if self.pane.open().is_results() => {
                self.go_to(ui, Place::At(path));
            }
            Message::Visit(path) if self.enter_shown(ui, &path) => {}
            Message::Visit(path) => self.visit(path),
            Message::Back => self.travel(Travel::Back),
            Message::Forward => self.travel(Travel::Forward),
            Message::HoldStep(held) => self.hold_step(ui, held),
            Message::ListSteps(travel) => self.list_steps(ui, travel),
            Message::GoSteps(travel, count) => self.go_steps(travel, count),
            Message::Up => {
                let open = self.pane.open();
                let up = if open.is_results() { 1 } else { 2 };
                let trail = &open.trail;
                if let Some(above) = trail.len().checked_sub(up).map(|i| trail[i].path.clone()) {
                    self.go_to(ui, Place::At(above));
                }
            }
            Message::NewTab => {
                let path = self.pane.open().root().clone();
                if path.is_nowhere() {
                    return;
                }
                self.pane.add_tab(ui);
                self.visit(path);
                self.show_tab(ui);
            }
            Message::InPane(list, message) => {
                if self.activate(ui, list) {
                    self.update(ui, *message);
                }
            }
            Message::PickTab(index) => self.bring_to_front(ui, index),
            Message::CloseTab(index) => self.close_tab(ui, index),
            Message::CloseThisTab => self.close_tab(ui, self.pane.current),
            Message::ReopenTab => self.reopen_tab(ui),
            Message::OnTab(index, act) => self.act_on_tab(ui, index, act),
            Message::TabMenu { index, at } => self.open_tab_menu(ui, index, at),
            Message::Show(mode) => self.restyle(ui, FileView { mode, ..view }),
            Message::RowHeight(row) => self.restyle(ui, FileView { row, ..view }),
            Message::IconSize(size) => {
                let icon = size.clamp(ICON.0, ICON.1);
                self.restyle(ui, FileView { icon, ..view });
            }
            Message::TogglePanes => self.toggle_panes(ui),
            Message::Activate(list) => {
                self.activate(ui, list);
            }
            Message::ToggleTerminal => self.toggle_terminal(ui),
            Message::TerminalEnded(why) => self.terminal_ended(ui, why),
            Message::SwitchPane => self.switch_pane(ui),
            Message::SwapPanes => self.swap_panes(ui),
            Message::SyncPanes => self.toggle_sync(ui),
            Message::Sort(key) => {
                self.pane.sort(ui, key);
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
            Message::ToggleHidden => self.show_hidden(ui, !view.hidden),
            Message::ToggleGroups => self.show_groups(ui, !view.groups),
            Message::OwnView(own) => self.own_view(ui, own),
            Message::AskFacts(at) => {
                let at = at.unwrap_or_else(|| self.pane.files.titles_at(ui));
                let menu = menus::facts(&self.parts.kit, view.facts);
                self.open_menu(ui, at, menu, Takes::View(self.right));
            }
            Message::TurnFact(fact) => self.pane.turn_fact(ui, fact),
            Message::ToggleOwnView => self.own_view(ui, !self.pane.has_own_view()),
            Message::TurnGroup(group) => {
                self.pane.turn_group(ui, group);
                self.show_selection(ui);
            }
            Message::ToggleFavourite(folder) => self.toggle_favourite(ui, folder),
            Message::PlaceMenu { path, at } => {
                let menu = menus::place(&self.parts.kit, path);
                self.open_menu(ui, at, menu, Takes::Own);
            }
            Message::ToggleViewPanel => {
                let button = self.parts.header.tools.view_anchor();
                self.close_panel(ui);
                self.panel = Some(ViewPanel::open(ui, &self.parts.kit, button, &view));
                self.show_options(ui);
            }
            Message::ClosePanel => self.close_panel(ui),
            Message::OpenTags(at) => self.open_tags(ui, at),
            Message::CloseTags => self.close_tags(ui),
            Message::ToggleTag(tag) => self.toggle_tag(tag),
            Message::OpenSettings => {
                self.close_settings(ui);
                self.close_path(ui);
                let searches = self.parts.header.toolbar.is_searching(ui);
                self.show_settings(ui, searches);
                self.jobs.ask(Work::FindComparers);
            }
            Message::CloseSettings => self.close_settings(ui),
            Message::Section(section) => {
                self.section = section;
                if let Some(panel) = &self.settings_panel {
                    panel.turn_to(ui, section);
                }
            }
            Message::Set(setting) => self.change(ui, setting),
            Message::ChooseBackdrop => self.choose_backdrop(ui),
            Message::Turn(turn) => {
                if let Some(setting) = self.settings.turned(turn) {
                    self.change(ui, setting);
                }
            }
            Message::CompareWith(with) => {
                if let Some(panel) = &mut self.settings_panel {
                    panel.leave_command();
                }
                self.change(ui, Setting::Compare(with));
            }
            Message::OwnCommand => {
                if let Some(panel) = &mut self.settings_panel {
                    panel.ask_for_command(ui, &self.settings);
                }
            }
            Message::TypeCommand => {
                if let Some(panel) = &self.settings_panel {
                    panel.show_command(ui);
                }
            }
            Message::KeepCommand => {
                if let Some(with) = self.settings_panel.as_ref().and_then(|p| p.command(ui)) {
                    self.jobs.ask(Work::Set(Setting::Compare(with)));
                }
            }
            Message::TypeEditor => {
                if let Some(panel) = &self.settings_panel {
                    panel.show_editor(ui);
                }
            }
            Message::KeepEditor => {
                if let Some(line) = self.settings_panel.as_ref().and_then(|p| p.editor(ui)) {
                    self.jobs.ask(Work::Set(Setting::Editor(line)));
                }
            }
            Message::OpenPalette { folders } => self.open_palette(ui, folders),
            Message::InPalette(message) => self.in_palette(ui, message),
            Message::OpenShortcuts => self.open_shortcuts(ui),
            Message::OpenOwnCommands => self.open_programs(ui),
            Message::EditTags(edit) => self.edit_tags(ui, edit),
            Message::ChooseTags => {
                let files = ui.bounds(self.pane.files.root()).unwrap_or_default();
                self.open_tags(ui, files.center());
            }
            Message::Speak(language) => self.jobs.ask(Work::Set(Setting::Language(language))),
            Message::Press { tile, press, held } => {
                let index = self.pane.files.tiles.tile_at(tile, press.local);
                self.press(ui, index, press, held);
            }
            Message::Grab => self.grab(),
            Message::Release => self.release(ui),
            Message::Carry(at) => self.carry(ui, at),
            Message::CarryOut => self.carry_out(ui),
            Message::Over(goal) => self.carry_over(goal),
            Message::PutDown { goal, moves } => self.put_down(ui, &goal, moves),
            Message::TakeIn { goal, files } => self.take_in(ui, &goal, files),
            Message::Step { step, extend } => self.step(ui, step, extend),
            Message::QuickView => self.open_quick(ui),
            Message::CloseQuickView => self.leave_edit(ui, Then::Close),
            Message::QuickStep { forward } => self.quick_step(ui, forward),
            Message::QuickWay(way) => self.quick_way(ui, way),
            Message::QuickScroll(reach) => self.quick_scroll(ui, reach),
            Message::QuickOpen => self.quick_open(ui),
            Message::Quick(act) => self.quick_act(ui, act),
            Message::QuickEdit(edit) => self.quick_edit(ui, edit),
            Message::SelectAll
            | Message::ClearSelection
            | Message::InvertSelection
            | Message::SelectExtension
            | Message::AskMask { .. }
            | Message::MarkFile => self.select(ui, message),
            Message::Escape if self.has_dialog() => self.cancel(ui),
            Message::Escape if !ui.overlays().is_empty() => self.close_overlays(ui),
            Message::Escape | Message::GiveUp if self.pane.tab().calls().is_some() => {
                let ticket = self.pane.tab().ticket();
                ticket.inspect(|&ticket| self.give_up(ui, ticket));
            }
            Message::GiveUp => {}
            Message::Escape if self.typed.is_some() => self.leave_path(ui),
            Message::Escape | Message::LeaveFilter => {
                if self.pane.open().filter.is_empty() {
                    self.update(ui, Message::ClearSelection);
                } else {
                    self.parts.header.toolbar.clear_search(ui);
                    self.update(ui, Message::Filter(String::new()));
                }
                self.pane.files.focus(ui);
            }
            Message::Filter(filter) => {
                if self.pane.filter(ui, filter) {
                    self.show_selection(ui);
                }
            }
            Message::FocusFilter => self.parts.header.toolbar.focus_search(ui),
            Message::FocusFiles if self.pane.cursor().is_none() => {
                self.step(ui, Step::First, false)
            }
            Message::FocusFiles => self.pane.files.focus(ui),
            Message::TypePath => self.type_path(ui),
            Message::RetypePath => self.retype_path(ui),
            Message::GoToPath => self.go_to_path(ui),
            Message::StopSearch => self.stop_search(ui),
            Message::Saved(act) => self.act_on_saved(ui, act),
            files => self.work(ui, files),
        }
    }

    fn press(&mut self, ui: &mut Ui, index: Option<usize>, press: PressEvent, held: bool) {
        let open = self.pane.open();
        let keys = press.modifiers;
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
            Some(index) => self.press_tile(ui, index, press, held),
            None if keys.shift || keys.command => {}
            None => self.update(ui, Message::ClearSelection),
        }
    }

    fn pick(&mut self, ui: &mut Ui, index: usize, pick: Pick) {
        if self.pane.pick(index, pick) {
            self.show_selection(ui);
        }
    }

    fn step(&mut self, ui: &mut Ui, step: Step, extend: bool) {
        self.pane.columns.go_on();
        let aside = matches!(step, Step::Left | Step::Right) && !extend;
        if aside && self.pane.in_columns() {
            return self.step_aside(ui, step);
        }
        let Some(index) = self.pane.stepped(step) else {
            return;
        };
        let marking = self.pane.open().selection.is_marking();
        self.pick(
            ui,
            index,
            match (extend, marking) {
                (true, _) => Pick::Range { keep: marking },
                (false, true) => Pick::Go,
                (false, false) => Pick::Only,
            },
        );
        self.pane.reveal(ui, Some(index));
        self.pane.files.focus(ui);
        self.say_cursor(ui);
    }

    fn open_file_menu(&mut self, ui: &mut Ui, at: organza::Point) {
        let open = self.pane.open();
        let kit = &self.parts.kit;
        let folder = selected_folder(open);
        let favourite = |place: &Place| self.favourite(place).is_some();
        let count = open.selection.count();
        let compares = open.archive.is_none() && self.two_files().is_some();
        let menu = if open.is_far() {
            let location = open.path().clone();
            menus::on_server(kit, location, folder.is_some(), self.pane.view.hidden)
        } else if open.is_results() && count == 0 {
            let saves = self.can(&Message::Saved(crate::saved::SavedAct::Save));
            menus::beside_results(kit, saves)
        } else if open.archive.is_some() && count > 0 {
            menus::packed(kit)
        } else if count > 0 {
            let tags = (!self.tags.list().is_empty()).then_some(at);
            let folder = folder.as_ref().map(favourite);
            let state = menus::FilesState {
                favourite: folder,
                two: compares,
                files: self.can(&Message::OpenWith),
                leads: self.can(&Message::ShowTarget),
                several: count > 1 && self.can(&Message::Gather),
                archives: jobs::are_archives(open),
                sealed: jobs::are_sealed(open),
                history: self.can(&Message::OpenHistory),
                single: self.can(&Message::SplitFile),
                parts: self.can(&Message::JoinFiles),
                pictures: self.can(&Message::RemakePictures),
                tags,
                trashes: self.settings.removal != Removal::ForGood,
                found: open.is_results() && count == 1,
            };
            menus::files(kit, state)
        } else {
            let favourite = open
                .takes_files()
                .then(|| favourite(&Place::At(open.path().clone())));
            menus::folder(
                kit,
                menus::FolderState {
                    favourite,
                    hidden: self.pane.view.hidden,
                    counts: open.sizes.is_counting(),
                    git: open.git.is_some(),
                },
            )
        };
        self.open_menu(ui, at, menu, self.takes_files(compares));
    }

    fn favourite(&self, folder: &Place) -> Option<&Location> {
        let folder = folded(folder.location().here()?);
        let mut places = self.places.iter().flat_map(|group| &group.places);
        let same = |path: &str| Path::new(&folded(path)) == Path::new(&folder);
        let place = places.find(|place| place.pinned && place.path.here().is_some_and(same));
        place.map(|place| &place.path)
    }

    fn toggle_favourite(&mut self, ui: &mut Ui, folder: Option<Place>) {
        let open = self.pane.open();
        let is_folder = open.is_here() && open.is_folder();
        let here = || is_folder.then(|| Place::At(open.path().clone()));
        let Some(folder) = folder.or_else(|| selected_folder(open)).or_else(here) else {
            if open.is_results() {
                self.jobs
                    .tell(tr!("Select one folder for the Favourites").into());
                self.show_status(ui);
            }
            return;
        };
        let work = match self.favourite(&folder) {
            Some(path) => Work::Pin {
                folder: Place::At(path.clone()),
                on: false,
            },
            None => Work::Pin { folder, on: true },
        };
        self.jobs.ask(work);
    }

    fn close_overlays(&mut self, ui: &mut Ui) {
        self.close_palette(ui);
        self.close_panel(ui);
        self.close_tags(ui);
        self.close_settings(ui);
        self.close_quick(ui);
        for overlay in ui.overlays() {
            ui.close_overlay(overlay);
        }
    }

    fn close_panel(&mut self, ui: &mut Ui) {
        if let Some(panel) = self.panel.take() {
            ui.close_overlay(panel.node);
        }
    }

    fn close_settings(&mut self, ui: &mut Ui) {
        if let Some(panel) = self.settings_panel.take() {
            ui.close_overlay(panel.node);
            if ui.focused().is_none() {
                if panel.searches {
                    self.parts.header.toolbar.focus_search(ui);
                } else {
                    self.pane.files.focus(ui);
                }
            }
        }
    }

    fn bring_to_front(&mut self, ui: &mut Ui, index: usize) {
        if index != self.pane.current && index < self.pane.tabs.len() {
            self.pane.leave_tab(ui);
            self.pane.current = index;
            self.show_tab(ui);
        }
    }

    fn close_tab(&mut self, ui: &mut Ui, index: usize) {
        if self.pane.tabs.len() < 2 || index >= self.pane.tabs.len() {
            return;
        }
        if self.pane.is_pinned(index) {
            return self.tell_pinned(ui);
        }
        let front = index == self.pane.current;
        self.hold_tab(ui);
        self.pane.leave_tab(ui);
        self.pane.remove_tab(index);
        if front {
            self.show_tab(ui);
        } else {
            self.show_tabs(ui);
            if ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
    }

    fn show_all(&mut self, ui: &mut Ui) {
        for pane in self.panes_mut() {
            pane.files.restyle(ui, &pane.view);
        }
        self.size_pictures(ui);
        self.show_beside(ui);
        self.show_tab(ui);
        self.show_update(ui);
        self.show_terminal(ui);
        self.parts.status.offer_trash(ui, self.settings.removal);
    }

    fn fits_beside(&self) -> Beside {
        Beside::new(&self.view, &self.settings, self.two, self.size)
    }

    fn show_beside(&mut self, ui: &mut Ui) {
        let (seen, focused) = (self.cursors_in_view(ui), ui.focused().is_some());
        let typed = self.typed.as_ref().map(|typed| typed.text(ui));
        self.hold_tab(ui);
        self.beside = self.fits_beside();
        let comes = (self.other.as_ref()).is_some_and(|other| self.beside.two && !other.shown);
        self.show_panes(ui);
        self.dress(ui);
        let Beside {
            toolbar: place,
            keys,
            paths,
            sidebar,
            details,
            two_fit,
            sidebar_fit,
            details_fit,
            wide,
            word,
            ..
        } = self.beside;
        self.parts.sidebar.show(ui, sidebar);
        self.parts
            .header
            .strip
            .offer_sidebar(ui, sidebar_fit && !self.view.sidebar);
        self.parts.details.show(ui, details);
        self.show_view(ui);
        let Header { toolbar, tools, .. } = &self.parts.header;
        let narrower = two_fit && !word && place == ToolbarPlace::Top;
        toolbar.fit(ui, wide, narrower, keys, paths.is_some());
        tools.fit(ui, word, keys, two_fit, details_fit);
        self.parts.status.fit(ui, wide);
        if let Some((text, selected)) = typed {
            self.keep_typing(ui, &text, selected);
        }
        self.show_path(ui);
        self.show_path_beside(ui);
        self.show_selection(ui);
        self.reveal(ui, seen);
        if let Some(other) = self.other.as_mut().filter(|_| comes) {
            let arrival = other.come_back();
            other.show_folder(ui, arrival);
            other.tabs.iter_mut().for_each(Tab::went_stale);
            self.list_again_beside();
        }
        if focused && ui.focused().is_none() {
            self.pane.files.focus(ui);
        }
    }

    fn show_panes(&mut self, ui: &mut Ui) {
        let (two, right) = (self.beside.two, self.right);
        let stand = |right, active, alone| match two {
            true => Stand::Beside { right, active },
            false => alone,
        };
        self.pane.stand(ui, stand(right, true, Stand::Alone));
        if let Some(other) = &mut self.other {
            other.stand(ui, stand(!right, false, Stand::Hidden));
        }
        let Beside {
            dates,
            paths,
            details,
            ..
        } = self.beside;
        let look = self.beside.look(&self.parts.kit);
        for pane in self.panes_mut() {
            pane.files.fit(dates);
            pane.tell_facts(!details);
            pane.files.offer_path(ui, paths.is_some(), look);
        }
        self.parts.keyboard.set(Some(self.pane.files.list()));
        let beside = self.other.as_ref().filter(|other| other.shown);
        (self.parts.passed).set(beside.map(|other| other.files.root()));
    }

    fn cursors_in_view(&self, ui: &Ui) -> Vec<Option<usize>> {
        self.panes().map(|pane| pane.cursor_in_view(ui)).collect()
    }

    fn reveal(&mut self, ui: &mut Ui, seen: Vec<Option<usize>>) {
        for (pane, index) in self.panes_mut().zip(seen) {
            pane.reveal(ui, index);
        }
    }

    fn dress(&mut self, ui: &mut Ui) {
        let (searches, focused) = (
            self.parts.header.toolbar.is_searching(ui),
            ui.focused().is_some(),
        );
        let Beside {
            toolbar: place,
            extras,
            ..
        } = self.beside;
        let look = self.beside.look(&self.parts.kit);
        let other_look = self.parts.header.look() != look;
        let moves = other_look || !self.parts.header.tools.stands(place, extras);
        if moves {
            self.close_panel(ui);
        }
        if other_look {
            self.parts.header.dress(ui, look);
            self.show_tabs(ui);
            self.show_steps(ui);
            let open = self.pane.open();
            self.parts.header.toolbar.show_search(ui, open);
            if searches {
                self.parts.header.toolbar.focus_search(ui);
            } else if focused && ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
        if moves {
            self.parts.header.tools.dress(ui, look, place, extras);
        }
        self.parts.status.dress(ui, look);
        self.leave_room(ui);
    }

    fn leave_room(&self, ui: &mut Ui) {
        self.parts.sidebar.leave_room(ui);
        (self.parts.header.strip).leave_room(ui, self.beside.sidebar);
    }

    fn show_path(&self, ui: &mut Ui) {
        if self.typed.is_none() {
            self.show_path_of(ui, &self.pane);
        }
    }

    fn show_path_beside(&self, ui: &mut Ui) {
        if let Some(other) = self.other.as_ref().filter(|_| self.beside.paths.is_some()) {
            self.show_path_of(ui, other);
        }
    }

    fn show_path_of(&self, ui: &mut Ui, pane: &Pane) {
        let (open, list) = (pane.open(), pane.files.list());
        let most = match self.beside.paths {
            Some(width) => toolbar::fitting(open, width),
            None => toolbar::most(self.beside.wide),
        };
        self.path_bar_of(pane).show_path(ui, list, open, most);
    }

    fn path_bar(&self) -> &PathBar {
        self.path_bar_of(&self.pane)
    }

    fn path_bar_of<'a>(&'a self, pane: &'a Pane) -> &'a PathBar {
        match self.beside.paths {
            Some(_) => &pane.files.path,
            None => &self.parts.header.toolbar.path,
        }
    }

    fn show_tab(&mut self, ui: &mut Ui) {
        self.close_path(ui);
        if let Some(results) = &mut self.pane.open_mut().results {
            results.look_again();
        }
        if self.pane.tab().sleeps_at().is_some() {
            self.travel(Travel::Forward);
            self.pane.tab_mut().seek = Some(Seek::Closed);
        }
        let arrival = self.pane.come_back();
        self.show_folder(ui, arrival);
        self.list_again();
    }

    fn hold_tab(&mut self, ui: &Ui) {
        self.tabs_moved |= self.parts.header.strip.shows(ui, self.pane.current);
    }

    fn show_tabs(&self, ui: &mut Ui) {
        let tabs = &self.pane.tabs;
        let labels: Vec<Label> = tabs.iter().map(Label::of).collect();
        let list = self.pane.files.list();
        (self.parts.header.strip).show(ui, list, &labels, self.pane.current);
    }

    fn show_folder(&mut self, ui: &mut Ui, arrival: Arrival) {
        if !self.is_editing() {
            self.close_quick(ui);
        }
        self.close_tags(ui);
        self.tabs_moved = true;
        self.show_around(ui);
        self.show_path(ui);
        self.pane.show_folder(ui, arrival);
        self.show_view(ui);
        if self.typed.is_none() {
            self.pane.files.focus(ui);
        }
        self.show_selection(ui);
    }

    fn show_around(&mut self, ui: &mut Ui) {
        self.show_tabs(ui);
        self.show_steps(ui);
        let open = self.pane.open();
        let Header { toolbar, tools, .. } = &self.parts.header;
        toolbar.show_search(ui, open);
        tools.offer_new(ui, open.takes_files());
        self.mark_place(ui);
        self.preview.clear(ui);
    }

    fn show_steps(&self, ui: &mut Ui) {
        let tab = self.pane.tab();
        let (back, forward) = (tab.next(Travel::Back), tab.next(Travel::Forward));
        let toolbar = &self.parts.header.toolbar;
        toolbar.show_steps(ui, back.is_some(), forward.is_some());
    }

    fn restyle(&mut self, ui: &mut Ui, view: FileView) {
        if view == self.pane.view {
            return;
        }
        self.pane.restyle(ui, view);
        self.size_pictures(ui);
        self.show_view(ui);
        self.show_options(ui);
    }

    fn show_view(&self, ui: &mut Ui) {
        let tools = &self.parts.header.tools;
        tools.show_view(ui, self.pane.view.mode, self.two, self.view.details);
        tools.offer_new(ui, self.pane.open().takes_files());
    }

    fn settle_extras(&mut self, ui: &mut Ui) {
        if self.beside.extras == Extras::default() {
            return;
        }
        let ready = ExtraButton::ALL.map(|extra| {
            let on = extra == ExtraButton::Together && self.sync.is_some();
            let works = on || self.can(&extra.message());
            Ready { works, on }
        });
        let tools = &mut self.parts.header.tools;
        tools.show_extras(ui, |extra| ready[extra as usize]);
    }

    fn show_hidden(&mut self, ui: &mut Ui, hidden: bool) {
        if self.pane.open().is_results() {
            let words = tr!("Search again to find hidden files or to leave them out");
            self.jobs.tell(words.into());
            return self.show_status(ui);
        }
        self.pane.show_hidden(ui, hidden);
        self.show_selection(ui);
        self.show_options(ui);
    }

    fn own_view(&mut self, ui: &mut Ui, own: bool) {
        self.pane.own_view(ui, own);
        self.show_view(ui);
        self.show_selection(ui);
        self.show_options(ui);
    }

    fn show_groups(&mut self, ui: &mut Ui, shown: bool) {
        self.pane.show_groups(ui, shown);
        self.show_selection(ui);
        self.show_options(ui);
    }

    fn show_options(&self, ui: &mut Ui) {
        if let Some(panel) = &self.panel {
            let open = self.pane.open();
            let can = open.is_folder() && !open.is_far();
            let own = can.then(|| self.pane.has_own_view());
            panel.show(ui, &self.pane.view, own);
        }
    }

    fn size_pictures(&mut self, ui: &Ui) {
        self.panes_mut().for_each(|pane| pane.size_pictures(ui));
        self.preview.resize(pixels(ui, details::PICTURE));
    }

    fn show_status(&self, ui: &mut Ui) {
        let tab = self.pane.tab();
        let mut says = self.jobs.say();
        let asks = self.asks();
        let (asks, in_front) = match &asks {
            Some((words, in_front)) => (Some(words.as_str()), *in_front),
            None => (None, false),
        };
        if let Some(words) = asks.filter(|_| !self.jobs.has_news()) {
            says = Some((words.into(), self.jobs.offers(true)));
        }
        let opening = tab
            .calls()
            .map(|location| tr!("Opening {folder}…", folder = location));
        if let Some(words) = &opening {
            let words = asks.filter(|_| in_front).unwrap_or(words);
            let give_up = true;
            let offers = Offers {
                give_up,
                ..self.jobs.offers(true)
            };
            says = Some((words.into(), offers));
        }
        let typed = self.typed.as_ref().and_then(TypedPath::says);
        if let Some(why) = typed.or(tab.trouble.as_deref()) {
            says = Some((why.into(), self.jobs.offers(true)));
        }
        self.parts.status.show(ui, &tab.open, says);
    }

    fn show_selection(&mut self, ui: &mut Ui) {
        self.pane.mark(ui);
        let open = self.pane.open();
        let shown = open
            .selection
            .single()
            .filter(|&i| self.beside.details && has_picture(open, i));
        self.preview.want(ui, shown);
        self.parts.details.select(ui, open, &self.preview);
        self.show_status(ui);
    }
}

pub(crate) fn selected_folder(open: &Open) -> Option<Place> {
    folder_at(open, open.selection.single()?)
}

fn folder_at(open: &Open, entry: u32) -> Option<Place> {
    let file = open.entries.get(entry as usize);
    // On a server an application is a folder as any other, as nothing there is started.
    let app = !open.is_far() && is_app(file.name);
    (file.folder && !app).then(|| open.place_of(entry))
}

fn entered(open: &Open, entry: u32) -> Option<Place> {
    let file = open.entries.get(entry as usize);
    let packed = open.is_far() || open.archive.is_some();
    let archive = !file.folder && !packed && archive_stem(file.name).is_some();
    let folder = || folder_at(open, entry);
    folder().or_else(|| archive.then(|| open.place_of(entry)))
}

fn has_picture(open: &Open, entry: u32) -> bool {
    let file = open.entries.get(entry as usize);
    !file.folder && open.archive.is_none() && is_picture(file.name) && !open.is_far()
}

fn picture_request(
    ticket: PictureTicket,
    open: &Open,
    (entry, (width, height)): (u32, (u32, u32)),
) -> PictureRequest {
    PictureRequest {
        ticket,
        folder: open.parent(entry).clone(),
        file: open.entries.get(entry as usize).name.into(),
        width,
        height,
    }
}

fn pixels(ui: &Ui, (width, height): (f32, f32)) -> (u32, u32) {
    let scale = ui.scale();
    ((width * scale) as u32, (height * scale) as u32)
}

impl App for Window {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        if self.size != ui.viewport() {
            let seen = self.cursors_in_view(ui);
            self.size = ui.viewport();
            self.hold_tab(ui);
            self.drawer.fit(ui);
            if self.fits_beside() != self.beside {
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
        self.settle_typing(info.time);
        if !self.has_dialog() {
            // One may have waited for its tab, or for what was typed.
            self.ask_next_about_server(ui);
        }
        self.settle_dialog(ui);
        self.settle_quick(ui, info.time);
        self.begin_counts();
        self.settle_terminal(ui, info.time);
        self.settle_steps(ui, info.time);
        self.settle_word(ui, info.time);
        self.settle_sync(ui);
        self.settle_extras(ui);
        let panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        for pane in panes.filter(|pane| pane.shown) {
            pane.settle(ui, &self.tags, info.time);
            pane.list_columns(ui, &mut self.lists, info.time);
            let measures = pane.begin_measures(&mut self.lists.ticket);
            self.jobs.counts.extend(measures);
        }
        if std::mem::take(&mut self.tabs_moved) {
            self.parts.header.strip.reveal(ui, self.pane.current);
        }
        self.show_carry(ui, info.time);
        self.parts.kit.captions.show(ui, ui.window_maximized());
        // Last, as what is done above may have mounted another list of files.
        self.panes().for_each(|pane| pane.files.shape_card(ui));
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let owner = for_key(&self.parts.kit.keys, key);
        if (owner.is_none() || self.is_typing()) && self.type_name(ui, key) {
            self.hear_letter(ui, key);
            return true;
        }
        let Some(message) = owner else {
            self.hear_letter(ui, key);
            return false;
        };
        let plain = !(key.command || key.option || key.control);
        let types = plain && (key.name.chars().count() == 1 || key.name == "space");
        if types && ui.focused_input().is_some() {
            self.hear_letter(ui, key);
            return false;
        }
        self.hear(ui);
        if message == Message::CloseThisTab && self.pane.tabs.len() == 1 {
            if !MAC {
                ui.close_window();
            }
            return !MAC;
        }
        let view = matches!(message, Message::Show(_) | Message::ToggleHidden);
        let view = view && self.panel.is_some();
        let types = self.typed.is_some() || self.drawer.has_focus(ui);
        let path = types && !message.works_beside_path();
        if view || (ui.overlays().is_empty() && !path) {
            self.inbox.send(ui, message);
            self.hear(ui);
        }
        true
    }
}
