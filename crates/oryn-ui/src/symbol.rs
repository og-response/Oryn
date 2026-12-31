use organza::style::Display;
use organza::{Color, El, FONT_BOLD, Fit, Gradient, ImageFill, ImageId, Slot, Ui, div, text};

use crate::icons::Glyph;
use crate::kind::Kind;
use crate::kit::{Kit, at, show};
use crate::theme::ON_TONE;

const SHEET: (f32, f32) = (24., 30.);
const FOLDER: (f32, f32) = (24., 20.);
const BADGE_FROM: f32 = 48.;
const LEAN: f32 = 165.;

#[derive(Default)]
pub(crate) struct Symbol {
    folder: Slot,
    sheet: Slot,
    glyph: Slot,
    badge: Slot,
    picture: Slot,
}

#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub width: f32,
    pub height: f32,
    pub folder: f32,
    pub radius: f32,
}

impl Symbol {
    pub fn el(&self, kit: &Kit, frame: Frame) -> El {
        let Frame {
            width,
            height,
            radius,
            ..
        } = frame;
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
            .child(self.folder(kit, frame))
            .child(self.sheet(kit, height))
            .child(picture)
    }

    fn folder(&self, kit: &Kit, frame: Frame) -> El {
        let (back, front) = kit.colors.folder;
        let (width, height) = (frame.folder, frame.height);
        let unit = (width / FOLDER.0).min(height / FOLDER.1);
        let left = (width - FOLDER.0 * unit) / 2.;
        let top = (height - FOLDER.1 * unit) / 2.;
        let edge = div()
            .absolute()
            .left(1.6 * unit)
            .right(1.6 * unit)
            .top(0.)
            .h((0.28 * unit).max(0.5))
            .bg(Color::WHITE.opacity(0.55));
        let cover = div()
            .absolute()
            .left(left + 2. * unit)
            .top(top + 6.8 * unit)
            .w(20. * unit)
            .h(12.2 * unit)
            .rounded(2.2 * unit)
            .bg_gradient(180., front.lerp(Color::WHITE, 0.28), front)
            .child(edge);
        let behind = kit.shape(Glyph::FolderBack).absolute().left(0.).top(0.);
        div()
            .slot(&self.folder)
            .relative()
            .w(width)
            .h(height)
            .child(behind.size_full().text_color(back))
            .child(cover)
            .hidden()
    }

    fn sheet(&self, kit: &Kit, height: f32) -> El {
        let unit = height / SHEET.1;
        let lettered = height >= BADGE_FROM;
        let (size, top) = if lettered { (10.8, 8.4) } else { (13., 7.5) };
        let glyph = kit
            .shape(Glyph::Lines)
            .slot(&self.glyph)
            .absolute()
            .left((21. - size) / 2. * unit)
            .top(top * unit)
            .size(size * unit)
            .text_color(ON_TONE);
        let badge = text("")
            .slot(&self.badge)
            .absolute()
            .left(0.)
            .right(0.)
            .top(20.6 * unit)
            .text_center()
            .whitespace_nowrap()
            .text_size(4.2 * unit)
            .line_height(5. * unit)
            .font_weight(FONT_BOLD)
            .text_color(ON_TONE);
        div()
            .slot(&self.sheet)
            .relative()
            .w(21. * unit)
            .h(28. * unit)
            .rounded(3.6 * unit)
            .child(glyph)
            .child(badge.when(!lettered, El::hidden))
            .hidden()
    }

    pub fn show(&self, ui: &mut Ui, kit: &Kit, kind: &Kind, picture: Option<ImageId>) {
        show(ui, at(&self.picture), Display::Block, picture.is_some());
        let fill = picture.map(|id| ImageFill {
            id,
            fit: Fit::Cover,
            hole: None,
        });
        ui.set_paint(at(&self.picture), |p| p.image = fill);
        let folder = matches!(kind, Kind::Folder);
        let symbol = |ui: &mut Ui, slot, shown| {
            show(ui, at(slot), Display::Block, shown && picture.is_none());
        };
        symbol(ui, &self.folder, folder);
        symbol(ui, &self.sheet, !folder);
        if let Kind::Document { badge, sort, .. } = kind {
            let (from, to) = sort.tones();
            ui.set_paint(at(&self.sheet), |p| {
                p.gradient = Some(Gradient {
                    angle: LEAN,
                    from,
                    to,
                });
            });
            if let Some(icon) = kit.icons.get(sort.glyph()) {
                ui.set_icon(at(&self.glyph), icon);
            }
            ui.set_text(at(&self.badge), badge);
        }
    }
}
