use std::sync::Arc;
use std::time::Duration;

use organza::Image;
use oryn_words::tr;

use crate::location::Location;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Whole,
    Source,
    Bytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub ticket: u32,
    pub folder: Location,
    pub file: String,
    pub way: Way,
    pub room: (u32, u32),
}

#[derive(Clone)]
pub struct EditRequest {
    pub ticket: u32,
    pub task: EditTask,
}

#[derive(Clone)]
pub enum EditTask {
    Open {
        folder: Location,
        file: String,
    },
    Save {
        draft: Arc<dyn Draft>,
        text: Arc<str>,
        over: bool,
    },
}

pub enum Edited {
    Opened(Arc<dyn Draft>, String),
    Saved(Saved),
}

pub trait Draft: Send + Sync {
    fn save(&self, text: &str, over: bool) -> Result<Saved, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Kept,
    Changed,
    Gone,
}

pub enum Found {
    Contents(Contents),
    Picture(Option<(u32, u32)>),
}

pub enum Contents {
    Lines {
        lines: Vec<Line>,
        cut: Option<u64>,
        bytes: bool,
    },
    Page {
        source: String,
        cut: Option<u64>,
    },
    Picture {
        image: Image,
        size: (u32, u32),
    },
    Paper {
        paragraphs: Vec<Paragraph>,
        cut: bool,
    },
    Sheets(Vec<Sheet>),
    Pages(Arc<dyn Pages>),
    Sound(Sound),
    Film(Film),
}

impl Contents {
    pub(crate) fn is_whole_text(&self) -> bool {
        matches!(
            self,
            Contents::Lines {
                cut: None,
                bytes: false,
                ..
            } | Contents::Page { cut: None, .. }
        )
    }

    pub(crate) fn fact(&self) -> Option<String> {
        let sides = |(width, height)| format!("{width} × {height}");
        match self {
            Contents::Picture { size, .. } => Some(sides(*size)),
            Contents::Pages(pages) => {
                let count = pages.sizes().len();
                Some(tr!("{count} page", "{count} pages", count = count))
            }
            Contents::Film(film) => film.size.map(sides),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Paragraph {
    Title(String),
    Text(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    pub cut: bool,
}

pub trait Pages: Send + Sync {
    fn sizes(&self) -> &[(f32, f32)];

    fn draw(&self, page: usize, width: u32) -> Result<Image, String>;

    fn close(&self);
}

#[derive(Clone)]
pub struct PageRequest {
    pub ticket: u32,
    pub page: usize,
    pub width: u32,
    pub pages: Arc<dyn Pages>,
}

pub struct Sound {
    pub title: Option<String>,
    pub by: Option<String>,
    pub facts: Vec<(String, String)>,
    pub length: Option<Duration>,
    pub player: Box<dyn Player>,
}

pub trait Player: Send {
    fn play(&self);

    fn pause(&self);

    fn seek(&self, to: Duration);

    fn heard(&self) -> Heard;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub on: bool,
    pub at: Duration,
    pub trouble: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Film {
    pub picture: Option<Image>,
    pub size: Option<(u32, u32)>,
    pub facts: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub mark: String,
    pub parts: Vec<(Tone, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Keyword,
    Quoted,
    Number,
    Comment,
    Sign,
    Name,
}

pub(crate) fn within(size: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let [width, height] = [size.0, size.1].map(|side| f64::from(side.max(1)));
    let scale = (f64::from(room.0) / width).min(f64::from(room.1) / height);
    let side = |side: f64| (side * scale.min(1.)).round().max(1.) as u32;
    (side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_the_room_in_its_own_shape_and_is_not_enlarged() {
        for (size, room, right) in [
            ((400, 200), (100, 100), (100, 50)),
            ((200, 400), (100, 100), (50, 100)),
            ((40, 20), (100, 100), (40, 20)),
            ((60_000, 10), (600, 600), (600, 1)),
            ((0, 0), (100, 100), (1, 1)),
        ] {
            assert_eq!(within(size, room), right, "{size:?} in {room:?}");
        }
    }
}
