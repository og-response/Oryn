use organza::{El, Slot, Ui, div};

use crate::kit::{CAPSULE, Kit, at};
use crate::settings::ToolbarPlace;
use crate::strip::{Strip, TAB};
use crate::toolbar::Toolbar;
use crate::tools::Tools;
pub(crate) const ROW: f32 = 46.;
pub(crate) const GAP: f32 = 8.;
pub(crate) const WINDOW_BUTTONS: (f64, f64) = (18., 16.);
const AFTER: f32 = 12.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Plain,
    Capsules,
}

impl Look {
    pub fn round(self, own: f32) -> f32 {
        match self {
            Look::Plain => own,
            Look::Capsules => 15.,
        }
    }

    fn tallest_tab(self) -> f32 {
        match self {
            Look::Plain => TAB,
            Look::Capsules => CAPSULE,
        }
    }

    pub fn above_toolbar(self) -> f32 {
        GAP - (ROW - self.tallest_tab()) / 2.
    }
}

pub(crate) struct Header {
    kit: Kit,
    look: Look,
    root: Slot,
    /// Where the search field is, in every look.
    pub search: Slot,
    pub strip: Strip,
    pub toolbar: Toolbar,
    pub tools: Tools,
}

impl Header {
    pub fn new(kit: Kit, look: Look) -> Header {
        let search = Slot::default();
        Header {
            look,
            root: Slot::default(),
            strip: Strip::new(kit.clone(), look),
            toolbar: Toolbar::new(kit.clone(), look, search.clone()),
            search,
            tools: Tools::new(kit.clone()),
            kit,
        }
    }

    pub fn el(&self) -> El {
        div()
            .slot(&self.root)
            .flex_shrink_0()
            .flex_col()
            .children(self.rows())
    }

    fn rows(&self) -> [El; 2] {
        let steps = self.toolbar.steps_el();
        let (first, second) = match self.look {
            Look::Plain => (Some(steps), None),
            Look::Capsules => (None, Some(steps)),
        };
        [
            self.kit.captions.moves_window(self.strip.el(first)),
            self.kit
                .captions
                .moves_window(self.toolbar.el(second, self.tools.spot(ToolbarPlace::Top))),
        ]
    }

    pub fn look(&self) -> Look {
        self.look
    }
    pub fn dress(&mut self, ui: &mut Ui, look: Look) {
        let root = at(&self.root);
        ui.clear_children(root);
        self.look = look;
        self.strip = Strip::new(self.kit.clone(), look);
        self.toolbar = Toolbar::new(self.kit.clone(), look, self.search.clone());
        for row in self.rows() {
            ui.append(root, row);
        }
    }
}
pub(crate) fn beside_buttons(ui: &Ui, edge: f32) -> f32 {
    ui.window_buttons()
        .map_or(edge, |buttons| buttons.right() + AFTER)
}
