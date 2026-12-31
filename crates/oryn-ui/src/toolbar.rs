//! Back, forward, and the path with the search in it.

use organza::style::{Dimension, Display};
use organza::{
    Color, Corners, Cursor, DragPhase, El, FONT_SEMIBOLD, NodeId, PointerButton, Role, Slot, Ui,
    div, text, text_input,
};
use oryn_words::{later, tr, translated};

use crate::carry::leads_to;
use crate::folder::{Crumb, Open, Travel};
use crate::header::Look;
use crate::icons::Glyph;
use crate::kit::{Kit, at, enable, line, show};
use crate::message::Message;

pub(crate) const HEIGHT: f32 = 34.;
/// The most folders of a path that are shown, in a wide window and in a narrow one.
const CRUMBS: [usize; 2] = [4, 1];
/// The most that the name of a folder in a path takes, and about what a letter
/// of it and all around it take.
const WIDEST: f32 = 260.;
const LETTER: f32 = 7.;
const AROUND: f32 = 30.;
/// The width of the search in a wide window, in one where it makes room for
/// the button for two panes, and in a narrow one.
const SEARCH: [f32; 3] = [238., 190., 160.];
/// The least width of the place after the path that a click turns into a field.
const EMPTY: f32 = 24.;
/// The most folders of the path at the top.
pub(crate) fn most(wide: bool) -> usize {
    CRUMBS[usize::from(!wide)]
}

/// What stands before the folder that was searched, in the path of its results.
const RESULTS: &str = later!("Results in");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

impl Side {
    pub fn of(self, what: &str) -> String {
        match self {
            Side::Left => tr!("{what} on the left", what = what),
            Side::Right => tr!("{what} on the right", what = what),
        }
    }
}

/// How many of the last folders of a path have room in a pane that is `width`
/// wide. The open folder and the one it is in always stay.
pub(crate) fn fitting(open: &Open, width: f32) -> usize {
    // What is left beside the edges, the mark for the other folders and the empty place.
    let mut room = width - 80.;
    if open.is_results() {
        room -= RESULTS.len() as f32 * LETTER + AROUND;
    }
    let last = open.trail.iter().rev().take(CRUMBS[0]);
    let fits = last.take_while(|crumb| {
        room -= (crumb.label.chars().count() as f32 * LETTER).min(WIDEST) + AROUND;
        room >= 0.
    });
    fits.count().max(2)
}

pub(crate) struct Toolbar {
    kit: Kit,
    look: Look,
    back: Slot,
    forward: Slot,
    /// The shortcuts on these two.
    keys: [Slot; 2],
    pub path: PathBar,
    search_box: Slot,
    /// The search field.
    field: Slot,
}

impl Toolbar {
    pub fn new(kit: Kit, look: Look) -> Toolbar {
        Toolbar {
            path: PathBar::new(kit.clone(), look.round(7.)),
            kit,
            look,
            back: Slot::default(),
            forward: Slot::default(),
            keys: Default::default(),
            search_box: Slot::default(),
            field: Slot::default(),
        }
    }

    /// The buttons back and forward, which stand in one of the two rows.
    pub fn steps_el(&self) -> El {
        let step = |at: usize, glyph, label: &str, message: Message, slot: &Slot| {
            let travel = [Travel::Back, Travel::Forward][at];
            let (menu, hold) = (self.kit.inbox.clone(), self.kit.inbox.clone());
            let shortcut = self.kit.shortcut(&message).slot(&self.keys[at]);
            let button = self.kit.icon_button(glyph, 18., label, message);
            Kit::with_shortcut(button, shortcut)
                .rounded(self.look.round(7.))
                .slot(slot)
                .on_press(move |ui, _, press| {
                    let lists = press.button == PointerButton::Secondary;
                    if lists {
                        menu.send(ui, Message::ListSteps(travel));
                    }
                    lists
                })
                .on_drag(move |ui, _, drag| match drag.phase {
                    DragPhase::Start => hold.send(ui, Message::HoldStep(Some(travel))),
                    DragPhase::Move => {}
                    DragPhase::End => hold.send(ui, Message::HoldStep(None)),
                })
        };
        let steps = match self.look {
            Look::Plain => div().flex_row().flex_shrink_0(),
            Look::Capsules => self.kit.capsule(),
        };
        steps
            .child(step(0, Glyph::Back, tr!("Back"), Message::Back, &self.back))
            .child(step(
                1,
                Glyph::Forward,
                tr!("Forward"),
                Message::Forward,
                &self.forward,
            ))
    }

