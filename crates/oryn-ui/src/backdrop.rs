use std::path::Path;

use organza::{Color, Fit, Image, ImageFill, ImageId, NodeId, Ui};

use crate::pictures::{PictureRequest, PictureTicket};
use crate::theme::{Backdrop, Skin};
use crate::tone::Tone;

const LONGEST: f32 = 1280.;
const GLOW: (u32, u32) = (320, 200);

struct Light {
    at: (f32, f32),
    reach: f32,
    strength: f32,
}

const LIGHTS: [Light; 4] = [
    Light {
        at: (0.06, 0.04),
        reach: 0.50,
        strength: 0.95,
    },
    Light {
        at: (0.98, 0.16),
        reach: 0.46,
        strength: 0.80,
    },
    Light {
        at: (0.78, 1.04),
        reach: 0.52,
        strength: 0.90,
    },
    Light {
        at: (0.16, 1.02),
        reach: 0.40,
        strength: 0.70,
    },
];

#[derive(Default, PartialEq)]
enum State {
    #[default]
    Still,
    Wanted,
    Asked(PictureTicket),
}

#[derive(Default)]
pub(crate) struct Scene {
    skin: Skin,
    picture: String,
    state: State,
    image: Option<ImageId>,
}

impl Scene {
    pub fn set(&mut self, ui: &mut Ui, page: Option<NodeId>, skin: Skin, picture: &str) {
        let picture = match skin.backdrop {
            Backdrop::Picture => picture,
            Backdrop::None | Backdrop::Glow | Backdrop::Glass => "",
        };
        if (skin, picture) != (self.skin, &self.picture) {
            (self.skin, self.picture) = (skin, picture.into());
            self.state = if picture.is_empty() {
                State::Still
            } else {
                State::Wanted
            };
            let made = match skin.backdrop {
                Backdrop::Glow => Some(glow(skin)),
                Backdrop::Glass => Some(veil(skin)),
                Backdrop::None | Backdrop::Picture => None,
            };
            self.replace(ui, made);
        }
        self.show(ui, page);
    }

    pub fn show(&self, ui: &mut Ui, page: Option<NodeId>) {
        if let Some(page) = page {
            let image = self.image.map(|id| ImageFill {
                id,
                fit: Fit::Cover,
                hole: None,
            });
            ui.set_paint(page, |p| p.image = image);
        }
    }

    fn replace(&mut self, ui: &mut Ui, image: Option<Image>) {
        let image = image.map(|image| ui.add_image(image));
        if let Some(old) = std::mem::replace(&mut self.image, image) {
            ui.remove_image(old);
        }
    }

    pub fn next(&mut self, (w, h): (f32, f32), ticket: PictureTicket) -> Option<PictureRequest> {
        if self.state != State::Wanted {
            return None;
        }
        self.state = State::Asked(ticket);
        let less = (LONGEST / w.max(h)).min(1.);
        let path = Path::new(&self.picture);
        Some(PictureRequest {
            ticket,
            folder: path.parent()?.to_string_lossy().into_owned(),
            file: file_name(&self.picture),
            width: (w * less).max(1.) as u32,
            height: (h * less).max(1.) as u32,
        })
    }

    pub fn arrived(
        &mut self,
        ui: &mut Ui,
        page: Option<NodeId>,
        ticket: PictureTicket,
        image: Option<&Image>,
    ) -> Option<bool> {
        if self.state != State::Asked(ticket) {
            return None;
        }
        self.state = State::Still;
        let image = image.map(|image| toned(image, self.skin));
        let made = image.is_some();
        self.replace(ui, image);
        self.show(ui, page);
        Some(made)
    }

    pub fn name(&self) -> String {
        file_name(&self.picture)
    }
}

pub(crate) fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn toned(image: &Image, skin: Skin) -> Image {
    let colors = skin.palette();
    let mut pixels = image.pixels.to_vec();
    Tone::under(&colors, skin.theme.is_dark()).apply(&mut pixels, colors.window);
    Image {
        pixels: pixels.into(),
        ..*image
    }
}

fn veil(skin: Skin) -> Image {
    let Color { r, g, b, a } = skin.palette().veil(skin.theme.is_dark());
    let pixel = [r * a, g * a, b * a, a].map(|channel| (channel * 255.).round() as u8);
    Image {
        width: 1,
        height: 1,
        pixels: pixel.into(),
    }
}

fn glow(skin: Skin) -> Image {
    let colors = skin.palette();
    let (width, height) = GLOW;
    let hues = [colors.mark.1, colors.mark.0, colors.accent, colors.folder.0];
    let tone = Tone::under(&colors, skin.theme.is_dark());
    let mut noise = 0x9E37_79B9_u32;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let at = (x as f32 / width as f32, y as f32 / height as f32);
            let color = tone.limit(lit(colors.window, &hues, at));
            for channel in [color.r, color.g, color.b] {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let grain = (noise >> 24) as f32 / 256.;
                pixels.push((channel * 255. + grain).min(255.) as u8);
            }
            pixels.push(255);
        }
    }
    Image {
        width,
        height,
        pixels: pixels.into(),
    }
}

