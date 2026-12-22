//! Where each file lies in the file area. A list is a grid of one column.

use std::ops::Range;

use organza::{Point, Size, point};

/// Tiles of one size, in rows from the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tiles {
    pub columns: usize,
    pub tile: Size,
    gap: f32,
    side: f32,
    top: f32,
    bottom: f32,
}

impl Tiles {
    /// Rows of `height` across a view of `width`.
    pub fn list(width: f32, height: f32) -> Tiles {
        let side = 8.;
        let tile = Size {
            w: (width - 2. * side).max(0.),
            h: height,
        };
        Tiles {
            columns: 1,
            tile,
            gap: 1.,
            side,
            top: 0.,
            bottom: 12.,
        }
    }

    /// As many columns as fit in `width` with tiles at least `least` wide.
    /// The tiles share what is left of the width.
    pub fn grid(width: f32, least: f32, height: f32) -> Tiles {
        let (side, gap) = (14., 6.);
        let inner = (width - 2. * side).max(0.);
        let columns = (((inner + gap) / (least + gap)) as usize).max(1);
        let tile = Size {
            w: (inner - (columns - 1) as f32 * gap) / columns as f32,
            h: height,
        };
        Tiles {
            columns,
            tile,
            gap,
            side,
            top: side,
            bottom: side,
        }
    }

    fn pitch(&self) -> f32 {
        self.tile.h + self.gap
    }

    /// The top left corner of tile `index`.
    pub fn origin(&self, index: usize) -> Point {
        let (row, column) = (index / self.columns, index % self.columns);
        point(
            self.side + column as f32 * (self.tile.w + self.gap),
            self.top + row as f32 * self.pitch(),
        )
    }

    /// The tile at `p`. The gap under a tile counts as the tile when there is
    /// one column, so a list has no dead lines.
    pub fn at(&self, p: Point) -> Option<usize> {
        let (x, y) = (p.x - self.side, p.y - self.top);
        if y < 0. {
            return None;
        }
        let row = (y / self.pitch()) as usize;
        if self.columns == 1 && self.gap < 2. {
            return Some(row);
        }
        let pitch = self.tile.w + self.gap;
        let column = (x / pitch) as usize;
        let inside = x >= 0.
            && column < self.columns
            && x - column as f32 * pitch < self.tile.w
            && y - row as f32 * self.pitch() < self.tile.h;
        inside.then_some(row * self.columns + column)
    }

    /// The height of `count` tiles with the space around them.
    pub fn height(&self, count: usize) -> f32 {
        match count.div_ceil(self.columns) {
            0 => 0.,
            rows => self.top + rows as f32 * self.pitch() - self.gap + self.bottom,
        }
    }

    /// How many tiles a view of `height` can show parts of at once.
    pub fn capacity(&self, height: f32) -> usize {
        ((height / self.pitch()).ceil() as usize + 1) * self.columns
    }

    /// The tiles to keep for a view of `height` scrolled to `offset`: always
    /// the [`Tiles::capacity`] of the view, or all there are.
    pub fn near(&self, offset: f32, height: f32, count: usize) -> Range<usize> {
        let kept = self.capacity(height).min(count);
        let row = ((offset - self.top).max(0.) / self.pitch()) as usize;
        let first = (row * self.columns).min(count - kept);
        first..first + kept
    }

    /// The offset nearest to `offset` that shows tile `index` whole in a view of `height`.
    pub fn reveal(&self, index: usize, offset: f32, height: f32) -> f32 {
        let top = self.origin(index).y;
        let above = top - self.top;
        let below = top + self.tile.h + self.bottom.min(8.) - height;
        offset.max(below).min(above)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_fits_as_many_columns_as_it_can_and_shares_the_rest() {
        let t = Tiles::grid(28. + 3. * 130. + 2. * 6. + 5., 130., 100.);
        assert_eq!(t.columns, 3);
        assert!((t.tile.w - (130. + 5. / 3.)).abs() < 1e-3);
        assert_eq!(Tiles::grid(10., 130., 100.).columns, 1);
    }

    #[test]
    fn a_point_is_in_the_tile_drawn_there_and_the_gaps_are_empty() {
        for tiles in [Tiles::grid(700., 130., 100.), Tiles::list(700., 32.)] {
            for index in [0, 1, 7, 90_001] {
                let o = tiles.origin(index);
                assert_eq!(tiles.at(point(o.x + 1., o.y + 1.)), Some(index));
                assert_eq!(
                    tiles.at(point(o.x + tiles.tile.w - 1., o.y + tiles.tile.h - 1.)),
                    Some(index)
                );
            }
        }
        let grid = Tiles::grid(700., 130., 100.);
        let o = grid.origin(1);
        assert_eq!(grid.at(point(o.x - 3., o.y + 5.)), None);
        assert_eq!(grid.at(point(o.x + 5., o.y - 3.)), None);
        let list = Tiles::list(700., 32.);
        assert_eq!(
            list.at(point(2., 32.5)),
            Some(0),
            "the line between two rows is the upper one's"
        );
    }

    #[test]
    fn the_kept_tiles_cover_the_view_at_every_offset() {
        let count = 1000;
        for tiles in [Tiles::grid(700., 130., 100.), Tiles::list(700., 32.)] {
            let view = 500.;
            let end = tiles.height(count) - view;
            for step in 0..=400 {
                let offset = end * step as f32 / 400.;
                let kept = tiles.near(offset, view, count);
                assert_eq!(kept.len(), tiles.capacity(view));
                for index in 0..count {
                    let top = tiles.origin(index).y - offset;
                    if top + tiles.tile.h > 0. && top < view {
                        assert!(kept.contains(&index), "{index} at {offset}");
                    }
                }
            }
        }
    }

    #[test]
    fn revealing_moves_only_as_far_as_it_must() {
        let list = Tiles::list(700., 31.);
        assert_eq!(list.reveal(3, 0., 320.), 0.);
        assert_eq!(list.reveal(20, 0., 320.), 20. * 32. + 31. + 8. - 320.);
        assert_eq!(list.reveal(2, 500., 320.), 64.);
    }
}
