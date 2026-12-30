//! Back, forward, the path with the search in it, and how the files are shown.

use organza::style::{Dimension, Display};
use organza::{
    AccessValue, Color, Cursor, El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div, text, text_input,
};

use crate::carry::leads_to;
use crate::folder::{Crumb, Open};
use crate::header::{Look, moves_window};
use crate::icons::Glyph;
use crate::kit::{Kit, at, enable, line, show};
use crate::message::Message;
use crate::view::Mode;

const HEIGHT: f32 = 34.;
/// The most folders of a path that are shown, in a wide window and in a narrow one.
const CRUMBS: [usize; 2] = [4, 1];
/// The width of the search in a wide window, in one where it makes room for
/// the button for two panes, and in a narrow one.
const SEARCH: [f32; 3] = [238., 190., 160.];
/// The least width of the place after the path that a click turns into a field.
const EMPTY: f32 = 24.;

pub(crate) struct Toolbar {
    kit: Kit,
    look: Look,
    back: Slot,
    forward: Slot,
    path: Slot,
    /// The empty place after the path, which turns it into a field.
    empty: Slot,
    search_box: Slot,
    /// The search field.
    field: Slot,
    /// The button of the View panel, its icon and its word.
    view: Slot,
    view_icon: Slot,
    view_word: Slot,
    panes: Slot,
    /// The word on that button, beside the sidebar.
    panes_word: Slot,
    details: Slot,
}

impl Toolbar {
    pub fn new(kit: Kit, look: Look) -> Toolbar {
        Toolbar {
            kit,
            look,
            back: Slot::default(),
            forward: Slot::default(),
            path: Slot::default(),
            empty: Slot::default(),
            search_box: Slot::default(),
            field: Slot::default(),
            view: Slot::default(),
            view_icon: Slot::default(),
            view_word: Slot::default(),
            panes: Slot::default(),
            panes_word: Slot::default(),
            details: Slot::default(),
        }
    }

    /// The buttons back and forward, which stand in one of the two rows.
    pub fn steps_el(&self) -> El {
        let step = |glyph, label: &str, message: Message, slot: &Slot| {
            self.kit
                .icon_button(glyph, 18., label, message)
                .rounded(self.round(7.))
                .slot(slot)
        };
        let steps = match self.look {
            Look::Plain => div().flex_row().flex_shrink_0(),
            Look::Capsules => self.kit.capsule(),
        };
        steps
            .child(step(Glyph::Back, "Back", Message::Back, &self.back))
            .child(step(
                Glyph::Forward,
                "Forward",
                Message::Forward,
                &self.forward,
            ))
    }

    /// The radius of a control: its own, or that of a capsule it is in.
    fn round(&self, own: f32) -> f32 {
        match self.look {
            Look::Plain => own,
            Look::Capsules => 15.,
        }
    }

