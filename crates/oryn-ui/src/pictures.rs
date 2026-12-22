//! Pictures of files, kept only for the files that are shown. The host makes
//! them, a few at a time, and is asked again only when it has room.

use organza::{Image, ImageId, Ui};

/// A picture the host should make: `file` in the folder at `folder`, cut to
/// fill `width` by `height` pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureRequest {
    pub ticket: PictureTicket,
    pub folder: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
}

/// Which picture an answer belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureTicket {
    /// The set of pictures that asked: its number changes with the folder and the size.
    pub(crate) set: u32,
    pub(crate) entry: u32,
}

/// The pixels of a picture, four bytes each: red, green, blue and alpha, with
/// the colours already multiplied by the alpha.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

enum State {
    Wanted,
    Asked,
    Here(ImageId),
    /// The host could not make one.
    Missing,
}

/// The pictures of one set of entries, at one size.
pub(crate) struct Pictures {
    set: u32,
    size: (u32, u32),
    /// In the order they are asked for.
    states: Vec<(u32, State)>,
}

impl Pictures {
    pub fn new() -> Pictures {
        Pictures {
            set: 0,
            size: (0, 0),
            states: Vec::new(),
        }
    }

    /// Whether an answer with the number `set` is for these pictures.
    pub fn is(&self, set: u32) -> bool {
        self.set == set
    }

    /// Starts again for another folder or size: `set` is a number not used before.
    pub fn restart(&mut self, ui: &mut Ui, set: u32, size: (u32, u32)) {
        self.want(ui, []);
        (self.set, self.size) = (set, size);
    }

    /// Keeps the pictures of `entries`, wants those that are new and gives
    /// the memory of all others back.
    pub fn want(&mut self, ui: &mut Ui, entries: impl IntoIterator<Item = u32>) {
        let mut old = std::mem::take(&mut self.states);
        self.states = entries
            .into_iter()
            .map(|entry| match old.iter().position(|(e, _)| *e == entry) {
                Some(i) => old.swap_remove(i),
                None => (entry, State::Wanted),
            })
            .collect();
        for (_, state) in old {
            if let State::Here(id) = state {
                ui.remove_image(id);
            }
        }
    }

    /// The next picture to ask the host for.
    pub fn next(&mut self) -> Option<(PictureTicket, (u32, u32))> {
        let (entry, state) = self
            .states
            .iter_mut()
            .find(|(_, s)| matches!(s, State::Wanted))?;
        *state = State::Asked;
        Some((
            PictureTicket {
                set: self.set,
                entry: *entry,
            },
            self.size,
        ))
    }

    /// Takes an answer of the host. Returns whether there is a new picture to show.
    pub fn arrived(
        &mut self,
        ui: &mut Ui,
        ticket: PictureTicket,
        picture: Option<Picture>,
    ) -> bool {
        if ticket.set != self.set {
            return false;
        }
        // A file that left the view meanwhile has no state any more.
        let Some((_, state)) = self.states.iter_mut().find(|(e, _)| *e == ticket.entry) else {
            return false;
        };
        let image = picture.and_then(|p| Image::new(p.width, p.height, p.pixels));
        *state = image.map_or(State::Missing, |image| State::Here(ui.add_image(image)));
        matches!(state, State::Here(_))
    }

    pub fn get(&self, entry: u32) -> Option<ImageId> {
        self.states.iter().find_map(|(e, state)| match state {
            State::Here(id) if *e == entry => Some(*id),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;

    fn picture() -> Option<Picture> {
        Some(Picture {
            width: 1,
            height: 1,
            pixels: vec![255; 4],
        })
    }

    fn asked(p: &mut Pictures) -> Vec<u32> {
        std::iter::from_fn(|| p.next())
            .map(|(ticket, _)| ticket.entry)
            .collect()
    }

    #[test]
    fn it_asks_once_for_each_file_in_view_and_lets_go_of_the_others() {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
        let mut p = Pictures::new();
        p.restart(&mut ui, 7, (10, 10));
        p.want(&mut ui, [3, 4]);
        assert_eq!(asked(&mut p), [3, 4]);
        assert!(p.arrived(&mut ui, PictureTicket { set: 7, entry: 3 }, picture()));
        assert!(!p.arrived(&mut ui, PictureTicket { set: 7, entry: 4 }, None));
        let three = p.get(3).expect("it came");
        p.want(&mut ui, [4, 5]);
        assert_eq!(
            asked(&mut p),
            [5],
            "4 has no picture and is not asked for again"
        );
        assert_eq!(p.get(3), None);
        assert!(ui.image(three).is_none(), "its pixels are gone too");
    }

    #[test]
    fn an_answer_that_comes_too_late_is_dropped() {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
        let mut p = Pictures::new();
        p.want(&mut ui, [1]);
        let (ticket, _) = p.next().expect("one is wanted");
        p.restart(&mut ui, 1, (10, 10));
        p.want(&mut ui, [1]);
        assert!(
            !p.arrived(&mut ui, ticket, picture()),
            "it is a file of another folder"
        );
        assert_eq!(p.get(1), None);
    }
}
