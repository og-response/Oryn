//! The window: it holds the state, changes it when a message comes, and tells
//! the parts that show what changed.

mod carry;
mod closed;
mod columns;
mod commands;
mod edit;
mod git;
mod jobs;
mod pane;
mod path;
mod pinned;
mod properties;
mod quick;
mod saved;
mod search;
mod select;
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
    App, FrameInfo, Image, Key, NodeId, PointerButton, PressEvent, Rect, Size, Slot, Ui, div,
};
use oryn_words::{Language, tr};

use crate::carry::Marks;
use crate::details::{self, Details};
use crate::files::{Files, Stand};
use crate::folder::{Arrival, Folder, Open, Place, Seek, Tab, Travel};
use crate::header::{Header, Look};
use crate::icons::Icons;
use crate::kind::{archive_stem, is_app, is_picture};
use crate::kit::{Kit, at, page};
use crate::menus;
use crate::message::{Inbox, Message, Step, for_key};
use crate::palette::Palette;
use crate::panels::ViewPanel;
use crate::pictures::{PictureRequest, PictureTicket, Pictures};
use crate::programs::OwnCommand;
use crate::saved::KnownSearch;
use crate::settings::{Removal, Setting, Settings, ToolbarPlace};
use crate::settings_panel::{Held, Section, SettingsPanel};
use crate::shortcuts::Keymap;
use crate::sidebar::{self, PlaceGroup, Sidebar};
use crate::status::Status;
use crate::strip::Label;
use crate::system::{MAC, folded};
use crate::tags::{Tags, TagsPanel};
use crate::terminal::Drawer;
use crate::title_bar::{Captions, TitleBar};
use crate::toolbar::{self, PathBar};
use crate::tools;
use crate::view::{FileView, ICON, OtherPane, View};
use crate::work::Work;
use carry::Carry;
use edit::Then;
use jobs::Jobs;
pub use jobs::Unfinished;
use pane::{Pane, Pick};
use path::TypedPath;
use quick::Quick;
use steps::Hold;
use together::Sync;

/// The least width that the files get, in one pane and in each of two. What
/// stands beside them gives way.
const FILES: f32 = 480.;
const PANE: f32 = 440.;
/// The least width beside the sidebar where the button for two panes has its
/// word. In less the word would take the room of the path.
const WORDS: f32 = 1040.;
/// The least width beside the sidebar for shortcuts while all buttons are at the
/// top, and how much room those take.
const KEYS: f32 = 900.;
const KEYS_WIDTH: f32 = 140.;
/// The least width of a pane where results have room for their dates.
const DATES: f32 = 640.;
/// The width of a pane counts in steps of this for the path in it, so that a drag
/// at the edge of the window builds the path anew only now and then.
const PATH_STEP: f32 = 40.;

/// A folder the host should list. It answers with [`Window::listed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRequest {
    pub ticket: u32,
    pub place: Place,
    /// Whether the folder is listed again only because it changed.
    pub again: bool,
    /// Whether it is for a column beside the open folder.
    pub beside: bool,
}

/// The folders that the host is still to list.
#[derive(Default)]
struct Lists {
    /// The number of the last listing or picture asked for.
    ticket: u32,
    waiting: VecDeque<ListRequest>,
    entered: VecDeque<String>,
}

impl Lists {
    /// Asks for the folder that `tab` goes to.
    fn ask(&mut self, tab: &mut Tab, place: Place, travel: Travel) {
        self.ticket += 1;
        tab.asked = place.path().to_string_lossy().into();
        tab.waits_for(self.ticket, travel);
        self.waiting.push_back(ListRequest {
            ticket: self.ticket,
            place,
            again: false,
            beside: false,
        });
    }

    fn ask_beside(&mut self, place: Place, again: bool) -> u32 {
        self.ticket += 1;
        self.waiting.push_back(ListRequest {
            ticket: self.ticket,
            place,
            again,
            beside: true,
        });
        self.ticket
    }