    /// The row, with the way back at its start if it is here, and room for the `tools` at its end.
    pub fn el(&self, steps: Option<El>, tools: El) -> El {
        let kit = &self.kit;
        let (inbox, done) = (kit.inbox.clone(), kit.inbox.clone());
        let field = input(kit, tr!("Search"), "", &self.field, self.look.round(7.))
            .on_change(move |ui, id| {
                let text = ui.input_text(id).unwrap_or_default().to_string();
                inbox.send(ui, Message::Filter(text));
            })
            .on_submit(move |ui, _| done.send(ui, Message::FocusFiles));
        let path = match self.look {
            Look::Plain => div()
                .h(HEIGHT)
                .flex_row()
                .items_center()
                .pl(6.)
                .pr(4.)
                .rounded(9.)
                .bg(kit.colors.field),
            Look::Capsules => kit.capsule().pl(9.).pr(6.),
        };
        let path = path.flex_1().min_w_0().gap(2.).child(self.path.el()).child(
            div()
                .slot(&self.search_box)
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(8.)
                .pl(8.)
                .w(SEARCH[0])
                .text_color(kit.colors.muted)
                .child(kit.icon(Glyph::Search, 15.))
                .child(div().flex_1().min_w_0().overflow_hidden().child(field)),
        );
        let row = div()
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(8.)
            .children(steps)
            .child(path)
            .child(tools);
        match self.look {
            Look::Plain => row
                .h(52.)
                .px(12.)
                .border_b(1.)
                .border_color(kit.colors.line),
            Look::Capsules => row.h(48.).px(14.),
        }
    }

    /// Leaves the path its room. The search is narrower when the button for two
    /// panes is there `without_word`. Back and forward may show their `keys`.
    /// While the panes have the `paths`, the search takes the room of the one here.
    pub fn fit(&self, ui: &mut Ui, wide: bool, without_word: bool, keys: bool, paths: bool) {
        self.path.offer(ui, !paths);
        for key in self.keys.iter().map(at) {
            show(ui, key, Display::Block, keys);
        }
        let search = match (wide, without_word) {
            (false, _) => SEARCH[2],
            (true, true) => SEARCH[1],
            (true, false) => SEARCH[0],
        };
        ui.set_style(at(&self.search_box), |s| {
            s.size.width = Dimension::Length(search);
            s.flex_grow = if paths { 1. } else { 0. };
        });
    }

    pub fn show_keys(&self, ui: &mut Ui) {
        for (key, message) in self.keys.iter().zip([Message::Back, Message::Forward]) {
            ui.set_text(at(key), &self.kit.keys.label(&message));
        }
    }

    pub fn step(&self, travel: Travel) -> NodeId {
        at(match travel {
            Travel::Forward => &self.forward,
            _ => &self.back,
        })
    }

    /// Shows whether there is a way back and forward.
    pub fn show_steps(&self, ui: &mut Ui, back: bool, forward: bool) {
        enable(ui, at(&self.back), back);
        enable(ui, at(&self.forward), forward);
    }

    /// Shows which folder the search is for, and what is searched for in it.
    pub fn show_search(&self, ui: &mut Ui, open: &Open) {
        let field = at(&self.field);
        let words = match open.is_results() {
            true => tr!("Search the results").into(),
            false => tr!("Search {folder}", folder = open.label()),
        };
        ui.set_placeholder(field, &words);
        if ui.input_text(field) != Some(&open.filter) {
            ui.set_input_text(field, &open.filter);
        }
    }

    /// Whether what is typed goes into the search.
    pub fn is_searching(&self, ui: &Ui) -> bool {
        ui.focused() == self.field.get()
    }

    pub fn focus_search(&self, ui: &mut Ui) {
        ui.focus(at(&self.field));
    }

    pub fn clear_search(&self, ui: &mut Ui) {
        ui.set_input_text(at(&self.field), "");
    }
}

/// A field to type in, without a box of its own.
fn input(kit: &Kit, label: &str, initial: &str, slot: &Slot, radius: f32) -> El {
    text_input(initial)
        .slot(slot)
        .access_label(label)
        .w_full()
        .h(26.)
        .px(6.)
        .py(4.)
        .rounded(radius)
        .text_color(kit.colors.text)
        .focus_ring(kit.colors.accent, 2., -2.)
}

/// The path of a pane: the one at the top is of the active pane, or each of two
/// panes has its own above its files.
pub(crate) struct PathBar {
    kit: Kit,
    /// The radius of the field.
    radius: f32,
    /// The side of the pane that it stands in, or none at the top of the window.
    pub side: Option<Side>,
    root: Slot,
    /// The empty place after the path, which turns it into a field.
    empty: Slot,
}

impl PathBar {
    pub fn new(kit: Kit, radius: f32) -> PathBar {
        PathBar {
            kit,
            radius,
            side: None,
            root: Slot::default(),
            empty: Slot::default(),
        }
    }

