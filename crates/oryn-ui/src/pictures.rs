//! Pictures of files, kept only for the files that are shown. The host makes
//! them, a few at a time, and is asked again only when it has room.

use organza::{Image, ImageId, Ui};

use crate::location::Location;

/// A picture the host should make: `file` in the folder at `folder`, cut to
/// fill `width` by `height` pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureRequest {
    pub ticket: PictureTicket,
    pub folder: Location,
    pub file: String,
    pub width: u32,
    pub height: u32,
}

/// Which picture an answer belongs to. Each request has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureTicket(pub(crate) u32);

#[derive(PartialEq)]
enum State {
    Wanted,
    /// The host makes it.
    Asked(PictureTicket),
    /// The host has answered, with a picture or with none.
    Answered,
}

struct Picture {
    entry: u32,
    state: State,
    /// What is shown. While one of another size is made, it is the old one.
    image: Option<ImageId>,
}

/// The pictures of some entries of a folder, at one size.
#[derive(Default)]
pub(crate) struct Pictures {
    size: (u32, u32),
    /// In the order they are asked for.
    pictures: Vec<Picture>,
}

impl Pictures {
    /// Lets go of all pictures, as another folder has other entries.
    pub fn clear(&mut self, ui: &mut Ui) {
        self.want(ui, []);
    }

    /// Wants the pictures in another size, in pixels. Those that are here stay
    /// until the new ones come.
    pub fn resize(&mut self, size: (u32, u32)) {
        if self.size == size {
            return;
        }
        self.size = size;
        for picture in &mut self.pictures {
            // What the host could not make in one size has none in another.
            if picture.image.is_some() || picture.state != State::Answered {
                picture.state = State::Wanted;
            }
        }
    }

    /// Keeps the pictures of `entries`, wants those that are new and gives
    /// the memory of all others back.
    pub fn want(&mut self, ui: &mut Ui, entries: impl IntoIterator<Item = u32>) {
        let mut old = std::mem::take(&mut self.pictures);
        self.pictures = entries
            .into_iter()
            .map(|entry| match old.iter().position(|p| p.entry == entry) {
                Some(i) => old.swap_remove(i),
                None => Picture {
                    entry,
                    state: State::Wanted,
                    image: None,
                },
            })
            .collect();
        for image in old.into_iter().filter_map(|p| p.image) {
            ui.remove_image(image);
        }
    }

    /// The folder was listed again, and `to` says where an entry with the same
    /// content is now. Its picture goes with it, also one that is being made.
    pub fn carry(&mut self, ui: &mut Ui, to: impl Fn(u32) -> Option<u32>) {
        self.pictures.retain_mut(|picture| {
            let now = to(picture.entry);
            match (now, picture.image) {
                (Some(entry), _) => picture.entry = entry,
                (None, Some(image)) => ui.remove_image(image),
                (None, None) => {}
            }
            now.is_some()
        });
    }

    /// The next picture to ask the host for: its entry and its size. The answer
    /// comes with `ticket`, which was not used before.
    pub fn next(&mut self, ticket: PictureTicket) -> Option<(u32, (u32, u32))> {
        let mut pictures = self.pictures.iter_mut();
        let picture = pictures.find(|p| p.state == State::Wanted)?;
        picture.state = State::Asked(ticket);
        Some((picture.entry, self.size))
    }

    /// Takes an answer of the host. Returns the entry it is for, or None when
    /// it is for none of these, or for one that left the view meanwhile.
    pub fn arrived(
        &mut self,
        ui: &mut Ui,
        ticket: PictureTicket,
        image: Option<&Image>,
    ) -> Option<u32> {
        let mut pictures = self.pictures.iter_mut();
        let picture = pictures.find(|p| p.state == State::Asked(ticket))?;
        picture.state = State::Answered;
        let image = image.map(|image| ui.add_image(image.clone()));
        if let Some(old) = std::mem::replace(&mut picture.image, image) {
            ui.remove_image(old);
        }
        Some(picture.entry)
    }

    pub fn get(&self, entry: u32) -> Option<ImageId> {
        self.pictures.iter().find(|p| p.entry == entry)?.image
    }
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;

