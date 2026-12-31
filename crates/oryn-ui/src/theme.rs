//! The colours of the window. Every colour that depends on the theme is here.

use organza::{Color, rgb, rgba};
use oryn_words::tr;

/// Which colours the window has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    Blue,
    Ocean,
    Ember,
    Emerald,
    Purple,
    Mono,
}

struct Tint {
    dark: Color,
    fill: Color,
    light: Color,
    folder: (Color, Color),
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Accent::Blue,
        Accent::Ocean,
        Accent::Ember,
        Accent::Emerald,
        Accent::Purple,
        Accent::Mono,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Accent::Blue => tr!("Blue"),
            Accent::Ocean => tr!("Ocean"),
            Accent::Ember => tr!("Orange"),
            Accent::Emerald => tr!("Green"),
            Accent::Purple => tr!("Purple"),
            Accent::Mono => tr!("Grey"),
        }
    }

    pub(crate) fn swatch(self) -> Color {
        self.tint().folder.0
    }

    fn tint(self) -> Tint {
        let tint = |dark, fill, light, (back, front)| Tint {
            dark: rgb(dark),
            fill: rgb(fill),
            light: rgb(light),
            folder: (rgb(back), rgb(front)),
        };
        match self {
            Accent::Blue => tint(0x6B97FF, 0x2F5FE3, 0x2F5FE3, (0x3873EE, 0x6A9EFF)),
            Accent::Ocean => tint(0x3CC3E0, 0x0B7A94, 0x0A7289, (0x0E86A3, 0x3FB9D6)),
            Accent::Ember => tint(0xFFAE42, 0xB45309, 0xA94E08, (0xD0700F, 0xF7A145)),
            Accent::Emerald => tint(0x4CD07D, 0x15803D, 0x11733A, (0x1E9A4C, 0x52C77C)),
            Accent::Purple => tint(0xC58BFF, 0x8B3FD9, 0x8B3FD9, (0x8442D6, 0xB57BF5)),
            Accent::Mono => tint(0xD1D4DE, 0x5B6072, 0x40444F, (0x6E7385, 0xA3A8B8)),
        }
    }
}

/// The colours of a theme.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// The window behind the files.
    pub window: Color,
    /// The sidebar and the tab strip.
    pub side: Color,
    pub line: Color,
    pub text: Color,
    /// Text that comes second.
    pub muted: Color,
    /// Titles of groups, shortcuts and hints.
    pub dim: Color,
    pub hover: Color,
    /// The fill of fields and of buttons that are on.
    pub field: Color,
    /// Panels above the window.
    pub panel: Color,
    /// The chosen part of a segmented control.
    pub segment: Color,
    pub accent: Color,
    /// The fill of the button that does what a dialog is for.
    pub fill: Color,
    /// Behind what is selected.
    pub selected: Color,
    /// The same in the pane that is not active.
    pub resting: Color,
    /// A sheet of paper and its folded corner.
    pub paper: Color,
    pub fold: Color,
    /// What cannot be done, or takes something away.
    pub danger: Color,
    /// The newer one of two files.
    pub good: Color,
    pub mark: (Color, Color),
    /// The two parts of a folder symbol, back and front.
    pub folder: (Color, Color),
}

/// The symbol of a file that the system hides.
pub(crate) const HIDDEN_OPACITY: f32 = 0.5;
/// The text on a coloured band.
pub(crate) const ON_TONE: Color = Color::WHITE;
/// The fill of the button that deletes for good.
pub(crate) const DELETE: Color = rgb(0xBE2F2B);
pub(crate) const CLOSE: Color = rgb(0xC42B1C);
pub(crate) const CLOSE_PRESSED: Color = rgb(0xB3271C);
/// The shadow under a panel.
pub(crate) const SHADOW: Color = Color {
    r: 0.,
    g: 0.,
    b: 0.,
    a: 0.42,
};
/// Over the window while a dialog is open.
pub(crate) const VEIL: Color = rgba(0x06070A8C);