    /// The row, with the way back at its start if it is here.
    pub fn el(&self, steps: Option<El>) -> El {
        let kit = &self.kit;
        let (inbox, done) = (kit.inbox.clone(), kit.inbox.clone());
        let field = self
            .input("Search", "", &self.field)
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
        let path = path
            .flex_1()
            .min_w_0()
            .gap(2.)
            .child(
                div()
                    .slot(&self.path)
                    .role(Role::Group)
                    .access_label("Path")
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex_row()
                    .items_center()
                    .gap(2.),
            )
            .child(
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
        let new = self
            .button("New folder", Message::NewFolder)
            .child(kit.icon(Glyph::Plus, 15.))
            .child(text("New").whitespace_nowrap());
        let details = kit
            .icon_button(Glyph::Details, 17., "Details", Message::ToggleDetails)
            .rounded(self.round(7.))
            .slot(&self.details);
        let row = div().flex_shrink_0().flex_row().items_center().gap(8.);
        let panes = match self.look {
            Look::Plain => self
                .button("Two panes", Message::TogglePanes)
                .child(kit.icon(Glyph::Panes, 17.))
                .child(text("Two panes").slot(&self.panes_word).whitespace_nowrap()),
            Look::Capsules => kit
                .icon_button(Glyph::Panes, 17., "Two panes", Message::TogglePanes)
                .rounded(self.round(7.)),
        };
        let panes = panes.slot(&self.panes);
        match self.look {
            Look::Plain => row
                .h(52.)
                .px(12.)
                .border_b(1.)
                .border_color(kit.colors.line)
                .children(steps)
                .child(path)
                .child(new)
                .child(self.view_el())
                .child(panes)
                .child(details),
            Look::Capsules => {
                let group = kit.capsule().gap(2.);
                row.h(48.).px(14.).children(steps).child(path).child(
                    group
                        .child(new)
                        .child(self.view_el())
                        .child(panes)
                        .child(details),
                )
            }
        }
    }

    /// A button with an icon and a word, on a field of its own or in a capsule.
    fn button(&self, label: &str, message: Message) -> El {
        let button = self.kit.control(label, message).gap(7.).px(11.);
        match self.look {
            Look::Plain => button.h(HEIGHT).rounded(9.).bg(self.kit.colors.field),
            Look::Capsules => button.h(30.).rounded(self.round(9.)),
        }
    }

    /// Leaves out what a narrow window has no room for. `word` is the one on
    /// the button for two panes.
    pub fn fit(&self, ui: &mut Ui, [wide, word]: [bool; 2], panes: bool, details: bool) {
        show(ui, at(&self.panes), Display::Flex, panes);
        if let Some(text) = self.panes_word.get() {
            show(ui, text, Display::Block, word);
        }
        show(ui, at(&self.details), Display::Flex, details);
        let search = match (wide, panes && !word) {
            (false, _) => SEARCH[2],
            (true, true) => SEARCH[1],
            (true, false) => SEARCH[0],
        };
        ui.set_style(at(&self.search_box), |s| {
            s.size.width = Dimension::Length(search);
        });
    }

    /// A field to type in, without a box of its own.
    fn input(&self, label: &str, initial: &str, slot: &Slot) -> El {
        text_input(initial)
            .slot(slot)
            .access_label(label)
            .w_full()
            .h(26.)
            .px(6.)
            .py(4.)
            .rounded(self.round(7.))
            .text_color(self.kit.colors.text)
            .focus_ring(self.kit.colors.accent, 2., -2.)
    }

    /// Shows a field with this text in place of the path, until [`Toolbar::show_path`].
    pub fn type_path(&self, ui: &mut Ui, slot: &Slot, initial: &str) {
        let (path, inbox) = (at(&self.path), &self.kit.inbox);
        let field = self
            .input("Path", initial, slot)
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

    /// Shows the way to the folder that is open.
    pub fn show_path(&self, ui: &mut Ui, trail: &[Crumb], wide: bool) {
        let path = at(&self.path);
        ui.clear_children(path);
        let hidden = trail.len().saturating_sub(CRUMBS[usize::from(!wide)]);
        if hidden > 0 {
            ui.append(path, self.separator("… ›").pl(8.));
        }
        for (i, crumb) in trail.iter().enumerate().skip(hidden) {
            let last = i + 1 == trail.len();
            ui.append(path, self.crumb(crumb, last));
            if !last {
                ui.append(path, self.separator("›"));
            }
        }
        // A click in the empty place is for the button, and a drag moves the window.
        let empty = self
            .kit
            .control("Type a path", Message::TypePath)
            .slot(&self.empty)
            .flex_1()
            .min_w(EMPTY)
            .h(26.)
            .hover_bg(Color::TRANSPARENT)
            .cursor(Cursor::Text)
            .child(moves_window(div().size_full()));
        ui.append(path, empty);
    }

    /// Shows whether there is a way back and forward.
    pub fn show_steps(&self, ui: &mut Ui, back: bool, forward: bool) {
        enable(ui, at(&self.back), back);
        enable(ui, at(&self.forward), forward);
    }

    fn crumb(&self, crumb: &Crumb, last: bool) -> El {
        let colors = &self.kit.colors;
        let el = self
            .kit
            .control(&crumb.label, Message::Visit(crumb.path.clone()));
        leads_to(el, &self.kit.inbox, &crumb.label, &crumb.path)
            .h(26.)
            .px(8.)
            .min_w_0()
            .max_w(260.)
            .style(|s| s.flex_shrink = 1.)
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

    /// Shows which folder the search is for, and what is searched for in it.
    pub fn show_search(&self, ui: &mut Ui, open: &Open) {
        let field = at(&self.field);
        ui.set_placeholder(field, &format!("Search {}", open.label()));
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

    /// Shows the name and the icon of the view, and whether there are two panes
    /// and the details are open.
    pub fn show_view(&self, ui: &mut Ui, mode: Mode, panes: bool, details: bool) {
        let (kit, label) = (&self.kit, mode.label());
        ui.set_access(at(&self.view), |a| a.label = Some(format!("View: {label}")));
        ui.set_text(at(&self.view_word), label);
        if let Some(icon) = kit.icons.get(mode.glyph()) {
            ui.set_icon(at(&self.view_icon), icon);
        }
        let fill = match self.look {
            Look::Plain => kit.colors.field,
            Look::Capsules => kit.colors.segment,
        };
        for (slot, on) in [(&self.panes, panes), (&self.details, details)] {
            ui.set_access(at(slot), |a| a.value = AccessValue::Toggled(on));
            ui.set_paint(at(slot), |p| {
                p.bg = if on { fill } else { Color::TRANSPARENT };
                p.text_color = Some(if on {
                    kit.colors.text
                } else {
                    kit.colors.muted
                });
            });
        }
    }

    fn view_el(&self) -> El {
        let kit = &self.kit;
        self.button("View", Message::ToggleViewPanel)
            .slot(&self.view)
            .role(Role::PopUpButton)
            .child(kit.icon(Mode::default().glyph(), 16.).slot(&self.view_icon))
            .child(text("").slot(&self.view_word).whitespace_nowrap())
            .child(kit.icon(Glyph::Down, 12.))
    }

    /// The button under which the View panel opens.
    pub fn view_button(&self) -> NodeId {
        at(&self.view)
    }
}