    /// Asks for the folder of `tab` again if it changed.
    fn ask_again(&mut self, tab: &mut Tab) {
        if let Some(path) = tab.again().map(String::from) {
            self.ask(tab, Place::At(path), Travel::Stay);
            if let Some(request) = self.waiting.back_mut() {
                request.again = true;
            }
        }
    }
}

/// Oryn's window. The host runs its frames, takes its requests after each one
/// and brings the answers back.
pub struct Window {
    icons: Icons,
    inbox: Inbox,
    places: Vec<PlaceGroup>,
    tags: Tags,
    view: View,
    parts: Parts,
    /// The active pane. All around the files belongs to it.
    pane: Pane,
    /// The other pane, once there was one. It stays when it is hidden.
    other: Option<Pane>,
    /// Whether the user wants to see both panes.
    two: bool,
    /// Whether the active pane is the right one.
    right: bool,
    /// Whether the tab in front may be out of view.
    tabs_moved: bool,
    /// The field in place of the path, while it is open.
    typed: Option<TypedPath>,
    lists: Lists,
    /// The picture in the details.
    preview: Pictures,
    panel: Option<ViewPanel>,
    tags_panel: Option<TagsPanel>,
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
    sync: Option<Sync>,
    running: Vec<(u64, String)>,
    drawer: Drawer,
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
    toolbar: ToolbarPlace,
    /// Whether the buttons show their shortcuts.
    keys: bool,
    two: bool,
    /// The room for a path in each pane, when they have their own.
    paths: Option<f32>,
    sidebar: bool,
    details: bool,
    /// Whether two panes, the sidebar and the details have room.
    two_fit: bool,
    sidebar_fit: bool,
    details_fit: bool,
    /// Whether the rows above and below the files have room for all controls.
    wide: bool,
    /// Whether the button for two panes has room for its word.
    word: bool,
    /// Whether results have room for their dates in each pane.
    dates: bool,
}

