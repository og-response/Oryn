//! How the files are shown. One view applies to every folder.

use organza_files::{Sort, SortKey};

use crate::icons::Glyph;
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    List,
    #[default]
    Grid,
}

/// A view as the View panel lists it.
pub(crate) struct ViewInfo {
    pub label: &'static str,
    /// The key that shows it, as `Key` reads it.
    pub key: &'static str,
    /// Its picture: the quiet part and the part that stands out.
    pub picture: (Glyph, Glyph),
    /// None for a view that is not built yet.
    pub mode: Option<Mode>,
}

pub(crate) const VIEWS: [ViewInfo; 6] = [
    ViewInfo {
        label: "List",
        key: "cmd-1",
        picture: (Glyph::ListDim, Glyph::ListTone),
        mode: Some(Mode::List),
    },
    ViewInfo {
        label: "Grid",
        key: "cmd-2",
        picture: (Glyph::GridDim, Glyph::GridTone),
        mode: Some(Mode::Grid),
    },
    ViewInfo {
        label: "Columns",
        key: "cmd-3",
        picture: (Glyph::ColumnsDim, Glyph::ColumnsTone),
        mode: None,
    },
    ViewInfo {
        label: "Gallery",
        key: "cmd-4",
        picture: (Glyph::GalleryDim, Glyph::GalleryTone),
        mode: None,
    },
    ViewInfo {
        label: "Days",
        key: "cmd-5",
        picture: (Glyph::DaysDim, Glyph::DaysTone),
        mode: None,
    },
    ViewInfo {
        label: "Space",
        key: "cmd-6",
        picture: (Glyph::SpaceDim, Glyph::SpaceTone),
        mode: None,
    },
];

impl Mode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::List => "List",
            Mode::Grid => "Grid",
        }
    }

    pub(crate) fn glyph(self) -> Glyph {
        match self {
            Mode::List => Glyph::List,
            Mode::Grid => Glyph::Grid,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowHeight {
    Compact,
    #[default]
    Normal,
    Roomy,
}

impl RowHeight {
    pub(crate) const ALL: [(&'static str, RowHeight); 3] = [
        ("Compact", RowHeight::Compact),
        ("Normal", RowHeight::Normal),
        ("Roomy", RowHeight::Roomy),
    ];

    /// The height of a row and of the symbol in it.
    pub(crate) fn sizes(self) -> (f32, f32) {
        match self {
            RowHeight::Compact => (26., 18.),
            RowHeight::Normal => (32., 22.),
            RowHeight::Roomy => (42., 30.),
        }
    }
}

/// The sort after a click on `key`: a second click turns it round.
pub(crate) fn sort_clicked(sort: Sort, key: SortKey) -> Sort {
    Sort {
        key,
        descending: sort.key == key && !sort.descending,
    }
}

pub(crate) fn sort_arrow(sort: Sort) -> char {
    if sort.descending { '↓' } else { '↑' }
}

/// The least and the greatest [`View::icon`].
pub(crate) const ICON: (f32, f32) = (64., 220.);

/// Everything the user chose about the look of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub theme: Theme,
    pub mode: Mode,
    pub sort: Sort,
    pub row: RowHeight,
    /// The width of a picture in the grid, in logical pixels, from 64 to 220.
    pub icon: f32,
    pub sidebar: bool,
    pub details: bool,
}

impl Default for View {
    fn default() -> View {
        View {
            theme: Theme::default(),
            mode: Mode::default(),
            sort: Sort::default(),
            row: RowHeight::default(),
            icon: 112.,
            sidebar: true,
            details: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_on_a_column_turns_it_round_and_another_column_starts_up() {
        let sort = |key, descending| Sort { key, descending };
        let by_size = sort_clicked(Sort::default(), SortKey::Size);
        assert_eq!(by_size, sort(SortKey::Size, false));
        let turned = sort_clicked(by_size, SortKey::Size);
        assert_eq!(turned, sort(SortKey::Size, true));
        assert_eq!(
            sort_clicked(turned, SortKey::Name),
            sort(SortKey::Name, false)
        );
    }
}