impl Theme {
    /// The colour of the window before its first frame.
    pub fn window_color(self) -> Color {
        self.palette(Accent::default()).window
    }

    pub(crate) fn palette(self, accent: Accent) -> Palette {
        let tint = accent.tint();
        match self {
            Theme::Dark => Palette {
                window: rgb(0x16171B),
                side: rgb(0x1D1E24),
                line: rgb(0x2B2D36),
                text: rgb(0xECEDF2),
                muted: rgb(0xA9ACBA),
                dim: rgb(0x8D91A1),
                hover: Color::WHITE.opacity(0.06),
                field: rgb(0x23252D),
                panel: rgb(0x22242C),
                segment: rgb(0x33363F),
                accent: tint.dark,
                fill: tint.fill,
                selected: tint.dark.opacity(0.24),
                resting: rgb(0x2F323B),
                paper: rgb(0xF4F5F9),
                fold: rgb(0xCDD1DE),
                danger: rgb(0xFF8A84),
                good: rgb(0x6BD08A),
                mark: (rgb(0x3B82FF), rgb(0x9B5CFF)),
                folder: tint.folder,
            },
            Theme::Light => Palette {
                window: rgb(0xFFFFFF),
                side: rgb(0xEFF0F5),
                line: rgb(0xDDDFE8),
                text: rgb(0x17181D),
                muted: rgb(0x525666),
                dim: rgb(0x646878),
                hover: rgba(0x1418280F),
                field: rgb(0xE6E8EF),
                panel: rgb(0xFFFFFF),
                segment: rgb(0xFFFFFF),
                accent: tint.light,
                fill: tint.fill,
                selected: tint.fill.opacity(0.15),
                resting: rgb(0xE6E8EE),
                paper: rgb(0xFFFFFF),
                fold: rgb(0xD5D8E3),
                danger: rgb(0xBE2F2B),
                good: rgb(0x1C7A3C),
                mark: (rgb(0x0A5BFF), rgb(0x6A1FFF)),
                folder: tint.folder,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks() -> impl Iterator<Item = (Theme, Accent)> {
        let themes = [Theme::Dark, Theme::Light].into_iter();
        themes.flat_map(|theme| Accent::ALL.map(|accent| (theme, accent)))
    }

    fn ratio(a: Color, b: Color, window: Color) -> f32 {
        let (a, b) = (light(a, window), light(b, window));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// How light a colour is on the window, as WCAG 2 counts it.
    fn light(color: Color, window: Color) -> f32 {
        let part = |c: f32, below: f32| {
            let c = c * color.a + below * (1. - color.a);
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(color.r, window.r)
            + 0.7152 * part(color.g, window.g)
            + 0.0722 * part(color.b, window.b)
    }

    #[test]
    fn what_is_selected_beside_stands_out_less_than_here_and_more_than_under_the_mouse() {
        for (theme, accent) in looks() {
            let colors = theme.palette(accent);
            let ratio = |a, b| ratio(a, b, colors.window);
            let resting = ratio(colors.resting, colors.window);
            let hover = ratio(colors.hover, colors.window);
            assert!(resting - 1. > 1.5 * (hover - 1.), "{theme:?}");
            let selected = ratio(colors.selected, colors.window);
            assert!(selected > resting, "{theme:?} {accent:?} {selected}");
            for text in [colors.text, colors.muted] {
                assert!(ratio(text, colors.resting) >= 4.5, "{theme:?}");
            }
            assert!(ratio(colors.text, colors.selected) >= 4.5, "{accent:?}");
        }
    }

    #[test]
    fn words_in_the_accent_and_on_it_can_be_read() {
        for (theme, accent) in looks() {
            let colors = theme.palette(accent);
            for below in [colors.window, colors.panel, colors.side] {
                let read = ratio(colors.accent, below, below);
                assert!(read >= 4.5, "{theme:?} {accent:?} {read}");
            }
            let read = ratio(Color::WHITE, colors.fill, colors.window);
            assert!(read >= 4.5, "{theme:?} {accent:?} {read}");
        }
    }
}
