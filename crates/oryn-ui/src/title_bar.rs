use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::style::Display;
use organza::{Color, El, NodeId, Role, Slot, Ui, div};
use oryn_words::tr;

use crate::header::ROW;
use crate::icons::Glyph;
use crate::kit::{Kit, at, show};
use crate::system::{MAC, WINDOWS};
use crate::theme::{CLOSE, CLOSE_PRESSED};

const BUTTON: f32 = 46.;
const PICTURE: f32 = 10.;
const GRIP: f32 = 40.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBar {
    System,
    Mac,
    Page,
}

impl TitleBar {
    pub const HERE: TitleBar = if MAC {
        TitleBar::Mac
    } else if WINDOWS {
        TitleBar::Page
    } else {
        TitleBar::System
    };
}

#[derive(Clone)]
pub(crate) struct Captions {
    bar: TitleBar,
    maximized: Rc<Cell<bool>>,
    buttons: Rc<RefCell<Vec<Maximize>>>,
}

#[derive(Clone, Default)]
struct Maximize {
    button: Slot,
    grow: Slot,
    shrink: Slot,
}

impl Captions {
    pub fn new(bar: TitleBar, maximized: bool) -> Captions {
        Captions {
            bar,
            maximized: Rc::new(Cell::new(maximized)),
            buttons: Rc::default(),
        }
    }

    pub fn bar(&self) -> TitleBar {
        self.bar
    }

    pub fn moves_window(&self, row: El) -> El {
        row.when(self.bar != TitleBar::System, El::window_drag)
    }

    pub fn end_row(&self, kit: &Kit, row: El) -> El {
        if self.bar != TitleBar::Page {
            return row;
        }
        row.pr(0.)
            .child(div().flex_1().min_w(GRIP))
            .child(self.el(kit))
    }

    pub fn height(&self) -> f32 {
        if self.bar == TitleBar::Page { ROW } else { 0. }
    }

    pub fn over(&self, kit: &Kit, veil: El) -> El {
        if self.bar != TitleBar::Page {
            return veil;
        }
        let row = div()
            .absolute()
            .left(0.)
            .top(0.)
            .w_full()
            .h(ROW)
            .flex_row()
            .justify_end()
            .on_press(|_, _, _| true)
            .child(self.el(kit));
        veil.child(self.moves_window(row))
    }

    pub fn show(&self, ui: &mut Ui, maximized: bool) {
        let mut buttons = self.buttons.borrow_mut();
        buttons.retain(|button| button.is_there(ui));
        if self.maximized.replace(maximized) == maximized {
            return;
        }
        for button in buttons.iter() {
            button.show(ui, maximized);
        }
    }

    fn el(&self, kit: &Kit) -> El {
        let maximized = self.maximized.get();
        let maximize = Maximize::default();
        let picture = |glyph, slot: &Slot, shown: bool| {
            let picture = kit.icon(glyph, PICTURE).slot(slot);
            picture.when(!shown, El::hidden)
        };
        let pictures = [
            picture(Glyph::Maximize, &maximize.grow, !maximized),
            picture(Glyph::Restore, &maximize.shrink, maximized),
        ];
        let row = div()
            .role(Role::Group)
            .access_label(tr!("Window"))
            .h(ROW)
            .flex_shrink_0()
            .flex_row()
            .text_color(kit.colors.muted)
            .child(
                button(kit, tr!("Minimize"), |ui, _| ui.minimize_window())
                    .child(kit.icon(Glyph::Minimize, PICTURE)),
            )
            .child(
                button(kit, name(maximized), |ui, _| ui.toggle_maximize_window())
                    .slot(&maximize.button)
                    .window_maximize_button()
                    .children(pictures),
            )
            .child(
                button(kit, tr!("Close window"), |ui, _| ui.close_window())
                    .hover_bg(CLOSE)
                    .active_bg(CLOSE_PRESSED)
                    .hover_text_color(Color::WHITE)
                    .child(kit.icon(Glyph::CloseWindow, PICTURE)),
            );
        self.buttons.borrow_mut().push(maximize);
        row
    }
}

impl Maximize {
    fn is_there(&self, ui: &Ui) -> bool {
        self.button.get().is_some_and(|id| ui.style(id).is_some())
    }

    fn show(&self, ui: &mut Ui, maximized: bool) {
        show(ui, at(&self.grow), Display::Block, !maximized);
        show(ui, at(&self.shrink), Display::Block, maximized);
        ui.set_access(at(&self.button), |a| a.label = Some(name(maximized).into()));
    }
}

fn name(maximized: bool) -> &'static str {
    if maximized {
        tr!("Restore")
    } else {
        tr!("Maximize")
    }
}

fn button(kit: &Kit, label: &str, act: impl FnMut(&mut Ui, NodeId) + 'static) -> El {
    div()
        .role(Role::Button)
        .access_label(label)
        .w(BUTTON)
        .h_full()
        .flex_row()
        .items_center()
        .justify_center()
        .hover_bg(kit.colors.hover)
        .hover_text_color(kit.colors.text)
        .active_bg(kit.colors.segment)
        .on_click(act)
}