impl Beside {
    /// What the view asks for, as far as there is room.
    fn new(view: &View, settings: &Settings, two: bool, size: Size) -> Beside {
        let toolbar = settings.toolbar;
        // The rows above and below the files go over the column.
        let column = tools::column(toolbar, settings.shortcuts);
        let two_fit = size.w - column >= 2. * PANE;
        let two = two && two_fit;
        let files = if two { 2. * PANE } else { FILES };
        let sidebar_fit = size.w - column - files >= sidebar::WIDTH;
        let sidebar = view.sidebar && sidebar_fit;
        let main = size.w - if sidebar { sidebar::WIDTH } else { 0. };
        let details_fit = main - column - files >= details::WIDTH;
        let details = view.details && details_fit;
        let room = main - column - if details { details::WIDTH } else { 0. };
        let pane = if two { room / 2. } else { room };
        let paths = two && settings.pane_paths;
        let keys = settings.shortcuts && (toolbar != ToolbarPlace::Top || main >= KEYS);
        let words = WORDS + if keys { KEYS_WIDTH } else { 0. };
        Beside {
            toolbar,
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

    fn look(self) -> Look {
        if self.sidebar {
            Look::Plain
        } else {
            Look::Capsules
        }
    }
}

/// The parts of the window around the files.
struct Parts {
    kit: Kit,
    root: Option<NodeId>,
    /// What the files and the details stand in.
    middle: Slot,
    /// The files of the active pane, for the handlers of the page: they get
    /// the focus with Escape, and with a press beside all controls.
    keyboard: Rc<Cell<Option<NodeId>>>,
    /// The file area beside them, which Tab passes.
    passed: Rc<Cell<Option<NodeId>>>,
    sidebar: Sidebar,
    header: Header,
    details: Details,
    status: Status,
    /// What shows above them while files are dragged.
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
        let mut header = Header::new(kit.clone(), beside.look());
        let details = Details::new(kit.clone());
        let status = Status::new(kit.clone());
        let marks = Marks::default();
        let middle = Slot::default();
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
                    .child(header.tools.spot(ToolbarPlace::Left))
                    .child(
                        div()
                            .slot(&middle)
                            .flex_1()
                            .min_w_0()
                            .flex_row()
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
        let page = page(&kit.colors)
            .child(sidebar.el(places))
            .child(main)
            .children(marks.els(&kit))
            // Organza ends the focus with Escape, so the page has to hear it first.
            .on_key(move |ui, _, key| {
                let escape = key.name == "escape";
                if escape {
                    // Now, so that what is typed after it is not in the search.
                    escape_to.get().inspect(|&files| ui.focus(files));
                    keys.send(ui, Message::Escape);
                }
                let passes = passes.get().filter(|_| key.name == "tab");
                if let Some(files) = passes {
                    // Organza goes to all that is not off.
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
                        // The files keep the keyboard, whatever is pressed beside them.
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
        header.tools.dress(ui, beside.look(), beside.toolbar);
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

    /// Puts a file area into the middle, as its child at `index`.
    fn mount_files(&self, ui: &mut Ui, index: usize) -> Files {
        let (kit, middle) = (self.kit.clone(), at(&self.middle));
        Files::mount(ui, kit, middle, index)
    }
}

impl Window {
    /// Builds the window in an empty page. It shows nothing until [`Window::visit`].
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
            (view.theme, view.accent),
            icons.clone(),
            inbox.clone(),
            Keymap::default(),
            Captions::new(bar, ui.window_maximized()),
        );
        let settings = Settings::default();
        let beside = Beside::new(&view, &settings, false, ui.viewport());
        let mut drawer = Drawer::default();
        let parts = Parts::mount(ui, kit, &places, &beside, &mut drawer);
        let mut window = Window {
            pane: Pane::new(parts.mount_files(ui, 0), files),
            other: None,
            two: false,
            right: false,
            parts,
            icons,
            inbox,
            places,
            tags: Tags::default(),
            view,
            tabs_moved: true,
            typed: None,
            lists: Lists::default(),
            preview: Pictures::default(),
            panel: None,
            tags_panel: None,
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
            sync: None,
            drawer,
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
        self.pane.view
    }

    /// The pane that is not active, once there was one.
    pub fn other(&self) -> Option<OtherPane> {
        let other = self.other.as_ref()?;
        Some(OtherPane {
            shown: self.two,
            right: !self.right,
            files: other.view,
            folder: other.tab().path().map(Into::into),
        })
    }

    /// Brings back the other pane of a window that was open before.
    pub fn open_other(&mut self, ui: &mut Ui, other: OtherPane) {
        let Some(path) = other.folder.filter(|_| self.other.is_none()) else {
            return;
        };
        self.right = !other.right;
        let files = FileView {
            folders: self.settings.folders,
            ..other.files
        };
        self.add_pane(ui, files, path);
        self.two = other.shown;
        self.show_beside(ui);
    }

    /// Shows other places in the sidebar.
    pub fn set_places(&mut self, ui: &mut Ui, places: Vec<PlaceGroup>) {
        if places != self.places {
            let focused = ui.focused().is_some();
            self.parts.sidebar.change(ui, &self.places, &places);
            self.places = places;
            self.mark_place(ui);
            // The place that had the keyboard went.
            if focused && ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
    }

    /// Has the Settings panel show these values, and why the last change was not
    /// kept.
    pub fn set_settings(&mut self, ui: &mut Ui, settings: Settings, trouble: Option<&str>) {
        let before = std::mem::replace(&mut self.settings, settings);
        ui.set_zoom(self.settings.scale.zoom());
        self.look_again(ui, &before);
        let folders = self.settings.folders;
        self.panes_mut()
            .for_each(|pane| pane.put_folders(ui, folders));
        self.parts.status.offer_trash(ui, self.settings.removal);
        if self.fits_beside() != self.beside {
            self.show_beside(ui);
        }
        match (&mut self.settings_panel, trouble) {
            (Some(panel), _) => panel.show(ui, &self.settings, trouble),
            // It was closed in the frame of the press.
            (None, Some(why)) => self.say(ui, why),
            (None, None) => {}
        }
    }

    fn change(&mut self, ui: &mut Ui, setting: Setting) {
        let mut settings = self.settings.clone();
        settings.apply(&setting);
        self.jobs.ask(Work::Set(setting));
        self.set_settings(ui, settings, None);
    }

    fn look_again(&mut self, ui: &mut Ui, before: &Settings) {
        let look = self.settings.look();
        let (theme, accent) = if look == before.look() {
            (self.view.theme, self.view.accent)
        } else {
            look
        };
        let view = View {
            theme,
            accent,
            ..self.view
        };
        let speaks = self.settings.speaks();
        let held = if speaks != Language::spoken() {
            Held::Language
        } else if view.accent != self.view.accent {
            Held::Accent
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

    fn show_settings(&mut self, ui: &mut Ui, searches: bool) -> &SettingsPanel {
        let (kit, settings) = (&self.parts.kit, &self.settings);
        let panel = SettingsPanel::open(ui, kit, settings, self.section, searches);
        self.settings_panel.insert(panel)
    }

    /// Has the Settings panel offer these programs to compare files. What it says
    /// about the last change stays.
    pub fn set_comparers(&mut self, ui: &mut Ui, comparers: Vec<String>) {
        self.settings.comparers = Some(comparers);
        if let Some(panel) = &mut self.settings_panel {
            panel.show_compare(ui, &self.settings);
        }
    }

    pub fn set_openers(&mut self, openers: Vec<String>) {
        self.settings.openers = openers;
    }

    /// Changes how the window looks. Another theme builds the window again.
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
            // It comes back on the new parts.
            other.stand(ui, Stand::Hidden);
        }
        self.view = view;
        let captions = Captions::new(self.parts.kit.captions.bar(), ui.window_maximized());
        if let Some(root) = self.parts.root {
            ui.remove(root);
        }
        let kit = Kit::new(
            (view.theme, view.accent),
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
    }

    /// Goes to the folder at `path`, unless results of a search are in front.
    pub fn visit(&mut self, path: impl Into<String>) {
        let path = path.into();
        let tab = self.pane.tab_mut();
        tab.trouble = None;
        // The open folder again is no step.
        let travel = if tab.open.path() == path {
            Travel::Stay
        } else {
            Travel::To
        };
        self.ask_for(Place::At(path), travel);
    }

    /// The path of the folder in front, or of the one that was asked for until
    /// one has come. For the results of a search it is the one that was searched.
    pub fn path(&self) -> Option<&str> {
        self.pane.tab().path()
    }

    /// The folders to watch, by their paths: those of all tabs, but not of a
    /// hidden pane, and none for the results of a search. Windows does not rename a folder while one in it is watched.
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

    /// Says that something changed in the folder at `path`. The tab in front of
    /// each pane on the screen asks for its files again, and another tab does
    /// when it comes to the front.
    pub fn changed(&mut self, path: &str) {
        self.panes_mut().for_each(|pane| pane.changed(path));
        self.list_again();
        self.list_again_beside();
    }

    /// The next folder to list.
    pub fn next_list(&mut self) -> Option<ListRequest> {
        self.lists.waiting.pop_front()
    }

    /// The next folder that the user went to and that is not listed for it, as its
    /// column has it already.
    pub fn next_entered(&mut self) -> Option<String> {
        self.lists.entered.pop_front()
    }

    /// The next picture to make. Ask only when there is room to make it: what
    /// has left the view by then is not asked for.
    pub fn next_picture(&mut self) -> Option<PictureRequest> {
        let ticket = PictureTicket(self.lists.ticket + 1);
        let preview = self.preview.next(ticket);
        let preview = preview.map(|next| picture_request(ticket, self.pane.open(), next));
        let mut panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        let request = preview.or_else(|| panes.find_map(|pane| pane.next_picture(ticket)))?;
        self.lists.ticket += 1;
        Some(request)
    }

    /// Brings the answer to a [`ListRequest`]: the folder, or why it cannot be shown.
    pub fn listed(&mut self, ui: &mut Ui, ticket: u32, folder: Result<Folder, String>) {
        // What the user did so far is meant for the files on the screen.
        self.hear(ui);
        let mut panes = self.panes_mut();
        if let Some(pane) = panes.find(|pane| pane.columns.waits_for(ticket)) {
            return pane.column_listed(ui, ticket, folder);
        }
        drop(panes);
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
        // It may have brought the hidden files into view.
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

    /// Brings the folder to the other pane, and leaves all else as it is.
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

    /// Shows what is in the folder of a tab now, and leaves the rest as it was.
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

    /// Brings the answer to a [`PictureRequest`]. Without a picture the file keeps its symbol.
    pub fn pictured(&mut self, ui: &mut Ui, ticket: PictureTicket, picture: Option<Image>) {
        let picture = picture.as_ref();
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

    /// Has the tab in front go to a folder. Results stay in their tab.
    fn ask_for(&mut self, place: Place, travel: Travel) {
        if self.pane.open().is_results() {
            return;
        }
        self.typed.iter_mut().for_each(TypedPath::overtake);
        self.lists.ask(self.pane.tab_mut(), place, travel);
    }

    /// Goes to a folder that the user chose. From results it opens in another tab.
    fn go_to(&mut self, ui: &mut Ui, place: Place) {
        if self.pane.open().is_results() {
            self.open_beside_results(ui, place, None);
        } else if !self.enter_shown(ui, &place.path()) {
            self.ask_for(place, Travel::To);
        }
    }

    /// Has the folder in front listed again if it changed.
    fn list_again(&mut self) {
        self.lists.ask_again(self.pane.tab_mut());
    }

    /// The same for the other pane, if it is on the screen.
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

    /// Does what the user asked for since the last time.
    fn hear(&mut self, ui: &mut Ui) {
        while let Some(message) = self.inbox.next() {
            if message.is_new() {
                // The user has gone on.
                let trouble = self.pane.tab_mut().trouble.take();
                if self.jobs.go_on() || trouble.is_some() {
                    self.show_status(ui);
                }
            }
            self.settle_path(ui, Some(&message));
            self.update(ui, message);
        }
        self.settle_path(ui, None);
        // Its menu may have closed.
        if let Some(panel) = &mut self.settings_panel {
            panel.renew_menu(ui, &self.settings);
        }
        // A screen reader may have moved the focus into the other pane.
        if self.focus_is_beside(ui) {
            self.switch_pane(ui);
        }
        self.follow_focus(ui);
        // A dialog may give the keyboard back to what is gone. Without a focus the
        // page does not hear Shift+Tab, which would go to the pane beside.
        if ui.focused().is_none() && ui.overlays().is_empty() {
            self.pane.files.focus(ui);
        }
    }

    fn focus_is_beside(&self, ui: &Ui) -> bool {
        let other = self.other.as_ref().filter(|other| other.shown);
        other.is_some_and(|other| other.files.has_focus(ui))
    }

    /// Makes the pane with this list of files active, if it is the other one.
    /// Returns whether it is active now, which a hidden one does not get.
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
        // The field is for the pane that is active until now.
        self.close_path(ui);
        if let Some(other) = &mut self.other {
            std::mem::swap(&mut self.pane, other);
        }
        self.right = !self.right;
        self.show_panes(ui);
        self.tabs_moved = true;
        self.show_around(ui);
        // Each pane keeps its own, which may be pressed at this moment.
        if self.beside.paths.is_none() {
            self.show_path(ui);
        }
        self.show_view(ui);
        self.show_selection(ui);
        // It stays on a control, but not on one of the pane before.
        if ui.focused().is_none() || self.focus_is_beside(ui) {
            self.pane.files.focus(ui);
        }
    }

    /// Shows the other pane too, or hides it. The first time it gets the folder
    /// and the view of this one. When they cannot come it says why.
    fn toggle_panes(&mut self, ui: &mut Ui) {
        let path = self.pane.open().root().to_string();
        let why = if self.two {
            None
        } else if !self.beside.two_fit {
            Some(tr!("The window is too narrow for two panes"))
        } else if self.other.is_none() && path.is_empty() {
            Some(tr!("Two panes need an open folder"))
        } else {
            None
        };
        if let Some(why) = why {
            self.jobs.tell(why.into());
            return self.show_status(ui);
        }
        if self.other.is_none() {
            self.add_pane(ui, self.pane.view, path);
        }
        self.two = !self.two;
        self.show_beside(ui);
    }

    /// Makes the other pane, with the folder at `path`. It is hidden so far.
    fn add_pane(&mut self, ui: &mut Ui, view: FileView, path: String) {
        let files = self.parts.mount_files(ui, usize::from(!self.right));
        let mut pane = Pane::new(files, view);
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
            Message::Visit(path) if self.enter_shown(ui, Path::new(&path)) => {}
            Message::Visit(path) => self.visit(path),
            Message::Back => self.travel(Travel::Back),
            Message::Forward => self.travel(Travel::Forward),
            Message::HoldStep(held) => self.hold_step(ui, held),
            Message::ListSteps(travel) => self.list_steps(ui, travel),
            Message::GoSteps(travel, count) => self.go_steps(travel, count),
            Message::Up => {
                let open = self.pane.open();
                // Above results is the folder that was searched.
                let up = if open.is_results() { 1 } else { 2 };
                let trail = &open.trail;
                if let Some(above) = trail.len().checked_sub(up).map(|i| trail[i].path.clone()) {
                    self.go_to(ui, Place::At(above));
                }
            }
            Message::NewTab => {
                let path = self.pane.open().root().to_string();
                if path.is_empty() {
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
            Message::ShowHidden(hidden) => self.show_hidden(ui, hidden),
            Message::ToggleHidden => self.show_hidden(ui, !view.hidden),
            Message::ToggleFavourite(folder) => self.toggle_favourite(ui, folder),
            Message::PlaceMenu { path, at } => {
                let kit = &self.parts.kit;
                kit.menus.open_menu(ui, at, menus::place(kit, path));
            }
            Message::ToggleViewPanel => {
                let button = self.parts.header.tools.view_anchor();
                self.close_panel(ui);
                self.panel = Some(ViewPanel::open(ui, &self.parts.kit, button, &view));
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
                // One may have been installed since the last time.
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
                // The field keeps what is typed when the host cannot keep it.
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
            Message::PutDown { goal, moves } => self.put_down(&goal, moves),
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
            // What opened in this frame did not hear the key.
            Message::Escape if self.has_dialog() => self.cancel(ui),
            Message::Escape if !ui.overlays().is_empty() => self.close_overlays(ui),
            Message::Escape if self.typed.is_some() => self.leave_path(ui),
            Message::Escape => {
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
        let menu = if open.is_results() && count == 0 {
            let saves = self.can(&Message::Saved(crate::saved::SavedAct::Save));
            menus::beside_results(kit, saves)
        } else if open.archive.is_some() && count > 0 {
            menus::packed(kit)
        } else if count > 0 {
            let two = self.two_files().is_some();
            let tags = (!self.tags.list().is_empty()).then_some(at);
            let folder = folder.as_ref().map(favourite);
            let state = menus::FilesState {
                favourite: folder,
                two,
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
                .then(|| favourite(&Place::At(open.path().into())));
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
        kit.menus.open_menu(ui, at, menu);
    }

    /// The path that the folder has as one of the Favourites in the sidebar.
    fn favourite(&self, folder: &Place) -> Option<&str> {
        let folder = folded(&folder.path().to_string_lossy());
        let mut places = self.places.iter().flat_map(|group| &group.places);
        let same = |path: &str| Path::new(&folded(path)) == Path::new(&folder);
        let place = places.find(|place| place.pinned && same(&place.path));
        place.map(|place| &place.path[..])
    }

    fn toggle_favourite(&mut self, ui: &mut Ui, folder: Option<Place>) {
        let open = self.pane.open();
        let is_folder = open.is_here() && open.is_folder();
        let here = || is_folder.then(|| Place::At(open.path().into()));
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
                folder: Place::At(path.into()),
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
            // The control that had the keyboard before may have gone.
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
            // The button that was pressed went with its tab.
            if ui.focused().is_none() {
                self.pane.files.focus(ui);
            }
        }
    }

    /// Shows the whole state on parts that were just mounted.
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

    /// What has room beside the files as the window is now.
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
            // Its folders were not watched.
            other.tabs.iter_mut().for_each(Tab::went_stale);
            self.list_again_beside();
        }
        // It may have been on a pane that is hidden now.
        if focused && ui.focused().is_none() {
            self.pane.files.focus(ui);
        }
    }

    /// Puts the panes side by side, or shows the active one alone.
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
        let look = self.beside.look();
        for pane in self.panes_mut() {
            pane.files.fit(ui, dates);
            pane.tell_facts(!details);
            pane.files.offer_path(ui, paths.is_some(), look);
        }
        self.parts.keyboard.set(Some(self.pane.files.list()));
        let beside = self.other.as_ref().filter(|other| other.shown);
        (self.parts.passed).set(beside.map(|other| other.files.root()));
    }

    /// The file with the cursor in each pane, if it is in view.
    fn cursors_in_view(&self, ui: &Ui) -> Vec<Option<usize>> {
        self.panes().map(|pane| pane.cursor_in_view(ui)).collect()
    }

    fn reveal(&mut self, ui: &mut Ui, seen: Vec<Option<usize>>) {
        for (pane, index) in self.panes_mut().zip(seen) {
            pane.reveal(ui, index);
        }
    }

    /// Gives the top of the window the look that goes with the sidebar, and puts
    /// the buttons of the toolbar in their place.
    fn dress(&mut self, ui: &mut Ui) {
        let (searches, focused) = (
            self.parts.header.toolbar.is_searching(ui),
            ui.focused().is_some(),
        );
        let (look, place) = (self.beside.look(), self.beside.toolbar);
        let other_look = self.parts.header.look() != look;
        let moves = other_look || self.parts.header.tools.place() != place;
        if moves {
            // It hangs on a button that goes.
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
            self.parts.header.tools.dress(ui, look, place);
        }
        self.parts.status.dress(ui, look);
        self.leave_room(ui);
    }

    /// Leaves the buttons of macOS free.
    fn leave_room(&self, ui: &mut Ui) {
        self.parts.sidebar.leave_room(ui);
        self.parts.header.strip.leave_room(ui);
    }

    fn show_path(&self, ui: &mut Ui) {
        if self.typed.is_none() {
            self.show_path_of(ui, &self.pane);
        }
    }

    /// Shows the path of the other pane, if it has its own.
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

    /// What has the path of the active pane.
    fn path_bar(&self) -> &PathBar {
        self.path_bar_of(&self.pane)
    }

    fn path_bar_of<'a>(&'a self, pane: &'a Pane) -> &'a PathBar {
        match self.beside.paths {
            Some(_) => &pane.files.path,
            None => &self.parts.header.toolbar.path,
        }
    }

    /// Shows the tab in front as it was left.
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

    /// Keeps the tab in front in view through the change that follows, unless
    /// the user has scrolled away from it.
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
        // It may come while the path of another one is typed.
        if self.typed.is_none() {
            self.pane.files.focus(ui);
        }
        self.show_selection(ui);
    }

    /// Shows what is around the files of the folder in front, all but its path.
    fn show_around(&mut self, ui: &mut Ui) {
        self.show_tabs(ui);
        self.show_steps(ui);
        let open = self.pane.open();
        let Header { toolbar, tools, .. } = &self.parts.header;
        toolbar.show_search(ui, open);
        tools.offer_new(ui, open.takes_files());
        self.mark_place(ui);
        // Its entries are of the folder before.
        self.preview.clear(ui);
    }

    fn show_steps(&self, ui: &mut Ui) {
        let tab = self.pane.tab();
        let (back, forward) = (tab.next(Travel::Back), tab.next(Travel::Forward));
        let toolbar = &self.parts.header.toolbar;
        toolbar.show_steps(ui, back.is_some(), forward.is_some());
    }

    /// Shows the files in another way.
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

    fn show_options(&self, ui: &mut Ui) {
        if let Some(panel) = &self.panel {
            panel.show(ui, &self.pane.view);
        }
    }

    /// Has the pictures made as large as this screen shows them.
    fn size_pictures(&mut self, ui: &Ui) {
        self.panes_mut().for_each(|pane| pane.size_pictures(ui));
        self.preview.resize(pixels(ui, details::PICTURE));
    }

    fn show_status(&self, ui: &mut Ui) {
        let tab = self.pane.tab();
        let mut says = self.jobs.say();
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

/// The selected entry, when it is one that opens as a folder.
fn selected_folder(open: &Open) -> Option<Place> {
    folder_at(open, open.selection.single()?)
}

/// The entry, when it is one that opens as a folder.
fn folder_at(open: &Open, entry: u32) -> Option<Place> {
    let file = open.entries.get(entry as usize);
    (file.folder && !is_app(file.name)).then(|| open.place_of(entry))
}

fn entered(open: &Open, entry: u32) -> Option<Place> {
    let file = open.entries.get(entry as usize);
    let archive = !file.folder && open.archive.is_none() && archive_stem(file.name).is_some();
    let folder = || folder_at(open, entry);
    folder().or_else(|| archive.then(|| open.place_of(entry)))
}

/// Whether the host is asked for a picture of the entry.
fn has_picture(open: &Open, entry: u32) -> bool {
    let file = open.entries.get(entry as usize);
    !file.folder && open.archive.is_none() && is_picture(file.name)
}

/// Asks for the picture of an entry of `open`, in a size in pixels.
fn picture_request(
    ticket: PictureTicket,
    open: &Open,
    (entry, (width, height)): (u32, (u32, u32)),
) -> PictureRequest {
    PictureRequest {
        ticket,
        folder: open.parent(entry).into(),
        file: open.entries.get(entry as usize).name.into(),
        width,
        height,
    }
}

/// A size on this screen in pixels.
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
        self.settle_dialog(ui);
        self.settle_quick(ui, info.time);
        self.begin_counts();
        self.settle_terminal(ui, info.time);
        self.settle_steps(ui, info.time);
        self.settle_sync(ui);
        let panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        for pane in panes.filter(|pane| pane.shown) {
            pane.settle(ui, &self.tags, info.time);
            pane.list_columns(ui, &mut self.lists, info.time);
        }
        // The tabs were laid out with the files just now.
        if std::mem::take(&mut self.tabs_moved) {
            self.parts.header.strip.reveal(ui, self.pane.current);
        }
        self.show_carry(ui, info.time);
        self.parts.kit.captions.show(ui, ui.window_maximized());
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let Some(message) = for_key(&self.parts.kit.keys, key) else {
            return false;
        };
        let plain = !(key.command || key.option || key.control);
        let types = plain && (key.name.chars().count() == 1 || key.name == "space");
        if types && ui.focused_input().is_some() {
            return false;
        }
        // A press before the key may have opened something.
        self.hear(ui);
        if message == Message::CloseThisTab && self.pane.tabs.len() == 1 {
            // The last tab goes with the window. On macOS the menu of the system closes it.
            if !MAC {
                ui.close_window();
            }
            return !MAC;
        }
        // What is open above the window has the keyboard. The keys of what the
        // View panel shows work there.
        let view = matches!(message, Message::Show(_) | Message::ToggleHidden);
        let view = view && self.panel.is_some();
        let types = self.typed.is_some() || self.drawer.has_focus(ui);
        let path = types && !message.works_beside_path();
        if view || (ui.overlays().is_empty() && !path) {
            self.inbox.send(ui, message);
            // Now, so that what is typed right after Command-F is in the search.
            self.hear(ui);
        }
        true
    }
}
