//! The window on a pretended disk, and what a person does with it.

use std::time::{Duration, Instant};

use organza::scene::KIND_QUAD;
use organza::style::Display;
use organza::text::FakeText;
use organza::{
    AccessNode, App, EditCommand, Event, FrameInfo, Image, Key, KeyModifiers, Point, PointerButton,
    Role, Ui, WindowCommand, div, point, size,
};
use organza_files::{Entry, ListingBuilder};
use oryn_ui::{
    Crumb, FileView, Folder, ListRequest, Mode, Place, PlaceGroup, PlaceKind, Settings,
    SidebarPlace, TitleBar, View, Window, Work,
};

pub const SHIFT: KeyModifiers = KeyModifiers {
    shift: true,
    control: false,
    option: false,
    command: false,
};
pub const COMMAND: KeyModifiers = KeyModifiers {
    shift: false,
    control: false,
    option: false,
    command: true,
};

/// The folders of the pretended disk: a path and the names in it. A name that
/// ends in "/" is a folder.
pub type Disk = Vec<(&'static str, Vec<String>)>;

pub struct Stage {
    pub ui: Ui,
    pub window: Window,
    pub disk: Disk,
    pub time: Instant,
    /// The folders on servers that the window asked for, which nothing answers here.
    pub calls: Vec<ListRequest>,
}

fn disk() -> Disk {
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    vec![
        ("/", names(&["home/"])),
        (
            "/home",
            names(&["Photos/", "Work/", "b.txt", "a.jpg", "c.pdf"]),
        ),
        ("/home/Photos", names(&["one.jpg", "two.jpg"])),
        ("/home/Work", names(&[])),
        (
            "/many",
            (0..1000).map(|i| format!("file {i}.txt")).collect(),
        ),
    ]
}

pub fn folder(path: &str, names: &[String]) -> Folder {
    let mut found = ListingBuilder::default();
    for (i, name) in names.iter().enumerate() {
        let (folder, name) = (name.ends_with('/'), name.trim_end_matches('/'));
        let size = 1000 * (i as u64 + 1);
        found.push(Entry {
            name,
            folder,
            size,
            modified: 1_000_000 * i as i64,
            hidden: name.starts_with('.'),
            ..Entry::default()
        });
    }
    let mut trail = vec![Crumb {
        label: "Disk".into(),
        path: "/".into(),
    }];
    let mut at = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        at = format!("{at}/{part}");
        trail.push(Crumb {
            label: part.into(),
            path: at.as_str().into(),
        });
    }
    Folder {
        trail,
        entries: found.build(),
        parents: Vec::new(),
        now: 0,
        archive: archive_of(path),
        left_out: 0,
    }
}

fn archive_of(path: &str) -> Option<String> {
    let end = path.find(".zip")? + ".zip".len();
    Some(path[..end].into())
}

/// A picture the host made.
pub fn picture() -> Option<Image> {
    Image::new(1, 1, vec![255; 4])
}

impl Stage {
    pub fn new(mode: Mode) -> Stage {
        Stage::at(mode, "/home")
    }

    /// The window with the folder at `path` open.
    pub fn at(mode: Mode, path: &str) -> Stage {
        Stage::build(TitleBar::HERE, mode, path)
    }

    pub fn with_title_bar(bar: TitleBar, mode: Mode) -> Stage {
        Stage::build(bar, mode, "/home")
    }

    fn build(bar: TitleBar, mode: Mode, path: &str) -> Stage {
        let files = FileView {
            mode,
            ..FileView::default()
        };
        let mut ui = Ui::new(
            Box::new(FakeText::default()),
            size(1200., 800.),
            2.,
            div().size_full(),
        );
        ui.set_drags_out(true);
        let home = SidebarPlace {
            kind: PlaceKind::Home,
            label: "Home".into(),
            path: "/home".into(),
            note: String::new(),
            room: None,
            pinned: false,
        };
        let work = SidebarPlace {
            kind: PlaceKind::Folder,
            label: "My work".into(),
            path: "/home/Work/".into(),
            pinned: true,
            ..home.clone()
        };
        let group = |title: &str, place| PlaceGroup {
            title: title.into(),
            places: vec![place],
        };
        let places = vec![group("", home), group("Favourites", work)];
        let mut window = Window::with_title_bar(&mut ui, bar, places, View::default(), files);
        window.visit(path);
        let mut stage = Stage {
            ui,
            window,
            disk: disk(),
            time: Instant::now(),
            calls: Vec::new(),
        };
        stage.settle();
        stage
    }