    fn ui() -> Ui {
        Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div())
    }

    fn picture() -> Image {
        Image::new(1, 1, vec![255; 4]).expect("one pixel")
    }

    /// Asks for all that is wanted, with the tickets from `first` on.
    fn asked(p: &mut Pictures, first: u32) -> Vec<u32> {
        (first..)
            .map_while(|ticket| Some(p.next(PictureTicket(ticket))?.0))
            .collect()
    }

    /// The answer to the request with `ticket`.
    fn answer(ui: &mut Ui, p: &mut Pictures, ticket: u32) -> Option<u32> {
        p.arrived(ui, PictureTicket(ticket), Some(&picture()))
    }

    #[test]
    fn it_asks_once_for_each_file_in_view_and_lets_go_of_the_others() {
        let (mut ui, mut p) = (ui(), Pictures::default());
        p.want(&mut ui, [3, 4]);
        assert_eq!(asked(&mut p, 1), [3, 4]);
        assert_eq!(answer(&mut ui, &mut p, 1), Some(3));
        assert_eq!(p.arrived(&mut ui, PictureTicket(2), None), Some(4));
        let three = p.get(3).expect("it came");
        p.want(&mut ui, [4, 5]);
        assert_eq!(
            asked(&mut p, 3),
            [5],
            "4 has no picture and is not asked for again"
        );
        assert_eq!(p.get(3), None);
        assert!(ui.image(three).is_none(), "its pixels are gone too");
    }

    #[test]
    fn pictures_go_with_their_files_when_the_folder_is_listed_again() {
        let (mut ui, mut p) = (ui(), Pictures::default());
        p.want(&mut ui, [1, 2, 3]);
        assert_eq!(asked(&mut p, 1), [1, 2, 3]);
        answer(&mut ui, &mut p, 1);
        answer(&mut ui, &mut p, 2);
        let (one, two) = (p.get(1).expect("it came"), p.get(2).expect("it came"));
        // The first file moved, the second went, and the third is still being made.
        p.carry(&mut ui, |entry| (entry != 2).then_some(entry + 1));
        assert_eq!((p.get(2), p.get(1)), (Some(one), None));
        assert!(ui.image(two).is_none(), "its pixels are gone");
        assert_eq!(asked(&mut p, 4), [0; 0], "the third is not made twice");
        assert_eq!(answer(&mut ui, &mut p, 3), Some(4));
    }

    #[test]
    fn an_answer_that_comes_too_late_is_dropped() {
        let (mut ui, mut p) = (ui(), Pictures::default());
        p.want(&mut ui, [1]);
        assert_eq!(asked(&mut p, 1), [1]);
        // The file left the view and came back, and its picture is asked for again.
        p.clear(&mut ui);
        p.want(&mut ui, [1]);
        assert_eq!(asked(&mut p, 2), [1]);
        assert_eq!(answer(&mut ui, &mut p, 1), None);
        assert_eq!(answer(&mut ui, &mut p, 2), Some(1));
        assert_eq!(p.arrived(&mut ui, PictureTicket(2), None), None);
        assert!(p.get(1).is_some());
    }

    #[test]
    fn a_picture_stays_until_the_one_of_another_size_comes() {
        let (mut ui, mut p) = (ui(), Pictures::default());
        p.want(&mut ui, [1, 2, 3]);
        assert_eq!(asked(&mut p, 1), [1, 2, 3]);
        answer(&mut ui, &mut p, 1);
        p.arrived(&mut ui, PictureTicket(2), None);
        let small = p.get(1).expect("it came");
        p.resize((20, 20));
        p.resize((20, 20));
        assert_eq!(p.get(1), Some(small));
        assert_eq!(p.next(PictureTicket(4)), Some((1, (20, 20))));
        assert_eq!(asked(&mut p, 5), [3], "2 has no picture");
        assert_eq!(answer(&mut ui, &mut p, 3), None, "it is too small now");
        assert_eq!(answer(&mut ui, &mut p, 4), Some(1));
        assert!(p.get(1).is_some_and(|large| large != small) && ui.image(small).is_none());
    }
}
