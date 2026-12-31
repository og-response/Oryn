use organza::style::LengthPercentageAuto;
use organza::{El, FONT_SEMIBOLD, NodeId, Role, Ui, VirtualList, div, text};

use super::{PAD, PAGE};
use crate::contents::Paragraph;
use crate::kit::{Kit, TEXT};

const LINE: f32 = 22.;
const BETWEEN: f32 = 8.;

pub(super) struct Paper {
    list: VirtualList,
    paragraphs: Vec<Paragraph>,
}

impl Paper {
    pub fn new(ui: &mut Ui, body: NodeId, paragraphs: Vec<Paragraph>) -> Paper {
        let list = VirtualList::new(ui, body, paragraphs.len(), LINE + BETWEEN);
        Paper {
            list: list.with_overscan(8. * LINE),
            paragraphs,
        }
    }

    pub fn settle(&mut self, ui: &mut Ui, kit: &Kit) {
        let paragraphs = &self.paragraphs;
        self.list
            .update(ui, &mut |_, index| row(kit, &paragraphs[index], index == 0));
    }
}

fn row(kit: &Kit, paragraph: &Paragraph, first: bool) -> El {
    let words = match paragraph {
        Paragraph::Text(words) => text(words.as_str()),
        Paragraph::Title(words) => text(words.as_str())
            .role(Role::Heading)
            .font_weight(FONT_SEMIBOLD)
            .text_color(kit.colors.muted)
            .when(!first, |el| {
                el.pt(LINE).border_t(1.).border_color(kit.colors.line)
            }),
    };
    let words = words
        .w_full()
        .min_h(LINE)
        .text_size(TEXT + 1.)
        .line_height(LINE)
        .style(|s| s.max_size.width = LengthPercentageAuto::Length(PAGE));
    div()
        .flex_col()
        .items_center()
        .px(PAD)
        .pb(BETWEEN)
        .child(words)
}
