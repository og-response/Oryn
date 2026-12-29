use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::menu::menu_keys;
use super::palette::listed_keys;
use crate::actions::*;
use crate::keys;
use crate::scale::{logical, px};
use crate::theme::ui_font;
use oryn_core::keymap::pretty;
use oryn_core::settings::ToolbarPlace;

const BUTTON: f32 = 32.0;
const WIDEST_COLUMN: f32 = 90.0;
const BUTTON_EDGES: f32 = 16.0;
const KEYS_SIZE: f32 = 10.0;
const KEYS_GAP: f32 = 5.0;
const MENU_GAP: f32 = 14.0;
const SIDE_MENU_GAP: f32 = 22.0;

type Make = fn() -> Box<dyn Action>;

const TOOL_ACTIONS: [(&str, Make); 14] = [
    ("back", || Box::new(GoBack)),
    ("forward", || Box::new(GoForward)),
    ("up", || Box::new(GoParent)),
    ("new-file", || Box::new(NewFile)),
    ("new-folder", || Box::new(NewFolder)),
    ("rename", || Box::new(RenameItem)),
    ("duplicate", || Box::new(DuplicateItems)),
    ("delete", || Box::new(DeleteItems)),
    ("preview", || Box::new(QuickLook)),
    ("copy-to-other", || Box::new(CopyToOther)),
    ("move-to-other", || Box::new(MoveToOther)),
    ("view-list", || Box::new(ViewList)),
    ("view-grid", || Box::new(ViewGrid)),
    ("view-columns", || Box::new(ViewColumns)),
];

fn tool_keys(id: &str, cx: &App) -> Option<String> {
    let (_, make) = TOOL_ACTIONS.iter().find(|(tool, _)| *tool == id)?;
    let action = make();
    let live: Vec<String> = keys::strokes(action.name(), cx)
        .iter()
        .map(|s| pretty(s))
        .collect();
    let listed = listed_keys(action.name(), cx);
    live.iter()
        .find(|keys| Some(*keys) == listed.as_ref())
        .or(live.first())
        .map(|keys| menu_keys(keys, cfg!(target_os = "macos")))
}

/// How the toolbar of the window being drawn looks. `Workspace::tool` has no context, so the
/// workspace sets this when it renders and `ToolKeys` reads it when the same window is laid out.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct ToolbarLook {
    shortcuts: bool,
    column: Option<f32>,
    pub(super) extra_width: f32,
}

impl Global for ToolbarLook {}

impl ToolbarLook {
    pub(super) fn column_width(&self) -> f32 {
        self.column.unwrap_or(0.0)
    }
}

#[derive(IntoElement)]
pub(super) struct ToolKeys {
    pub id: &'static str,
    pub color: Hsla,
}

impl RenderOnce for ToolKeys {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = cx.try_global::<ToolbarLook>().copied().unwrap_or_default();
        let id = self.id;
        let keys = look.shortcuts.then(|| tool_keys(id, cx)).flatten();
        div()
            .flex_none()
            .when_some(look.column.filter(|_| look.shortcuts), |d, width| {
                d.w(px(width - BUTTON_EDGES)).text_center()
            })
            .when_some(keys, |d, keys| {
                let shown = keys.clone();
                d.when(look.column.is_none(), |d| d.pl(px(KEYS_GAP)))
                    .debug_selector(move || format!("tool-keys-{id}-{shown}"))
                    .text_size(px(KEYS_SIZE))
                    .line_height(px(12.0))
                    .text_color(self.color)
                    .truncate()
                    .child(keys)
            })
    }
}

fn text_width(text: String, window: &Window) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: font(ui_font()),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.into(), px(KEYS_SIZE), &[run], None);
    logical(line.width.as_f32()).ceil()
}

impl Workspace {
    pub(super) fn update_toolbar_look(&self, window: &Window, cx: &mut App) -> ToolbarLook {
        let shortcuts = self.settings.toolbar_shortcuts;
        let widths: Vec<f32> = TOOL_ACTIONS
            .iter()
            .filter(|_| shortcuts)
            .filter_map(|(id, _)| tool_keys(id, cx))
            .map(|keys| text_width(keys, window))
            .collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        let side = matches!(
            self.settings.toolbar_place,
            ToolbarPlace::Left | ToolbarPlace::Right
        );
        let look = ToolbarLook {
            shortcuts,
            column: side.then(|| (widest + BUTTON_EDGES).clamp(BUTTON, WIDEST_COLUMN)),
            extra_width: widths.iter().map(|w| w + KEYS_GAP).sum(),
        };
        if cx.try_global::<ToolbarLook>() != Some(&look) {
            cx.set_global(look);
        }
        look
    }

    /// Where a menu of the toolbar opens for a click at `at`: away from the window edge the
    /// toolbar sits on, so the menu does not land under the pointer. `top` is the offset at the top.
    pub(super) fn toolbar_menu_place(
        &self,
        at: Point<Pixels>,
        top: Point<Pixels>,
    ) -> (Point<Pixels>, Anchor) {
        match self.settings.toolbar_place {
            ToolbarPlace::Top => (at + top, Anchor::TopLeft),
            ToolbarPlace::Bottom => (point(at.x + top.x, at.y - px(MENU_GAP)), Anchor::BottomLeft),
            ToolbarPlace::Left => (point(at.x + px(SIDE_MENU_GAP), at.y), Anchor::TopLeft),
            ToolbarPlace::Right => (point(at.x - px(SIDE_MENU_GAP), at.y), Anchor::TopRight),
        }
    }
}