    pub fn frame(&mut self) {
        self.time += Duration::from_millis(16);
        self.ui.advance_to(self.time);
        self.window.frame(
            &mut self.ui,
            &FrameInfo {
                frame: 0,
                time: self.time,
            },
        );
        self.ui.prepare();
    }

    pub fn wait(&mut self, ms: u64) {
        self.time += Duration::from_millis(ms);
        self.settle();
    }

    /// Runs frames until every folder that was asked for is listed.
    pub fn settle(&mut self) {
        self.frame();
        while let Some(request) = self.window.next_list() {
            let (Place::At(at) | Place::Inside { parent: at, .. }) = &request.place;
            if at.here().is_none() {
                self.calls.push(request);
                continue;
            }
            let path = match request.place {
                Place::At(path) => path.to_string().replace('\\', "/"),
                Place::Inside { parent, name } => {
                    format!("{}/{name}", parent.to_string().trim_end_matches('/'))
                }
            };
            let listed = self.disk.iter().find(|(p, _)| *p == path);
            let listed = listed.map(|(path, names)| folder(path, names));
            self.window.listed(
                &mut self.ui,
                request.ticket,
                listed.ok_or("No such folder".into()),
            );
            self.frame();
        }
    }

    /// Has another program change the names in the folder at `path`.
    pub fn change(&mut self, path: &str, change: impl FnOnce(&mut Vec<String>)) {
        let folder = self.disk.iter_mut().find(|(p, _)| *p == path);
        change(&mut folder.expect("a folder of the disk").1);
        self.window.changed(path);
        self.settle();
    }

    /// Makes the pictures that are asked for and returns their files and sizes.
    pub fn make_pictures(&mut self) -> Vec<String> {
        let mut made = Vec::new();
        while let Some(request) = self.window.next_picture() {
            let (file, w, h) = (request.file, request.width, request.height);
            self.window
                .pictured(&mut self.ui, request.ticket, picture());
            made.push(format!("{file} {w}x{h}"));
        }
        self.frame();
        made
    }

    /// How many pictures are on the screen.
    pub fn pictures(&self) -> usize {
        let (mut count, mut nodes) = (0, self.ui.overlays());
        nodes.push(self.ui.root());
        while let Some(node) = nodes.pop() {
            let hidden = |style: &organza::style::Style| style.display == Display::None;
            if self.ui.style(node).is_some_and(hidden) {
                continue;
            }
            if let Some(fill) = self.ui.paint(node).and_then(|paint| paint.image) {
                assert!(self.ui.image(fill.id).is_some(), "its pixels are gone");
                count += 1;
            }
            nodes.extend(self.ui.children(node));
        }
        count
    }

    pub fn node(&self, role: Role, label: &str) -> Option<AccessNode> {
        let mut tree = self.ui.access_tree().into_iter();
        tree.find(|n| n.role == role && n.label == label)
    }

    pub fn button(&self, label: &str) -> AccessNode {
        self.node(Role::Button, label)
            .unwrap_or_else(|| panic!("no button {label:?}"))
    }

    pub fn has_text(&self, words: &str) -> bool {
        self.ui.access_tree().iter().any(|n| n.label == words)
    }

