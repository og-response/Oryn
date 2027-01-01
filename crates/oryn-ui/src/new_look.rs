use organza::{Color, El, NodeId, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::icons::Glyph;
use crate::kit::Kit;
use crate::settings::Settings;
use crate::sidebar::PlaceKind;
use crate::symbol::{self, Frame};
use crate::theme::{Backdrop, Layout, Skin, Theme};

const HEIGHT: f32 = 176.;
const BAR: f32 = 22.;
const PLACES: [(PlaceKind, f32); 5] = [
    (PlaceKind::Home, 34.),
    (PlaceKind::Recent, 46.),
    (PlaceKind::Documents, 58.),
    (PlaceKind::Downloads, 50.),
    (PlaceKind::Pictures, 40.),
];
const FOLDERS: [f32; 4] = [38., 48., 32., 44.];
const CHOSEN: usize = 1;

/// Asks once whether to take the look of Rolyn.
pub(crate) struct NewLookDialog {
    pub node: NodeId,
    pub theme: Theme,
}

impl NewLookDialog {
    pub fn ask(ui: &mut Ui, kit: &Kit, settings: &Settings) -> NewLookDialog {
        let skin = settings.skin();
        let theme = skin.theme.softened();
        let words = tr!("Would you like to try the new look of Oryn?");
        let back = tr!(
            "You can go back at any time in Settings, under Appearance. The new look is the theme “{new}” there, and yours now is “{now}”.",
            new = theme.label(),
            now = Theme::choice(settings.theme)
        );
        let content = div()
            .flex_col()
            .gap(8.)
            .p(22.)
            .child(preview(kit, Skin { theme, ..skin }))
            .child(title(words).pt(10.))
            .child(text(back).text_color(kit.colors.muted));
        let bar = Bar::default();
        let node = dialog::open(ui, kit, words, (480., None), content, &bar);
        bar.show(ui, kit, tr!("Try the new look"), true, "", false);
        bar.call_cancel(ui, tr!("Keep my look"));
        bar.focus(ui);
        NewLookDialog { node, theme }
    }
}

/// A small window in this look. It gives way when the real one is low.
fn preview(kit: &Kit, skin: Skin) -> El {
    let skin = Skin {
        layout: Layout::Islands,
        backdrop: Backdrop::None,
        ..skin
    };
    let kit = &Kit::new(
        skin,
        kit.icons.clone(),
        kit.inbox.clone(),
        kit.keys.clone(),
        kit.captions.clone(),
    );
    let colors = &kit.colors;
    let places = PLACES.map(|(place, width)| {
        let row = div().flex_row().items_center().gap(8.);
        row.child(place.icon(kit)).child(word(kit, width))
    });
    let path = div()
        .flex_1()
        .h(BAR)
        .px(10.)
        .rounded(BAR / 2.)
        .bg(colors.card)
        .flex_row()
        .items_center()
        .child(word(kit, 72.));
    let add = div()
        .size(BAR)
        .rounded_full()
        .bg(kit.main().0)
        .text_color(kit.main().1)
        .flex_row()
        .items_center()
        .justify_center()
        .child(kit.icon(Glyph::Plus, 12.));
    let folders = FOLDERS.into_iter().enumerate().map(|(index, width)| {
        let frame = Frame {
            width: 46.,
            height: 38.,
            folder: 46.,
            radius: 0.,
        };
        div()
            .flex_col()
            .items_center()
            .gap(8.)
            .px(10.)
            .py(10.)
            .rounded(14.)
            .bg(if index == CHOSEN {
                colors.selected
            } else {
                Color::TRANSPARENT
            })
            .child(symbol::folder(kit, frame))
            .child(word(kit, width))
    });
    let files = div()
        .flex_1()
        .min_h_0()
        .rounded(16.)
        .bg(colors.card)
        .overflow_hidden()
        .flex_row()
        .items_center()
        .justify_center()
        .children(folders);
    let light = colors.window.lerp(colors.fill, 0.16);
    div()
        .access_hidden()
        .ignore_pointer()
        .h(HEIGHT)
        .min_h_0()
        .overflow_hidden()
        .flex_row()
        .gap(14.)
        .p(12.)
        .rounded(18.)
        .border(1.)
        .border_color(colors.line)
        .bg_gradient(180., light, colors.window)
        .child(div().flex_col().gap(9.).pt(3.).px(2.).children(places))
        .child(
            div()
                .flex_1()
                .flex_col()
                .gap(10.)
                .child(div().flex_row().gap(8.).child(path).child(add))
                .child(files),
        )
}

/// Stands for a word that is too small to read.
fn word(kit: &Kit, width: f32) -> El {
    let ink = kit.colors.text.opacity(0.2);
    div().w(width).h(5.).rounded(2.5).bg(ink)
}
