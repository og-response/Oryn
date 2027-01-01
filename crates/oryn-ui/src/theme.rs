use organza::{Color, rgb, rgba};
use oryn_words::tr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    Space,
    Currant,
    Sand,
    Mint,
    Rolyn,
    RolynDark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Islands,
    Whole,
}

impl Layout {
    pub const ALL: [Layout; 2] = [Layout::Islands, Layout::Whole];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Layout::Islands => tr!("Islands"),
            Layout::Whole => tr!("Without gaps"),
        }
    }

    pub(crate) fn gap(self) -> f32 {
        match self {
            Layout::Islands => 8.,
            Layout::Whole => 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    None,
    Glow,
    Picture,
    Glass,
}

impl Backdrop {
    pub const ALL: [Backdrop; 4] = [
        Backdrop::None,
        Backdrop::Glow,
        Backdrop::Picture,
        Backdrop::Glass,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Backdrop::None => tr!("One colour"),
            Backdrop::Glow => tr!("Glow"),
            Backdrop::Picture => tr!("Your picture"),
            Backdrop::Glass => tr!("Glass"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skin {
    pub theme: Theme,
    pub accent: Accent,
    pub layout: Layout,
    pub backdrop: Backdrop,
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

    /// The same colour of Organza's look.
    pub(crate) fn look(self) -> organza_widgets::Rolyn {
        use organza_widgets::Rolyn;
        match self {
            Accent::Blue => Rolyn::Sapphire,
            Accent::Ocean => Rolyn::Lagoon,
            Accent::Ember => Rolyn::Saffron,
            Accent::Emerald => Rolyn::Meadow,
            Accent::Purple => Rolyn::Heather,
            Accent::Mono => Rolyn::Graphite,
        }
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

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub window: Color,
    pub side: Color,
    pub card: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub dim: Color,
    pub hover: Color,
    pub field: Color,
    pub panel: Color,
    pub segment: Color,
    pub accent: Color,
    pub fill: Color,
    pub selected: Color,
    pub resting: Color,
    pub danger: Color,
    pub good: Color,
    pub mark: (Color, Color),
    pub folder: (Color, Color),
}

pub(crate) const HIDDEN_OPACITY: f32 = 0.5;
pub(crate) const ON_TONE: Color = Color::WHITE;
pub(crate) const DELETE: Color = rgb(0xBE2F2B);
pub(crate) const CLOSE: Color = rgb(0xC42B1C);
pub(crate) const CLOSE_PRESSED: Color = rgb(0xB3271C);
pub(crate) const SHADOW: Color = Color {
    r: 0.,
    g: 0.,
    b: 0.,
    a: 0.42,
};
pub(crate) const VEIL: Color = rgba(0x06070A8C);

impl Theme {
    pub const ALL: [Theme; 8] = [
        Theme::Light,
        Theme::Dark,
        Theme::Space,
        Theme::Currant,
        Theme::Sand,
        Theme::Mint,
        Theme::Rolyn,
        Theme::RolynDark,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Theme::Light => tr!("Light"),
            Theme::Dark => tr!("Dark"),
            Theme::Space => tr!("Space"),
            Theme::Currant => tr!("Currant"),
            Theme::Sand => tr!("Sand"),
            Theme::Mint => tr!("Mint", context = "theme"),
            Theme::Rolyn => tr!("Rolyn"),
            Theme::RolynDark => tr!("Rolyn, dark"),
        }
    }

    /// What Settings calls this choice. None is that of the system.
    pub(crate) fn choice(theme: Option<Theme>) -> &'static str {
        theme.map_or_else(|| tr!("As the system"), Theme::label)
    }

    /// The look of Rolyn that is as light or as dark as this theme.
    pub(crate) fn softened(self) -> Theme {
        if self.is_dark() {
            Theme::RolynDark
        } else {
            Theme::Rolyn
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(
            self,
            Theme::Dark | Theme::Space | Theme::Currant | Theme::RolynDark
        )
    }

    /// Whether it has the shapes of Rolyn: cards without borders, round controls and a black main button.
    pub(crate) fn is_soft(self) -> bool {
        matches!(self, Theme::Rolyn | Theme::RolynDark)
    }

    pub(crate) fn takes_accent(self) -> bool {
        matches!(self, Theme::Dark | Theme::Light | Theme::Space) || self.is_soft()
    }
}

impl Skin {
    pub fn window_color(self) -> Color {
        self.palette().window
    }

    pub(crate) fn palette(self) -> Palette {
        let colors = self.solid();
        match self.backdrop {
            Backdrop::None => colors,
            Backdrop::Glow | Backdrop::Picture => colors.over(self.theme.is_dark(), (0.50, 0.66)),
            Backdrop::Glass => colors.over(self.theme.is_dark(), (0.62, 0.66)),
        }
    }

    fn solid(self) -> Palette {
        let colors = match self.theme {
            Theme::Dark => dark(self.accent),
            Theme::Light => light(self.accent),
            Theme::Space => space(self.accent),
            Theme::Currant => currant(),
            Theme::Sand => sand(),
            Theme::Mint => mint(),
            Theme::Rolyn | Theme::RolynDark => rolyn(self.accent, self.theme.is_dark()),
        };
        match (self.layout, self.theme) {
            (Layout::Islands, _) => colors,
            (Layout::Whole, Theme::Dark) => Palette {
                window: rgb(0x16171B),
                card: rgb(0x16171B),
                side: rgb(0x1D1E24),
                line: rgb(0x2B2D36),
                field: rgb(0x23252D),
                ..colors
            },
            (Layout::Whole, Theme::Light) => Palette {
                window: rgb(0xFFFFFF),
                side: rgb(0xEFF0F5),
                line: rgb(0xDDDFE8),
                field: rgb(0xE6E8EF),
                ..colors
            },
            (Layout::Whole, _) => Palette {
                window: colors.card,
                side: colors.window,
                ..colors
            },
        }
    }
}

impl Palette {
    pub fn veil(&self, dark: bool) -> Color {
        self.window.opacity(if dark { 0.55 } else { 0.5 })
    }

    fn over(self, dark: bool, covers: (f32, f32)) -> Palette {
        let (cover, line, field, resting) = if dark {
            let white = |share| Color::WHITE.opacity(share);
            (covers.0, white(0.12), white(0.08), white(0.11))
        } else {
            let ink = |share| self.text.opacity(share);
            (covers.1, Color::WHITE.opacity(0.7), ink(0.07), ink(0.09))
        };
        let clearer = |color: Color, share| color.lerp(self.text, share);
        Palette {
            side: self.side.opacity(cover),
            card: self.card.opacity(cover),
            muted: clearer(self.muted, 0.6),
            dim: clearer(self.dim, 0.6),
            accent: clearer(self.accent, 0.35),
            danger: clearer(self.danger, 0.35),
            line,
            field,
            resting,
            ..self
        }
    }
}

fn dark(accent: Accent) -> Palette {
    let tint = accent.tint();
    Palette {
        window: rgb(0x0E0F13),
        side: rgb(0x191A20),
        card: rgb(0x191A20),
        line: rgba(0xFFFFFF12),
        text: rgb(0xECEDF2),
        muted: rgb(0xA9ACBA),
        dim: rgb(0x8D91A1),
        hover: Color::WHITE.opacity(0.06),
        field: rgb(0x26282F),
        panel: rgb(0x22242C),
        segment: rgb(0x33363F),
        accent: tint.dark,
        fill: tint.fill,
        selected: tint.dark.opacity(0.24),
        resting: rgb(0x2F323B),
        danger: rgb(0xFF8A84),
        good: rgb(0x6BD08A),
        mark: (rgb(0x3B82FF), rgb(0x9B5CFF)),
        folder: tint.folder,
    }
}

fn light(accent: Accent) -> Palette {
    let tint = accent.tint();
    Palette {
        window: rgb(0xE9EBF1),
        side: rgb(0xFFFFFF),
        card: rgb(0xFFFFFF),
        line: rgba(0x1418281A),
        text: rgb(0x17181D),
        muted: rgb(0x525666),
        dim: rgb(0x5A5E6E),
        hover: rgba(0x1418280F),
        field: rgb(0xDCDFE8),
        panel: rgb(0xFFFFFF),
        segment: rgb(0xFFFFFF),
        accent: tint.light,
        fill: tint.fill,
        selected: tint.fill.opacity(0.15),
        resting: rgb(0xE6E8EE),
        danger: rgb(0xBE2F2B),
        good: rgb(0x1C7A3C),
        mark: (rgb(0x0A5BFF), rgb(0x6A1FFF)),
        folder: tint.folder,
    }
}

fn space(accent: Accent) -> Palette {
    Palette {
        window: rgb(0x000000),
        side: rgb(0x0C0C0E),
        card: rgb(0x0C0C0E),
        field: rgb(0x1A1A1E),
        panel: rgb(0x151518),
        segment: rgb(0x2A2A30),
        resting: rgb(0x24242A),
        ..dark(accent)
    }
}

fn currant() -> Palette {
    Palette {
        window: rgb(0x190D14),
        side: rgb(0x25151E),
        card: rgb(0x25151E),
        text: rgb(0xF7EAF0),
        muted: rgb(0xCDB0BE),
        dim: rgb(0xAD8D9C),
        field: rgb(0x372230),
        panel: rgb(0x2E1B26),
        segment: rgb(0x4A3040),
        accent: rgb(0xFF8FB3),
        fill: rgb(0xC2316B),
        selected: rgba(0xFF8FB33D),
        resting: rgb(0x3D2734),
        mark: (rgb(0xFF7FA8), rgb(0xB455E0)),
        folder: (rgb(0xC93A72), rgb(0xFF86AE)),
        ..dark(Accent::default())
    }
}

fn rolyn(accent: Accent, dark: bool) -> Palette {
    let look = accent.look();
    let theme = if dark { look.dark() } else { look.light() };
    let tint = accent.tint();
    Palette {
        window: theme.background,
        side: theme.background,
        card: theme.surface,
        line: theme.border,
        text: theme.text,
        muted: theme.muted,
        dim: theme.muted,
        hover: theme.text.opacity(0.04),
        field: theme.pressed,
        panel: theme.surface,
        segment: theme.pressed,
        accent: if dark { tint.dark } else { tint.light },
        fill: tint.fill,
        selected: if dark {
            tint.dark.opacity(0.24)
        } else {
            tint.fill.opacity(0.16)
        },
        resting: theme.text.opacity(0.07),
        danger: theme.danger,
        good: theme.success,
        mark: (theme.accent, tint.folder.1),
        folder: tint.folder,
    }
}

fn sand() -> Palette {
    Palette {
        window: rgb(0xEFE6D8),
        side: rgb(0xFBF6EC),
        card: rgb(0xFBF6EC),
        line: rgba(0x4A351414),
        text: rgb(0x2E2418),
        muted: rgb(0x65553F),
        dim: rgb(0x6B5A42),
        hover: rgba(0x4A35140F),
        field: rgb(0xE3D7C3),
        panel: rgb(0xFFFBF3),
        segment: rgb(0xFFFBF3),
        accent: rgb(0x9A4A12),
        fill: rgb(0xA94E08),
        selected: rgba(0xC9691F2B),
        resting: rgb(0xEDE2CF),
        danger: rgb(0xB02A26),
        good: rgb(0x1C6E38),
        mark: (rgb(0xD9701A), rgb(0xA8321E)),
        folder: (rgb(0xC46A1D), rgb(0xEDA557)),
    }
}

fn mint() -> Palette {
    Palette {
        window: rgb(0xDCEBE4),
        side: rgb(0xF7FCF9),
        card: rgb(0xF7FCF9),
        line: rgba(0x0F3D2A12),
        text: rgb(0x10261D),
        muted: rgb(0x3E5C4F),
        dim: rgb(0x446355),
        hover: rgba(0x0F3D2A0F),
        field: rgb(0xCBE0D6),
        panel: rgb(0xFFFFFF),
        segment: rgb(0xFFFFFF),
        accent: rgb(0x0B6B4B),
        fill: rgb(0x0E7A56),
        selected: rgba(0x12A07040),
        resting: rgb(0xDDEBE4),
        danger: rgb(0xB02A26),
        good: rgb(0x0E6E3A),
        mark: (rgb(0x0E8F66), rgb(0x1C6FB0)),
        folder: (rgb(0x138A63), rgb(0x4CC79B)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tone::{Tone, lightness};

    fn skins() -> impl Iterator<Item = Skin> {
        let themes = Theme::ALL.into_iter().flat_map(|theme| {
            let accents = Accent::ALL.into_iter();
            accents
                .take(if theme.takes_accent() { 6 } else { 1 })
                .map(move |accent| (theme, accent))
        });
        themes.flat_map(|(theme, accent)| {
            let looks = Layout::ALL.into_iter().flat_map(|layout| {
                let backdrops = [Backdrop::None, Backdrop::Picture, Backdrop::Glass];
                backdrops.map(|backdrop| (layout, backdrop))
            });
            looks.map(move |(layout, backdrop)| Skin {
                theme,
                accent,
                layout,
                backdrop,
            })
        })
    }

    fn grounds(skin: Skin) -> Vec<Color> {
        let colors = skin.palette();
        let dark = skin.theme.is_dark();
        let mut grounds = vec![colors.window];
        match skin.backdrop {
            Backdrop::None => {}
            Backdrop::Glow | Backdrop::Picture => {
                grounds.extend(Tone::under(&colors, dark).edges());
            }
            Backdrop::Glass => {
                let materials = if dark {
                    [0x000000, 0x5A5A5A]
                } else {
                    [0xC4C4C4, 0xFFFFFF]
                };
                grounds.extend(materials.map(|material| on(colors.veil(dark), rgb(material))));
            }
        }
        grounds
    }

    fn on(color: Color, below: Color) -> Color {
        Color {
            a: 1.,
            ..below.lerp(Color { a: 1., ..color }, color.a)
        }
    }

    fn ratio(a: Color, b: Color, below: Color) -> f32 {
        let (a, b) = (lightness(on(a, below)), lightness(on(b, below)));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn what_is_selected_beside_stands_out_less_than_here_and_more_than_under_the_mouse() {
        for skin in skins() {
            let colors = skin.palette();
            for ground in grounds(skin) {
                let card = on(colors.card, ground);
                let ratio = |a, b| ratio(a, b, card);
                let resting = ratio(colors.resting, card);
                let hover = ratio(colors.hover, card);
                assert!(
                    resting - 1. > 1.2 * (hover - 1.),
                    "{skin:?} {resting} {hover}"
                );
                let selected = ratio(colors.selected, card);
                assert!(selected > resting, "{skin:?} {selected} {resting}");
                for text in [colors.text, colors.muted] {
                    let read = ratio(text, colors.resting);
                    assert!(read >= 4.5, "{skin:?} {read}");
                }
                assert!(ratio(colors.text, colors.selected) >= 4.5, "{skin:?}");
            }
        }
    }

    #[test]
    fn words_can_be_read_wherever_they_are() {
        for skin in skins() {
            let colors = skin.palette();
            for ground in grounds(skin) {
                let card = on(colors.card, ground);
                for below in [ground, colors.panel, on(colors.side, ground), card] {
                    for words in [
                        colors.text,
                        colors.muted,
                        colors.dim,
                        colors.accent,
                        colors.danger,
                    ] {
                        let read = ratio(words, below, below);
                        assert!(read >= 4.5, "{skin:?} {words:?} on {below:?} {read}");
                    }
                }
                let read = ratio(Color::WHITE, colors.fill, card);
                assert!(read >= 4.5, "{skin:?} {read}");
                for words in [colors.text, colors.muted, colors.dim] {
                    let read = ratio(words, colors.field, ground);
                    assert!(read >= 4.5, "{skin:?} {words:?} in a field {read}");
                }
            }
        }
    }

    #[test]
    fn islands_stand_out_from_the_window_and_a_whole_window_has_none() {
        for skin in skins() {
            let colors = skin.palette();
            let whole = skin.layout == Layout::Whole && skin.backdrop == Backdrop::None;
            assert_eq!(colors.card == colors.window, whole);
            assert_eq!(skin.window_color(), colors.window);
            assert_eq!(lightness(colors.card) < 0.2, skin.theme.is_dark());
        }
    }
}