    /// The button that has the keyboard, if the ring that shows it is drawn, or else "".
    pub fn ringed(&self) -> String {
        const OUT: f32 = 4.;
        let mut tree = self.ui.access_tree().into_iter();
        let button = tree.find(|n| n.focused).expect("a focus");
        let corner = point(button.bounds.x - OUT, button.bounds.y - OUT);
        let wide = button.bounds.w + 2. * OUT;
        let near = |a: f32, b: f32| (a - b).abs() < 0.1;
        let drawn = self.ui.plan().iter().any(|call| {
            let (all, _) = self.ui.layer_instances(call.layer);
            let drawn = all[call.start as usize..].iter().take(call.len as usize);
            drawn.filter(|i| i.kind == KIND_QUAD).any(|i| {
                let [x, y, w, _] = i.rect;
                let at = call.to_window(point(x, y));
                near(at.x, corner.x) && near(at.y, corner.y) && near(w, wide) && i.border == 2.
            })
        });
        if drawn { button.label } else { String::new() }
    }

    /// The labels of the tiles, from the first to the last on the screen.
    pub fn tiles(&self) -> Vec<String> {
        self.tile_nodes().into_iter().map(|n| n.label).collect()
    }

    pub fn tile_nodes(&self) -> Vec<AccessNode> {
        self.tiles_in(&self.files())
    }

    /// The list of files, which is that of the active pane when there are two.
    pub fn files(&self) -> AccessNode {
        let tree = self.ui.access_tree();
        let active = tree.iter().find(|n| n.label.ends_with("pane, active"));
        let group = active.map(|n| n.id);
        let mut lists = tree.iter().filter(|n| n.role == Role::List);
        let list = lists.find(|n| group.is_none() || n.parent == group);
        list.expect("the files").clone()
    }

    /// The list of files on the "left" or on the "right" of two panes.
    pub fn side(&self, side: &str) -> AccessNode {
        let (mut tree, end) = (self.ui.access_tree(), format!("iles on the {side}"));
        tree.retain(|n| n.role == Role::List && n.label.ends_with(&end));
        tree.pop()
            .unwrap_or_else(|| panic!("no pane on the {side}"))
    }

    /// The tiles of a list, from the first to the last on the screen.
    pub fn tiles_in(&self, files: &AccessNode) -> Vec<AccessNode> {
        let mut tiles: Vec<_> = self.ui.access_tree();
        tiles.retain(|n| n.parent == Some(files.id) && n.role == Role::ListItem);
        tiles.sort_by(|a, b| {
            (a.bounds.y, a.bounds.x)
                .partial_cmp(&(b.bounds.y, b.bounds.x))
                .expect("no NaN")
        });
        tiles
    }

    pub fn selected(&self) -> Vec<String> {
        let mut tiles = self.tile_nodes();
        tiles.retain(|n| n.selected);
        tiles.into_iter().map(|n| n.label).collect()
    }

    /// Whether the whole tile of a file is between the toolbar and the status row.
    pub fn in_view(&self, name: &str) -> bool {
        // The toolbar is higher beside the sidebar.
        let sidebar = self.node(Role::Group, "Places").is_some();
        let (top, bottom) = (if sidebar { 100. } else { 96. }, self.ui.viewport().h - 44.);
        let tile = self.node(Role::ListItem, name).map(|n| n.bounds);
        tile.is_some_and(|t| t.y >= top && t.bottom() <= bottom)
    }

    pub fn tile(&self, name: &str) -> AccessNode {
        self.node(Role::ListItem, name)
            .unwrap_or_else(|| panic!("no file {name:?}"))
    }

    /// The middle of a file or a button.
    pub fn middle(&self, label: &str) -> Point {
        let tile = self.node(Role::ListItem, label);
        tile.unwrap_or_else(|| self.button(label)).bounds.center()
    }

