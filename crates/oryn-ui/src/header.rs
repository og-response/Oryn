//! The top of the window: the tabs, the path and the buttons. The window has
//! no title bar of the system on macOS, so it is moved from here.

use organza::{El, Slot, Ui, div};

use crate::kit::{Kit, at};
use crate::settings::ToolbarPlace;
use crate::strip::Strip;
use crate::system::MAC;
use crate::toolbar::Toolbar;
use crate::tools::Tools;

/// The height of the first row, over the sidebar too.
pub(crate) const ROW: f32 = 48.;
/// Where the first button of macOS goes. They are 14 high, so they are in the
/// middle of the first row.
pub(crate) const WINDOW_BUTTONS: (f64, f64) = (18., 17.);
/// The space after the buttons of macOS.
const AFTER: f32 = 12.;

/// How the top of the window looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// Beside the sidebar.
    Plain,
    /// Over the whole window, without a sidebar: what belongs together is in a capsule.
    Capsules,
}

impl Look {
    /// The radius of a control: its own, or that of a capsule it is in.
    pub fn round(self, own: f32) -> f32 {
        match self {
            Look::Plain => own,
            Look::Capsules => 15.,
        }
    }
}

pub(crate) struct Header {
    kit: Kit,
    look: Look,
    root: Slot,
    pub strip: Strip,
    pub toolbar: Toolbar,
    pub tools: Tools,
}

impl Header {
    pub fn new(kit: Kit, look: Look) -> Header {
        Header {
            look,
            root: Slot::default(),
            strip: Strip::new(kit.clone(), look),
            toolbar: Toolbar::new(kit.clone(), look),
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
        // Beside the sidebar the way back is before the tabs, else before the path.
        let steps = self.toolbar.steps_el();
        let (first, second) = match self.look {
            Look::Plain => (Some(steps), None),
            Look::Capsules => (None, Some(steps)),
        };
        [
            moves_window(self.strip.el(first)),
            moves_window(self.toolbar.el(second, self.tools.spot(ToolbarPlace::Top))),
        ]
    }

    pub fn look(&self) -> Look {
        self.look
    }

    /// Takes on a look, with new rows that show nothing yet. [`Tools::dress`] has to follow.
    pub fn dress(&mut self, ui: &mut Ui, look: Look) {
        let root = at(&self.root);
        ui.clear_children(root);
        self.look = look;
        self.strip = Strip::new(self.kit.clone(), look);
        self.toolbar = Toolbar::new(self.kit.clone(), look);
        for row in self.rows() {
            ui.append(root, row);
        }
    }
}

/// Has the empty places of a row move the window, where the system has no title bar for that.
pub(crate) fn moves_window(row: El) -> El {
    row.when(MAC, El::window_drag)
}

/// Where a row that is `edge` from the left of the window begins, after the buttons of macOS.
pub(crate) fn beside_buttons(ui: &Ui, edge: f32) -> f32 {
    ui.window_buttons()
        .map_or(edge, |buttons| buttons.right() + AFTER)
}
