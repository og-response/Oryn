use organza::style::LengthPercentageAuto;
use organza::{Fit, Image, ImageFill, ImageId, NodeId, Slot, Ui, div, text};
use oryn_words::tr;

use super::sound::round;
use super::{Act, PAD, facts_row};
use crate::contents::Film;
use crate::icons::Glyph;
use crate::kit::{Kit, at};

const PLAY: f32 = 64.;

pub(super) fn show(ui: &mut Ui, kit: &Kit, body: NodeId, film: Film) -> Option<ImageId> {
    let picture = film.picture.filter(Image::is_well_formed);
    let id = picture.map(|picture| ui.add_image(picture));
    let place = Slot::default();
    let mut screen = div()
        .slot(&place)
        .w_full()
        .flex_1()
        .min_h_0()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(14.)
        .rounded(10.)
        .overflow_hidden()
        .bg(kit.colors.field)
        .child(round(kit, PLAY, Act::Play).child(kit.icon(Glyph::Play, 26.)));
    if id.is_none() {
        let words = tr!("There is no picture of this video");
        screen = screen.child(text(words).text_color(kit.colors.muted));
    }
    let whole = LengthPercentageAuto::Percent(1.);
    let hint = text(tr!("Play opens the video in its own program"));
    let el = div()
        .size_full()
        .style(|s| s.max_size.height = whole)
        .flex_col()
        .items_center()
        .gap(12.)
        .px(PAD)
        .py(PAD / 2.)
        .child(screen)
        .child(facts_row(kit, &film.facts))
        .child(hint.text_color(kit.colors.dim));
    ui.append(body, el);
    let fill = id.map(|id| ImageFill {
        id,
        fit: Fit::Contain,
        hole: None,
    });
    ui.set_paint(at(&place), |p| p.image = fill);
    id
}
