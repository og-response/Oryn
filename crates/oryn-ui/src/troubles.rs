//! The dialog that lists what could not be done, and why.

use organza::{El, NodeId, Slot, Ui, VirtualList, div, text};

use crate::dialog::{self, Bar, title};
use crate::format;
use crate::kit::{Kit, at};
use crate::work::{Trouble, Troubles};

/// The height of a row whose texts are not wrapped, and how high the rows get.
const ROW: f32 = 53.;
const ROWS: f32 = 7. * ROW;

pub(crate) struct TroublesDialog {
    kit: Kit,
    pub node: NodeId,
    list: Vec<Trouble>,
    rows: VirtualList,
}

impl TroublesDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, troubles: Troubles) -> TroublesDialog {
        let (body, bar) = (Slot::default(), Bar::default());
        let Troubles { count, list } = troubles;
        let head = format!("{} had problems", format::items(count));
        let content = div()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .px(24.)
                    .pt(22.)
                    .pb(14.)
                    .child(title(&head)),
            )
            .child(
                kit.widgets
                    .scroll_area(div().slot(&body).relative())
                    .max_h(ROWS)
                    .min_h_0(),
            );
        let node = dialog::open(ui, kit, &head, (640., None), content, &bar);
        let first = if list.len() < count {
            format!("The first {} are listed", format::number(list.len()))
        } else {
            String::new()
        };
        bar.show(ui, kit, "Close", true, &first, false);
        bar.offer_cancel(ui, false);
        bar.focus(ui);
        let view = ui.parent(at(&body)).expect("the rows scroll in it");
        let rows = VirtualList::new(ui, view, list.len(), ROW).with_overscan(2. * ROW);
        TroublesDialog {
            kit: kit.clone(),
            node,
            list,
            rows,
        }
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        let (kit, list) = (&self.kit, &self.list);
        self.rows.update(ui, &mut |_, index| row(kit, &list[index]));
    }
}

/// The path and the reason in full, however many lines they take.
fn row(kit: &Kit, trouble: &Trouble) -> El {
    div().flex_shrink_0().pl(24.).child(
        div()
            .flex_col()
            .py(6.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(text(&trouble.path))
            .child(text(&trouble.why).text_color(kit.colors.muted)),
    )
}
