//! How the window and the files in it are shown.

use organza_files::{Sort, SortKey};
use oryn_words::tr;

use crate::folder::Arrangement;
use crate::icons::Glyph;
use crate::theme::{Accent, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    List,
    #[default]
    Grid,
    Columns,
}

/// A view as the View panel lists it.
pub(crate) struct ViewInfo {
    /// Its picture: the quiet part and the part that stands out.
    pub picture: (Glyph, Glyph),
    pub mode: Mode,
}

pub(crate) const VIEWS: [ViewInfo; 3] = [
    ViewInfo {
        picture: (Glyph::ListDim, Glyph::ListTone),
        mode: Mode::List,
    },
    ViewInfo {
        picture: (Glyph::GridDim, Glyph::GridTone),
        mode: Mode::Grid,
    },
    ViewInfo {
        picture: (Glyph::ColumnsDim, Glyph::ColumnsTone),
        mode: Mode::Columns,
    },
];

impl Mode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::List => tr!("List"),
            Mode::Grid => tr!("Grid"),
            Mode::Columns => tr!("Columns"),
        }
    }

    pub(crate) fn glyph(self) -> Glyph {
        match self {
            Mode::List => Glyph::List,
            Mode::Grid => Glyph::Grid,
            Mode::Columns => Glyph::Columns,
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
    pub(crate) const ALL: [RowHeight; 3] =
        [RowHeight::Compact, RowHeight::Normal, RowHeight::Roomy];

    pub(crate) fn label(self) -> &'static str {
        match self {
            RowHeight::Compact => tr!("Compact", context = "rows"),
            RowHeight::Normal => tr!("Normal", context = "rows"),
            RowHeight::Roomy => tr!("Roomy", context = "rows"),
        }
    }

    /// The height of a row and of the symbol in it.
    pub(crate) fn sizes(self) -> (f32, f32) {
        match self {
            RowHeight::Compact => (26., 18.),
            RowHeight::Normal => (32., 22.),
            RowHeight::Roomy => (42., 30.),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FoldersFirst {
    #[default]
    Always,
    ExceptByDate,
    Never,
}

impl FoldersFirst {
    fn applies(self, key: SortKey) -> bool {
        match self {
            FoldersFirst::Always => true,
            FoldersFirst::ExceptByDate => key != SortKey::Modified,
            FoldersFirst::Never => false,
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

/// The least and the greatest [`FileView::icon`].
pub(crate) const ICON: (f32, f32) = (64., 220.);

/// What the user chose about the look of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub theme: Theme,
    pub accent: Accent,
    pub sidebar: bool,
    pub details: bool,
}

impl Default for View {
    fn default() -> View {
        View {
            theme: Theme::default(),
            accent: Accent::default(),
            sidebar: true,
            details: true,
        }
    }
}

/// The pane that is not active, for a window that opens later.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OtherPane {
    /// Whether both panes are on the screen, as far as there is room.
    pub shown: bool,
    /// Whether it is the right one.
    pub right: bool,
    pub files: FileView,
    /// The path of its folder in front, or of the one it was asked for until one has come.
    pub folder: Option<String>,
}

/// How the files are shown. It applies to every folder of a pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FileView {
    pub mode: Mode,
    pub sort: Sort,
    pub row: RowHeight,
    /// The width of a picture in the grid, in logical pixels, from 64 to 220.
    pub icon: f32,
    /// Whether files that the system hides are shown.
    pub hidden: bool,
    pub folders: FoldersFirst,
}

impl Default for FileView {
    fn default() -> FileView {
        FileView {
            mode: Mode::default(),
            sort: Sort::default(),
            row: RowHeight::default(),
            icon: 112.,
            hidden: false,
            folders: FoldersFirst::default(),
        }
    }
}

impl FileView {
    pub(crate) fn arrangement(&self) -> Arrangement {
        Arrangement {
            sort: self.sort,
            hidden: self.hidden,
            mixed: !self.folders.applies(self.sort.key),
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