fn lit(ground: Color, hues: &[Color; 4], (x, y): (f32, f32)) -> Color {
    let lights = LIGHTS.iter().zip(hues);
    lights.fold(ground, |below, (light, hue)| {
        let (dx, dy) = (
            (x - light.at.0) / light.reach,
            (y - light.at.1) / light.reach,
        );
        let far = dx * dx + dy * dy;
        let near = (1. - far / 2.).max(0.).powi(3) * light.strength;
        below.lerp(*hue, near)
    })
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;
    use crate::theme::{Accent, Theme};

    const WINDOW: (f32, f32) = (3000., 1200.);
    const FILE: &str = "/pictures/sea.jpg";

    fn ui() -> Ui {
        let page = div().size_full();
        Ui::new(Box::new(FakeText::default()), size(1500., 600.), 2., page)
    }

    fn skin(theme: Theme, backdrop: Backdrop) -> Skin {
        Skin {
            theme,
            backdrop,
            ..Skin::default()
        }
    }

    fn shown(ui: &Ui) -> Option<ImageId> {
        ui.paint(ui.root())?.image.map(|fill| fill.id)
    }

    fn picture() -> Image {
        Image {
            width: 2,
            height: 1,
            pixels: [255, 255, 255, 255, 0, 0, 0, 0].into(),
        }
    }

    #[test]
    fn a_glow_is_made_once_for_a_look_and_goes_with_it() {
        let (mut ui, mut scene) = (ui(), Scene::default());
        let page = Some(ui.root());
        scene.set(&mut ui, page, skin(Theme::Dark, Backdrop::None), FILE);
        assert_eq!(shown(&ui), None);
        let glow = skin(Theme::Dark, Backdrop::Glow);
        scene.set(&mut ui, page, glow, FILE);
        let first = shown(&ui);
        assert!(first.is_some());
        scene.set(&mut ui, page, glow, "");
        assert_eq!(shown(&ui), first);
        let green = Skin {
            accent: Accent::Emerald,
            ..glow
        };
        scene.set(&mut ui, page, green, FILE);
        assert!(shown(&ui).is_some() && shown(&ui) != first);
        assert!(scene.next(WINDOW, PictureTicket(1)).is_none());
        scene.set(&mut ui, page, Skin::default(), FILE);
        assert_eq!(shown(&ui), None);
    }

    #[test]
    fn a_picture_is_asked_for_once_and_shown_when_it_comes() {
        let (mut ui, mut scene) = (ui(), Scene::default());
        let page = Some(ui.root());
        let own = skin(Theme::Dark, Backdrop::Picture);
        scene.set(&mut ui, page, own, "");
        assert!(scene.next(WINDOW, PictureTicket(1)).is_none());
        scene.set(&mut ui, page, own, FILE);
        let asked = scene.next(WINDOW, PictureTicket(2)).expect("a request");
        assert_eq!(
            (&asked.folder[..], &asked.file[..]),
            ("/pictures", "sea.jpg")
        );
        assert_eq!((asked.width, asked.height), (1280, 512));
        assert!(scene.next(WINDOW, PictureTicket(3)).is_none());
        let image = picture();
        let arrives = |ui: &mut Ui, scene: &mut Scene, ticket, image| {
            scene.arrived(ui, page, PictureTicket(ticket), image)
        };
        assert_eq!(arrives(&mut ui, &mut scene, 3, Some(&image)), None);
        assert_eq!(arrives(&mut ui, &mut scene, 2, Some(&image)), Some(true));
        assert!(shown(&ui).is_some());
        assert_eq!(scene.name(), "sea.jpg");
        scene.set(&mut ui, page, own, "/pictures/gone.jpg");
        assert_eq!(shown(&ui), None);
        assert!(scene.next(WINDOW, PictureTicket(4)).is_some());
        assert_eq!(arrives(&mut ui, &mut scene, 4, None), Some(false));
        assert_eq!(shown(&ui), None);
    }

    #[test]
    fn a_veil_of_the_colour_of_the_window_lies_over_the_glass() {
        for theme in Theme::ALL {
            let (mut ui, mut scene) = (ui(), Scene::default());
            let page = Some(ui.root());
            let glass = skin(theme, Backdrop::Glass);
            scene.set(&mut ui, page, glass, FILE);
            assert!(shown(&ui).is_some());
            assert!(scene.next(WINDOW, PictureTicket(1)).is_none());
            let veil = veil(glass);
            let [r, g, b, a] = veil.pixels[..] else {
                panic!("one pixel");
            };
            assert!(a > 100 && a < 200, "{theme:?} {a}");
            assert!(r <= a && g <= a && b <= a, "{theme:?}");
        }
    }

    #[test]
    fn the_glow_has_colours_and_stays_within_what_words_need() {
        for theme in Theme::ALL {
            let skin = skin(theme, Backdrop::Glow);
            let image = glow(skin);
            let tone = Tone::under(&skin.palette(), theme.is_dark());
            let mut kinds = std::collections::HashSet::new();
            for pixel in image.pixels.as_chunks::<4>().0 {
                assert_eq!(pixel[3], 255);
                assert!(tone.allows([pixel[0], pixel[1], pixel[2]]), "{theme:?}");
                kinds.insert((pixel[0] / 8, pixel[1] / 8, pixel[2] / 8));
            }
            assert!(kinds.len() > 20, "{theme:?} has {}", kinds.len());
        }
    }
}