    /// Presses the mouse at `pos`. The window hears of it in the next frame.
    pub fn press(&mut self, pos: Point) {
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::MouseDown { pos });
    }

    pub fn click_at(&mut self, pos: Point) {
        self.press(pos);
        self.ui.dispatch(Event::MouseUp { pos });
        self.settle();
    }

    /// The button that opens the View panel and closes it.
    pub fn view_button(&self) -> Point {
        let nodes = self.ui.access_tree();
        let button = nodes.iter().find(|n| n.role == Role::PopUpButton);
        button.expect("the button").bounds.center()
    }

    pub fn open_view_panel(&mut self) {
        self.click_at(self.view_button());
    }

    /// Opens the Settings panel with the key, where the update check has this value.
    pub fn open_settings(&mut self, updates: Option<bool>) {
        self.show_settings(Settings {
            updates,
            ..Settings::default()
        });
    }

    pub fn show_programs(&mut self, settings: Settings) {
        self.show_settings(settings);
        self.show_section("Programs and keys");
    }

    pub fn show_bars(&mut self) {
        self.key_with(",", COMMAND);
        self.show_section("Sidebar and toolbar");
    }

    pub fn show_section(&mut self, label: &str) {
        let tabs = self.node(Role::Group, "Sections").expect("the sections");
        let mut tree = self.ui.access_tree().into_iter();
        let tab = tree.find(|n| n.label == label && tabs.bounds.contains(n.bounds.center()));
        self.click_at(tab.expect(label).bounds.center());
    }

    /// Opens the Settings panel with these values.
    pub fn show_settings(&mut self, settings: Settings) {
        self.window.set_settings(&mut self.ui, settings, None);
        self.key_with(",", COMMAND);
        assert!(self.node(Role::Dialog, "Settings").is_some());
        assert_eq!(self.window.next_work(), Some(Work::FindComparers));
    }

    pub fn click(&mut self, label: &str) {
        // Apart from the last click, so that the two are not a double click.
        self.time += Duration::from_secs(2);
        self.frame();
        self.click_at(self.middle(label));
    }

    pub fn click_with(&mut self, label: &str, held: KeyModifiers) {
        self.ui.set_modifiers(held);
        self.click(label);
        self.ui.set_modifiers(KeyModifiers::default());
    }

    pub fn double_click(&mut self, label: &str) {
        let at = self.middle(label);
        self.click(label);
        self.click_at(at);
    }

    pub fn press_with(&mut self, button: PointerButton, pos: Point) {
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::ButtonDown { pos, button });
        self.settle();
    }

    /// Presses a key such as "cmd-f". The next frame has yet to come.
    pub fn send_key(&mut self, key: &str) -> bool {
        let key: Key = key.parse().expect("a key");
        organza::press(&mut self.ui, &mut self.window, &[], &key)
    }

    /// Presses Command-W, and says whether the window goes with the tab. On
    /// macOS the menu of the system closes it when nothing uses the key.
    pub fn closes_the_window(&mut self) -> bool {
        self.ui.take_window_commands();
        let used = self.send_key("cmd-w");
        let asked = self
            .ui
            .take_window_commands()
            .contains(&WindowCommand::Close);
        if cfg!(target_os = "macos") {
            assert!(!asked);
            !used
        } else {
            assert!(used);
            asked
        }
    }

    pub fn key_with(&mut self, name: &str, held: KeyModifiers) -> bool {
        if name == "enter" && self.ui.focused_input().is_some() {
            // The system makes this of the key.
            self.ui.edit(EditCommand::Enter);
            self.settle();
            return true;
        }
        let key = Key {
            name: name.into(),
            shift: held.shift,
            option: held.option,
            command: held.command,
            ..Key::default()
        };
        let used = organza::press(&mut self.ui, &mut self.window, &[], &key);
        self.settle();
        used
    }

    pub fn key(&mut self, name: &str) {
        self.key_with(name, KeyModifiers::default());
    }

    pub fn type_text(&mut self, text: &str) {
        self.ui.edit(EditCommand::Insert(text.into()));
        self.settle();
    }

    /// Turns the wheel. More than zero goes down.
    pub fn scroll(&mut self, by: f32) {
        let files = self.files().bounds;
        let pos = point(files.x + 20., files.y.max(0.) + 200.);
        self.ui.dispatch(Event::Scroll {
            pos,
            delta: point(0., by),
        });
        self.settle();
    }
}