    pub fn el(&self) -> El {
        div()
            .slot(&self.root)
            .role(Role::Group)
            .access_label(tr!("Path"))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex_row()
            .items_center()
            .gap(2.)
    }

    /// Says to a screen reader which of two panes it is the path of.
    pub fn stand(&mut self, ui: &mut Ui, side: Option<Side>) {
        self.side = side;
        let name = self.named(tr!("Path"));
        ui.set_access(self.root(), |a| a.label = Some(name));
    }

    fn named(&self, what: &str) -> String {
        match self.side {
            Some(side) => side.of(what),
            None => what.into(),
        }
    }

    /// Gives the field this radius, also while it is open.
    pub fn round(&mut self, ui: &mut Ui, radius: f32) {
        self.radius = radius;
        for node in ui.children(self.root()) {
            if ui.input_text(node).is_some() {
                ui.set_paint(node, |p| p.radius = Corners::all(radius));
            }
        }
    }

    /// What the path or the field stands in.
    pub fn root(&self) -> NodeId {
        at(&self.root)
    }

    /// Shows the bar, or hides it with nothing in it.
    pub fn offer(&self, ui: &mut Ui, shown: bool) {
        show(ui, self.root(), Display::Flex, shown);
        if !shown {
            ui.clear_children(self.root());
        }
    }

    /// Shows a field with this text in place of the path, until [`PathBar::show_path`].
    pub fn type_path(&self, ui: &mut Ui, slot: &Slot, initial: &str) {
        let (path, inbox) = (self.root(), &self.kit.inbox);
        let field = input(
            &self.kit,
            &self.named(tr!("Path")),
            initial,
            slot,
            self.radius,
        )
        .on_change(inbox.sends(Message::RetypePath))
        .on_submit(inbox.sends(Message::GoToPath));
        ui.clear_children(path);
        ui.append(path, field);
    }

    /// The button for that field, which is there while the path is.
    pub fn path_button(&self) -> Option<NodeId> {
        self.empty.get()
    }

    /// Marks the text of that field when its folder does not open.
    pub fn mark_path(&self, ui: &mut Ui, slot: &Slot, bad: bool) {
        let color = bad.then_some(self.kit.colors.danger);
        ui.set_paint(at(slot), |p| p.text_color = color);
    }

    /// Shows the way to the folder that is open in the pane with this `list` of
    /// files, or to the one that was searched: the last folders of it, and no more
    /// than `most`.
    pub fn show_path(&self, ui: &mut Ui, list: NodeId, open: &Open, most: usize) {
        let (path, trail) = (self.root(), &open.trail);
        ui.clear_children(path);
        if open.is_results() {
            let words = line(translated(RESULTS)).flex_shrink_0().px(8.);
            ui.append(path, words.text_color(self.kit.colors.muted));
        }
        let hidden = trail.len().saturating_sub(most);
        if hidden > 0 {
            ui.append(path, self.separator("… ›").pl(8.));
        }
        for (i, crumb) in trail.iter().enumerate().skip(hidden) {
            let last = i + 1 == trail.len();
            ui.append(path, self.crumb(list, crumb, last));
            if !last {
                ui.append(path, self.separator("›"));
            }
        }
        // A click in the empty place is for the button. At the top a drag moves the window.
        let empty = self
            .kit
            .control(
                &self.named(tr!("Type a path")),
                Message::TypePath.in_pane(list),
            )
            .slot(&self.empty)
            .flex_1()
            .min_w(EMPTY)
            .h(26.)
            .hover_bg(Color::TRANSPARENT)
            .cursor(Cursor::Text)
            .when(self.side.is_none(), |el| {
                el.child(self.kit.captions.moves_window(div().size_full()))
            });
        ui.append(path, empty);
    }

    fn crumb(&self, list: NodeId, crumb: &Crumb, last: bool) -> El {
        let colors = &self.kit.colors;
        let el = self.kit.control(
            &crumb.label,
            Message::Visit(crumb.path.clone()).in_pane(list),
        );
        leads_to(el, &self.kit.inbox, &crumb.label, &crumb.path)
            .h(26.)
            .px(8.)
            .min_w_0()
            .max_w(WIDEST)
            // In a pane the folders before the last one give way.
            .style(|s| s.flex_shrink = if last && self.side.is_some() { 0. } else { 1. })
            .text_color(if last { colors.text } else { colors.muted })
            .child(line(&crumb.label).when(last, |el| el.font_weight(FONT_SEMIBOLD)))
    }

    fn separator(&self, mark: &str) -> El {
        text(mark)
            .access_hidden()
            .whitespace_nowrap()
            .flex_shrink_0()
            .text_color(self.kit.colors.dim)
    }
}
