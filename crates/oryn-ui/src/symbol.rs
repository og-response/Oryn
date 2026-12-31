//! The symbol of a file: a folder, a sheet with its ending on a band, or a
//! picture of what is in it.

use organza::style::Display;
use organza::{El, FONT_BOLD, Fit, ImageFill, ImageId, Slot, Ui, div, text};

use crate::icons::Glyph;
use crate::kind::Kind;
use crate::kit::{Kit, at, show};
use crate::theme::ON_TONE;

/// The view box of a sheet.
const SHEET: (f32, f32) = (24., 30.);

/// The nodes of a symbol. It holds all three looks and shows one, so a tile
/// that scrolls on to another file makes no nodes.
#[derive(Default)]
pub(crate) struct Symbol {
    folder: Slot,
    sheet: Slot,
    band: Slot,
    badge: Slot,
    picture: Slot,
}

/// The box of a symbol, in logical pixels.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    /// A picture fills all of it.
    pub width: f32,
    pub height: f32,
    /// How wide a folder may be.
    pub folder: f32,
    /// The corners of a picture.
    pub radius: f32,
}

impl Symbol {
    pub fn el(&self, kit: &Kit, frame: Frame) -> El {
        let Frame {
            width,
            height,
            folder,
            radius,
        } = frame;
        let whole = |glyph| kit.shape(glyph).absolute().left(0.).top(0.).size_full();
        let folder = div()
            .slot(&self.folder)
            .relative()
            .w(folder)
            .h(height)
            .child(whole(Glyph::FolderBack).text_color(kit.colors.folder.0))
            .child(whole(Glyph::FolderFront).text_color(kit.colors.folder.1))
            .hidden();
        let unit = height / SHEET.1;
        let band = div()
            .slot(&self.band)
            .absolute()
            .left(2. * unit)
            .top(14. * unit)
            .w(21. * unit)
            .h(9. * unit)
            .flex_row()
            .items_center()
            .justify_center()
            .child(
                text("")
                    .slot(&self.badge)
                    .whitespace_nowrap()
                    .text_size(6.2 * unit)
                    .line_height(9. * unit)
                    .font_weight(FONT_BOLD)
                    .text_color(ON_TONE),
            );
        let sheet = div()
            .slot(&self.sheet)
            .relative()
            .w(SHEET.0 * unit)
            .h(height)
            .child(whole(Glyph::Sheet).text_color(kit.colors.paper))
            .child(whole(Glyph::SheetEdge).text_color(kit.colors.fold))
            .child(whole(Glyph::SheetFold).text_color(kit.colors.fold))
            .child(band)
            .hidden();
        let picture = div()
            .slot(&self.picture)
            .w(width)
            .h(height)
            .rounded(radius)
            .hidden();
        div()
            .flex_row()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(width)
            .h(height)
            .child(folder)
            .child(sheet)
            .child(picture)
    }

    /// Shows what stands for a file of this kind, or its picture when there is one.
    pub fn show(&self, ui: &mut Ui, kind: &Kind, picture: Option<ImageId>) {
        show(ui, at(&self.picture), Display::Block, picture.is_some());
        // An image that is gone must not stay in the paint.
        let fill = picture.map(|id| ImageFill {
            id,
            fit: Fit::Cover,
            hole: None,
        });
        ui.set_paint(at(&self.picture), |p| p.image = fill);
        let folder = matches!(kind, Kind::Folder);
        show(
            ui,
            at(&self.folder),
            Display::Block,
            folder && picture.is_none(),
        );
        show(
            ui,
            at(&self.sheet),
            Display::Block,
            !folder && picture.is_none(),
        );
        if let Kind::Document { badge, tone, .. } = kind {
            ui.set_bg(at(&self.band), *tone);
            ui.set_text(at(&self.badge), badge);
        }
    }
}
