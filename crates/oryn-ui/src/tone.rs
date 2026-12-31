use std::sync::LazyLock;

use organza::Color;

use crate::theme::Palette;

const CONTRAST: f32 = 4.5;
const SPARE: f32 = 0.012;
const CURVE: f32 = 0.5;
const STEPS: usize = 256;
const FINE: usize = 4096;
const WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];

struct Tables {
    light: [f32; 256],
    byte: Vec<u8>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| Tables {
    light: std::array::from_fn(|byte| light(byte as f32 / 255.)),
    byte: (0..=FINE)
        .map(|step| (channel(step as f32 / FINE as f32) * 255.).round() as u8)
        .collect(),
});

fn light(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn channel(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1. / 2.4) - 0.055
    }
}

pub(crate) fn lightness(color: Color) -> f32 {
    weigh([color.r, color.g, color.b].map(light))
}

fn weigh(lights: [f32; 3]) -> f32 {
    lights.iter().zip(WEIGHTS).map(|(l, w)| l * w).sum()
}

fn grey(most: f32, dark: bool) -> Color {
    let grey = channel(if dark { most } else { 1. - most });
    Color {
        r: grey,
        g: grey,
        b: grey,
        a: 1.,
    }
}

fn reads_in_a_field(colors: &Palette, ground: Color) -> bool {
    let field = Color {
        a: 1.,
        ..colors.field
    };
    let below = lightness(ground.lerp(field, colors.field.a));
    [colors.muted, colors.dim].into_iter().all(|words| {
        let words = lightness(words);
        words.max(below) + 0.05 >= CONTRAST * (words.min(below) + 0.05)
    })
}

pub(crate) struct Tone {
    dark: bool,
    shares: [f32; STEPS + 2],
}

impl Tone {
    pub fn under(colors: &Palette, dark: bool) -> Tone {
        let words = [
            colors.text,
            colors.muted,
            colors.dim,
            colors.accent,
            colors.danger,
        ];
        let words = words.map(lightness);
        let most = if dark {
            let weakest = words.into_iter().fold(1., f32::min);
            (weakest + 0.05) / CONTRAST - 0.05
        } else {
            let weakest = words.into_iter().fold(0., f32::max);
            1.05 - (weakest + 0.05) * CONTRAST
        };
        let mut most = (most - SPARE).max(0.);
        while most > 0.001 && !reads_in_a_field(colors, grey(most, dark)) {
            most *= 0.97;
        }
        let shares = std::array::from_fn(|step| {
            let from = (step.max(1) as f32) / STEPS as f32;
            (most * from.powf(CURVE - 1.)).min(1.)
        });
        Tone { dark, shares }
    }

    fn keep(&self, lights: [f32; 3]) -> [f32; 3] {
        let turned = |l: f32| if self.dark { l } else { 1. - l };
        let lights = lights.map(turned);
        let strength = weigh(lights).clamp(0., 1.);
        let at = strength * STEPS as f32;
        let step = at as usize;
        let (low, high) = (self.shares[step], self.shares[step + 1]);
        let share = low + (high - low) * (at - step as f32);
        lights.map(|l| turned((l * share).clamp(0., 1.)))
    }

    pub fn limit(&self, color: Color) -> Color {
        let [r, g, b] = self.keep([color.r, color.g, color.b].map(light));
        Color {
            r: channel(r),
            g: channel(g),
            b: channel(b),
            a: 1.,
        }
    }

    pub fn apply(&self, pixels: &mut [u8], ground: Color) {
        let tables = &*TABLES;
        let ground = [ground.r, ground.g, ground.b].map(|c| c * 255.);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let clear = f32::from(255 - pixel[3]) / 255.;
            let solid = |i: usize| (f32::from(pixel[i]) + ground[i] * clear).min(255.) as usize;
            let lights = [solid(0), solid(1), solid(2)].map(|byte| tables.light[byte]);
            let kept = self.keep(lights);
            for (byte, light) in pixel.iter_mut().zip(kept) {
                *byte = tables.byte[(light * FINE as f32 + 0.5) as usize];
            }
            pixel[3] = 255;
        }
    }

    #[cfg(test)]
    pub fn allows(&self, pixel: [u8; 3]) -> bool {
        let light = weigh(pixel.map(|byte| light(f32::from(byte) / 255.)));
        let light = if self.dark { light } else { 1. - light };
        light <= self.shares[STEPS] + SPARE
    }

    #[cfg(test)]
    pub fn edges(&self) -> [Color; 2] {
        let grey = grey(self.shares[STEPS], self.dark);
        [
            grey,
            if self.dark {
                Color::BLACK
            } else {
                Color::WHITE
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Backdrop, Skin, Theme};

    fn tones() -> impl Iterator<Item = (Theme, Tone)> {
        Theme::ALL.into_iter().map(|theme| {
            let skin = Skin {
                theme,
                backdrop: Backdrop::Picture,
                ..Skin::default()
            };
            (theme, Tone::under(&skin.palette(), theme.is_dark()))
        })
    }

    #[test]
    fn no_pixel_of_any_picture_goes_beyond_what_words_need() {
        let mut pixels = Vec::new();
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(17) {
                    pixels.extend([r, g, b, 255]);
                }
            }
        }
        for (theme, tone) in tones() {
            let mut toned = pixels.clone();
            tone.apply(&mut toned, Color::BLACK);
            for (pixel, from) in toned
                .as_chunks::<4>()
                .0
                .iter()
                .zip(pixels.as_chunks::<4>().0)
            {
                let kept = [pixel[0], pixel[1], pixel[2]];
                assert!(tone.allows(kept), "{theme:?} {from:?} {pixel:?}");
            }
        }
    }

    #[test]
    fn what_was_lighter_stays_lighter() {
        for (theme, tone) in tones() {
            let greys: Vec<u8> = (0..=255).flat_map(|c| [c, c, c, 255]).collect();
            let mut toned = greys.clone();
            tone.apply(&mut toned, Color::BLACK);
            let steps: Vec<u8> = toned.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
            let fall = steps
                .windows(2)
                .filter(|two| two[0] > two[1].saturating_add(1))
                .count();
            assert_eq!(fall, 0, "{theme:?} {steps:?}");
            assert!(steps[255] - steps[0] > 40, "{theme:?} {steps:?}");
        }
    }

    #[test]
    fn a_clear_pixel_has_the_colour_of_the_window() {
        for (theme, tone) in tones() {
            let window = Color::WHITE;
            let mut pixels = [0, 0, 0, 0, 255, 255, 255, 255];
            tone.apply(&mut pixels, window);
            assert_eq!(pixels[..4], pixels[4..], "{theme:?}");
        }
    }
}
