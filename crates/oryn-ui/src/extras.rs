use oryn_words::later;

use crate::icons::Glyph;
use crate::message::Message;

const BUTTON: f32 = 42.;
const KEY: f32 = 80.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraButton {
    Together,
    AllFiles,
    Shelf,
}

impl ExtraButton {
    pub const ALL: [ExtraButton; 3] = [
        ExtraButton::Together,
        ExtraButton::AllFiles,
        ExtraButton::Shelf,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            ExtraButton::Together => later!("Browse both panes together"),
            ExtraButton::AllFiles => later!("Show the files of all folders below"),
            ExtraButton::Shelf => later!("Shelf"),
        }
    }

    pub(crate) fn glyph(self) -> Glyph {
        match self {
            ExtraButton::Together => Glyph::Link,
            ExtraButton::AllFiles => Glyph::Layers,
            ExtraButton::Shelf => Glyph::Shelf,
        }
    }

    pub(crate) fn message(self) -> Message {
        match self {
            ExtraButton::Together => Message::SyncPanes,
            ExtraButton::AllFiles => Message::ListAll,
            ExtraButton::Shelf => Message::OpenShelf,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras([bool; ExtraButton::ALL.len()]);

impl Extras {
    pub fn has(self, button: ExtraButton) -> bool {
        self.0[button as usize]
    }

    pub fn set(&mut self, button: ExtraButton, on: bool) {
        self.0[button as usize] = on;
    }

    pub(crate) fn width(self, keys: bool) -> f32 {
        let one = BUTTON + if keys { KEY } else { 0. };
        self.0.iter().filter(|on| **on).count() as f32 * one
    }
}

impl FromIterator<ExtraButton> for Extras {
    fn from_iter<I: IntoIterator<Item = ExtraButton>>(buttons: I) -> Extras {
        let mut extras = Extras::default();
        buttons.into_iter().for_each(|one| extras.set(one, true));
        extras
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ready {
    pub works: bool,
    pub on: bool,
}
