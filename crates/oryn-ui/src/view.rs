use organza_files::{Sort, SortKey};
use oryn_words::tr;

use crate::folder::Arrangement;
use crate::icons::Glyph;
use crate::measures::FactSet;
use crate::theme::{Accent, Backdrop, Layout, Skin, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    List,
    #[default]
    Grid,
    Columns,
}

pub(crate) struct ViewInfo {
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

pub(crate) fn sort_clicked(sort: Sort, key: SortKey) -> Sort {
    Sort {
        key,
        descending: sort.key == key && !sort.descending,
    }
}

pub(crate) fn sort_arrow(sort: Sort) -> char {
    if sort.descending { '↓' } else { '↑' }
}

pub(crate) const ICON: (f32, f32) = (64., 220.);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub theme: Theme,
    pub accent: Accent,
    pub layout: Layout,
    pub backdrop: Backdrop,
    pub sidebar: bool,
    pub details: bool,
}

impl Default for View {
    fn default() -> View {
        View {
            theme: Theme::default(),
            accent: Accent::default(),
            layout: Layout::default(),
            backdrop: Backdrop::default(),
            sidebar: true,
            details: true,
        }
    }
}

impl View {
    pub fn skin(&self) -> Skin {
        Skin {
            theme: self.theme,
            accent: self.accent,
            layout: self.layout,
            backdrop: self.backdrop,
        }
    }

    pub fn with(self, skin: Skin) -> View {
        View {
            theme: skin.theme,
            accent: skin.accent,
            layout: skin.layout,
            backdrop: skin.backdrop,
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OtherPane {
    pub shown: bool,
    pub right: bool,
    pub files: FileView,
    pub folder: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FileView {
    pub mode: Mode,
    pub sort: Sort,
    pub row: RowHeight,
    pub icon: f32,
    pub hidden: bool,
    pub folders: FoldersFirst,
    pub groups: bool,
    pub facts: FactSet,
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
            groups: false,
            facts: FactSet::default(),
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
