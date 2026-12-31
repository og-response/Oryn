use std::collections::BTreeMap;
use std::sync::Arc;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Color, Fit, Image, ImageFill, ImageId, NodeId, Rect, Role, Slot, Ui, VirtualList, div, rgb,
    text,
};
use oryn_words::tr;

use super::PAD;
use crate::contents::Pages;
use crate::kit::at;

const WIDEST: f32 = 1000.;
const LARGER: f32 = 2.;
const GAP: f32 = 14.;
const AHEAD: f32 = 600.;
const THIN: f32 = 0.02;
const ON_PAPER: Color = rgb(0x5B6072);

enum Drawn {
    Image { id: ImageId, width: u32 },
    Failed,
}

pub(super) struct PageViews {
    pages: Arc<dyn Pages>,
    list: VirtualList,
    slots: BTreeMap<usize, Slot>,
    drawn: BTreeMap<usize, Drawn>,
    asked: Option<usize>,
    column: f32,
    widest: f32,
}

impl PageViews {
    pub fn new(ui: &mut Ui, body: NodeId, pages: Arc<dyn Pages>) -> PageViews {
        let sizes = pages.sizes();
        let widest = sizes.iter().fold(1_f32, |most, size| most.max(size.0));
        let column = (widest * LARGER).min(WIDEST);
        let room = ui
            .layout_size(body)
            .map_or(column, |size| size.w - 2. * PAD);
        let first = sizes.first().map_or(1., |&size| shape(size));
        let height = column.min(room.max(1.)) / first + GAP;
        PageViews {
            list: VirtualList::new(ui, body, sizes.len(), height).with_overscan(AHEAD),
            pages,
            slots: BTreeMap::new(),
            drawn: BTreeMap::new(),
            asked: None,
            column,
            widest,
        }
    }

    pub fn settle(&mut self, ui: &mut Ui, edge: Color) {
        let (slots, sizes) = (&mut self.slots, self.pages.sizes());
        let (column, widest) = (self.column, self.widest);
        self.list.update(ui, &mut |_, index| {
            let slot = Slot::default();
            slots.insert(index, slot.clone());
            let size = sizes[index];
            let page = div()
                .slot(&slot)
                .role(Role::Image)
                .access_label(label(index, sizes.len()))
                .flex_row()
                .items_center()
                .justify_center()
                .bg(Color::WHITE)
                .border(1.)
                .border_color(edge)
                .style(|s| {
                    s.size.width = Dimension::Percent(size.0.max(1.) / widest);
                    s.aspect_ratio = Some(shape(size));
                });
            let column = div()
                .w_full()
                .flex_col()
                .items_center()
                .style(|s| s.max_size.width = LengthPercentageAuto::Length(column))
                .child(page);
            div()
                .w_full()
                .flex_col()
                .items_center()
                .px(PAD)
                .pb(GAP)
                .child(column)
        });
        let built: Vec<usize> = self.list.items().map(|(index, _)| index).collect();
        self.slots.retain(|index, _| built.contains(index));
        self.drawn.retain(|index, drawn| {
            let stays = built.contains(index);
            if let (false, Drawn::Image { id, .. }) = (stays, drawn) {
                ui.remove_image(*id);
            }
            stays
        });
        for (index, slot) in &self.slots {
            let node = at(slot);
            match self.drawn.get(index) {
                Some(&Drawn::Image { id, .. }) => {
                    let fill = ImageFill {
                        id,
                        fit: Fit::Fill,
                        hole: None,
                    };
                    if ui.paint(node).is_some_and(|p| p.image != Some(fill)) {
                        ui.set_paint(node, |p| p.image = Some(fill));
                    }
                }
                Some(Drawn::Failed) if ui.children(node).is_empty() => {
                    let words = tr!("This page cannot be shown");
                    ui.append(node, text(words).text_color(ON_PAPER));
                    ui.set_access(node, |a| a.label = Some(words.into()));
                }
                _ => {}
            }
        }
    }

    pub fn next(&mut self, ui: &Ui) -> Option<(usize, u32)> {
        if self.asked.is_some() {
            return None;
        }
        let view = ui.bounds(self.list.container())?;
        let wants = |(&index, slot): (&usize, &Slot)| {
            let bounds = ui.bounds(slot.get()?)?;
            let wide = (bounds.w * ui.scale()).round() as u32;
            let has = match self.drawn.get(&index) {
                Some(Drawn::Failed) => return None,
                Some(Drawn::Image { width, .. }) => *width,
                None => 0,
            };
            (wide > has + 1).then(|| (away(view, bounds), index, wide))
        };
        let nearest = (self.slots.iter().filter_map(wants)).min_by(|a, b| a.0.total_cmp(&b.0));
        let (_, index, width) = nearest?;
        self.asked = Some(index);
        Some((index, width))
    }

    pub fn took(&mut self, ui: &mut Ui, page: usize, width: u32, image: Option<Image>) {
        self.asked = None;
        if !self.slots.contains_key(&page) {
            return;
        }
        let new = match image.filter(Image::is_well_formed) {
            Some(image) => Drawn::Image {
                id: ui.add_image(image),
                width,
            },
            None => Drawn::Failed,
        };
        if let Some(Drawn::Image { id, .. }) = self.drawn.insert(page, new) {
            ui.remove_image(id);
        }
    }

    pub fn place(&self, ui: &Ui) -> Option<String> {
        let view = ui.bounds(self.list.container())?;
        let middle = view.y + view.h / 2.;
        let mut pages = self.slots.iter();
        let (&index, _) = pages.find(|(_, slot)| {
            let bounds = slot.get().and_then(|slot| ui.bounds(slot));
            bounds.is_some_and(|page| page.bottom() + GAP >= middle)
        })?;
        Some(label(index, self.pages.sizes().len()))
    }

    pub fn pages(&self) -> Arc<dyn Pages> {
        self.pages.clone()
    }

    pub fn leave(self, ui: &mut Ui) {
        self.pages.close();
        for drawn in self.drawn.into_values() {
            if let Drawn::Image { id, .. } = drawn {
                ui.remove_image(id);
            }
        }
    }
}

fn label(index: usize, count: usize) -> String {
    let (number, all) = (oryn_words::number(index + 1), oryn_words::number(count));
    tr!("Page {number} of {all}", number = number, all = all)
}

fn shape((width, height): (f32, f32)) -> f32 {
    let shape = width / height;
    if shape.is_finite() && shape > 0. {
        shape.clamp(THIN, 1. / THIN)
    } else {
        1.
    }
}

fn away(view: Rect, page: Rect) -> f32 {
    (view.y - page.bottom()).max(page.y - view.bottom()).max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_no_size_has_a_shape_too() {
        for (size, right) in [
            ((200., 100.), 2.),
            ((0., 100.), 1.),
            ((1., 0.), 1.),
            ((f32::NAN, 1.), 1.),
            ((1., 9000.), THIN),
            ((9000., 1.), 1. / THIN),
        ] {
            assert_eq!(shape(size), right, "{size:?}");
        }
    }

    #[test]
    fn a_page_in_view_is_nearer_than_any_other() {
        let view = Rect::new(0., 100., 10., 100.);
        let page = |y| Rect::new(0., y, 10., 50.);
        assert_eq!(
            [20., 60., 150., 230.].map(|y| away(view, page(y))),
            [30., 0., 0., 30.]
        );
    }
}
