//! Quick View: what is in a file, large and above the window.

use organza::style::{Display, LengthPercentageAuto};
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, Fit, ImageFill, ImageId, Key, NodeId, Overlay,
    PointerButton, Role, Slot, Ui, VirtualList, div, rich_text, span, text,
};
use organza_markdown::{CodeColors, MarkdownStyle, markdown};
use oryn_words::tr;

use crate::contents::{Contents, Line, Tone, Way, within};
use crate::format;
use crate::icons::Glyph;
use crate::kind::Kind;
use crate::kit::{Kit, TEXT, at, line, show};
use crate::message::{Message, Reach};
use crate::shortcuts::Keymap;
use crate::symbol::{Frame, Symbol};
use crate::system;

/// The window that is left around it.
const AROUND: f32 = 28.;
const HEAD: f32 = 48.;
/// The space beside and above what is shown.
const PAD: f32 = 18.;
/// The part of it that is above the first line and below the last.
const EDGE: f32 = 9.;
/// The widest that a page of text gets, so that its lines can be read.
const PAGE: f32 = 820.;
/// The text of lines, their height, and how wide a character of their font is.
const SMALL: f32 = 12.5;
const ROW: f32 = 19.;
const ADVANCE: f32 = SMALL * 0.61;
/// The rows that a page of the keys leaves in sight.
const STAYS: f32 = 2. * ROW;
const FOLDER: f32 = 160.;

pub(crate) struct QuickView {
    kit: Kit,
    pub node: NodeId,
    name: Slot,
    facts: Slot,
    source: Slot,
    bytes: Slot,
    open: Slot,
    body: Slot,
    foot: Slot,
    style: MarkdownStyle,
    shown: Shown,
}

/// What stands in the body.
#[derive(Default)]
enum Shown {
    #[default]
    Words,
    Lines {
        list: Box<VirtualList>,
        lines: Vec<Line>,
        /// How wide the marks are.
        marks: f32,
    },
    Page,
    Picture {
        id: ImageId,
        pixels: (u32, u32),
        size: (u32, u32),
    },
}

impl QuickView {
    /// Opens it with the keyboard in it. It shows nothing so far.
    pub fn open(ui: &mut Ui, kit: &Kit) -> QuickView {
        let [panel, name, facts, source] = <[Slot; 4]>::default();
        let [bytes, open, body, foot] = <[Slot; 4]>::default();
        let button = |label: &str, key: &str, message| {
            kit.text_button(label, &system::key(key), message)
                .text_color(kit.colors.muted)
        };
        let head = div()
            .flex_row()
            .items_center()
            .gap(6.)
            .h(HEAD)
            .flex_shrink_0()
            .pl(PAD)
            .pr(10.)
            .border_b(1.)
            .border_color(kit.colors.line)
            .child(
                line("")
                    .slot(&name)
                    .role(Role::Heading)
                    .font_weight(FONT_SEMIBOLD),
            )
            .child(
                line("")
                    .slot(&facts)
                    .flex_1()
                    .pl(6.)
                    .text_color(kit.colors.muted),
            )
            .child(
                button(tr!("Source"), "cmd-r", Message::QuickWay(Way::Source))
                    .slot(&source)
                    .hidden(),
            )
            .child(button(tr!("Bytes"), "tab", Message::QuickWay(Way::Bytes)).slot(&bytes))
            .child(button(tr!("Open"), "cmd-o", Message::QuickOpen).slot(&open))
            .child(kit.icon_button(Glyph::Close, 14., tr!("Close"), Message::CloseQuickView));
        let foot_el = line("")
            .slot(&foot)
            .flex_shrink_0()
            .px(PAD)
            .py(8.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .text_color(kit.colors.muted)
            .hidden();
        let (inbox, keys) = (kit.inbox.clone(), kit.keys.clone());
        let el = kit
            .panel(tr!("Quick View"), 12.)
            .slot(&panel)
            .role(Role::Dialog)
            .focusable()
            .tab_index(-1)
            .size_full()
            .flex_col()
            .overflow_hidden()
            .on_key(move |ui, _, key| {
                let message = for_key(key).or_else(|| closes(&keys, key));
                message.inspect(|m| inbox.send(ui, m.clone())).is_some()
            })
            .child(head)
            .child(
                div()
                    .slot(&body)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .py(EDGE)
                    .bg(kit.colors.window),
            )
            .child(foot_el);
        let (inbox, inner) = (kit.inbox.clone(), panel.clone());
        let veil = kit
            .veil(AROUND)
            .on_press(move |ui, _, press| {
                let inside = ui.bounds(at(&inner));
                let beside = !inside.is_some_and(|panel| panel.contains(press.pos));
                if beside && press.button == PointerButton::Primary {
                    inbox.send(ui, Message::CloseQuickView);
                }
                beside
            })
            .child(el);
        let overlay = Overlay {
            modal: true,
            // Escape.
            on_dismiss: Some(Box::new(kit.inbox.sends(Message::CloseQuickView))),
            ..Default::default()
        };
        let node = ui.open_overlay(veil, overlay);
        ui.focus(at(&panel));
        QuickView {
            kit: kit.clone(),
            node,
            name,
            facts,
            source,
            bytes,
            open,
            body,
            foot,
            style: MarkdownStyle {
                code_bg: kit.colors.field,
                border: kit.colors.line,
                muted: kit.colors.muted,
                size: TEXT + 1.,
                line_height: 22.,
                ..MarkdownStyle::new(&kit.widgets)
            },
            shown: Shown::Words,
        }
    }

    pub fn close(mut self, ui: &mut Ui) {
        self.clear(ui);
        ui.close_overlay(self.node);
    }

    /// The room for a picture in a window of this size, in logical pixels.
    pub fn room(kit: &Kit, (width, height): (f32, f32)) -> (f32, f32) {
        let beside = 2. * (AROUND + PAD + 1.);
        let above = (kit.captions.height() - AROUND).max(0.);
        let room = (width - beside, height - beside - above - HEAD);
        (room.0.max(1.), room.1.max(1.))
    }

    /// Whether the picture was made for less room than there is now, in pixels.
    pub fn is_small(&self, room: (u32, u32)) -> bool {
        let Shown::Picture { pixels, size, .. } = self.shown else {
            return false;
        };
        let wanted = within(size, room);
        wanted.0 > pixels.0 + 1 || wanted.1 > pixels.1 + 1
    }

    /// Whether nothing is shown.
    pub fn is_blank(&self, ui: &Ui) -> bool {
        ui.children(at(&self.body)).is_empty()
    }

    /// Takes away what is shown, and gives the memory of a picture back.
    pub fn clear(&mut self, ui: &mut Ui) {
        if let Shown::Picture { id, .. } = std::mem::take(&mut self.shown) {
            ui.remove_image(id);
        }
        ui.clear_children(at(&self.body));
        ui.scroll_to(at(&self.body), 0.);
        self.end(ui, None, 0);
    }

    /// Says which file it is.
    pub fn name(&self, ui: &mut Ui, name: &str, facts: &str) {
        ui.set_text(at(&self.name), name);
        ui.set_text(at(&self.facts), facts);
        show(ui, at(&self.open), Display::Flex, true);
    }

    /// Shows which way the file is shown, and which ways there are.
    pub fn mark(&self, ui: &mut Ui, way: Way, source: bool, bytes: bool) {
        for (slot, is, there) in [
            (&self.source, Way::Source, source),
            (&self.bytes, Way::Bytes, bytes),
        ] {
            let on = way == is;
            show(ui, at(slot), Display::Flex, there);
            ui.set_access(at(slot), |a| a.value = AccessValue::Toggled(on));
            let color = if on {
                self.kit.colors.segment
            } else {
                Color::TRANSPARENT
            };
            ui.set_paint(at(slot), |p| p.bg = color);
        }
    }

    /// Says something in place of the file.
    pub fn say(&mut self, ui: &mut Ui, words: &str) {
        self.clear(ui);
        let words = text(words).text_center().text_color(self.kit.colors.muted);
        ui.append(at(&self.body), middle().child(words));
    }

    /// Says that the file is not there any more, which leaves nothing to do with it.
    pub fn gone(&mut self, ui: &mut Ui, name: &str) {
        self.say(ui, &tr!("{name} is not here any more", name = name));
        for button in [&self.source, &self.bytes, &self.open] {
            show(ui, at(button), Display::Flex, false);
        }
    }

    pub fn show_folder(&mut self, ui: &mut Ui) {
        self.clear(ui);
        let symbol = Symbol::default();
        let frame = Frame {
            width: FOLDER,
            height: FOLDER,
            folder: FOLDER,
            radius: 0.,
        };
        let el = symbol.el(&self.kit, frame);
        ui.append(at(&self.body), middle().child(el));
        symbol.show(ui, &Kind::Folder, None);
    }

    /// Shows what is in a file of `size` bytes. A file that is read again stays
    /// where it was scrolled to.
    pub fn show(&mut self, ui: &mut Ui, contents: Contents, size: u64) {
        let body = at(&self.body);
        let offset = ui.scroll_y(body).unwrap_or(0.);
        self.clear(ui);
        match contents {
            Contents::Lines { lines, .. } if lines.is_empty() => {
                return self.say(ui, tr!("This file is empty"));
            }
            Contents::Lines { lines, cut, .. } => {
                let marks = lines.iter().map(|line| line.mark.len()).max();
                let list = VirtualList::new(ui, body, lines.len(), ROW).with_overscan(4. * ROW);
                self.shown = Shown::Lines {
                    list: Box::new(list),
                    lines,
                    marks: (marks.unwrap_or(0) as f32 * ADVANCE).ceil(),
                };
                self.end(ui, cut, size);
            }
            Contents::Page { source, cut } => {
                let page = markdown(&source, &self.style)
                    .style(|s| s.max_size.width = LengthPercentageAuto::Length(PAGE));
                let page = div()
                    .flex_row()
                    .justify_center()
                    .px(PAD)
                    .py(PAD - EDGE)
                    .child(page);
                ui.append(body, page);
                self.shown = Shown::Page;
                self.end(ui, cut, size);
            }
            Contents::Picture { image, size } => {
                let pixels = (image.width, image.height);
                let id = ui.add_image(image);
                let fill = ImageFill {
                    id,
                    fit: Fit::Contain,
                };
                let whole = LengthPercentageAuto::Percent(1.);
                // A pixel of the picture is one of the screen, so that it is sharp.
                let [width, height] = [size.0, size.1].map(|side| side as f32 / ui.scale());
                let picture = div()
                    .w(width)
                    .h(height)
                    .style(|s| (s.max_size.width, s.max_size.height) = (whole, whole));
                let slot = Slot::default();
                ui.append(body, middle().child(picture.slot(&slot)));
                ui.set_paint(at(&slot), |p| p.image = Some(fill));
                self.shown = Shown::Picture { id, pixels, size };
            }
        }
        ui.scroll_to(body, offset);
    }

    /// Says under a file of `size` bytes that only its first bytes are shown, if so.
    fn end(&self, ui: &mut Ui, cut: Option<u64>, size: u64) {
        show(ui, at(&self.foot), Display::Block, cut.is_some());
        if let Some(cut) = cut {
            let (cut, size) = (format::size(cut), format::size(size));
            let words = tr!(
                "This is the beginning: the first {some} of {all}",
                some = cut,
                all = size,
            );
            ui.set_text(at(&self.foot), &words);
        }
    }

    pub fn scroll(&self, ui: &mut Ui, reach: Reach) {
        let body = at(&self.body);
        let page = ui
            .layout_size(body)
            .map_or(0., |size| (size.h - STAYS).max(ROW));
        let now = ui.scroll_y(body).unwrap_or(0.);
        let to = match reach {
            Reach::PageUp => now - page,
            Reach::PageDown => now + page,
            Reach::Start => 0.,
            Reach::End => f32::MAX,
        };
        ui.scroll_to(body, to);
    }

    /// Brings the lines in view in line with the scroll. It runs in every frame.
    pub fn settle(&mut self, ui: &mut Ui) {
        let Shown::Lines { list, lines, marks } = &mut self.shown else {
            return;
        };
        let (kit, style) = (&self.kit, &self.style);
        list.update(ui, &mut |_, index| row(kit, style, &lines[index], *marks));
    }
}

fn middle() -> El {
    div()
        .size_full()
        .flex_col()
        .items_center()
        .justify_center()
        .px(PAD)
        .py(PAD - EDGE)
}

fn row(kit: &Kit, style: &MarkdownStyle, line: &Line, marks: f32) -> El {
    let parts = line.parts.iter().map(|(tone, words)| {
        let part = span(words.as_str());
        match color(kit, &style.code, *tone) {
            Some(color) => part.text_color(color),
            None => part,
        }
    });
    let mark = text(line.mark.as_str())
        .w(marks)
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_right()
        .text_color(kit.colors.dim);
    div()
        .flex_row()
        .items_start()
        .gap(16.)
        .px(PAD)
        .font_family(&style.mono)
        .text_size(SMALL)
        .line_height(ROW)
        .child(mark)
        .child(rich_text(parts).flex_1().min_w_0().min_h(ROW))
}

fn color(kit: &Kit, colors: &CodeColors, tone: Tone) -> Option<Color> {
    match tone {
        Tone::Plain => None,
        Tone::Keyword => Some(colors.keyword),
        Tone::Quoted => Some(colors.string),
        Tone::Number => Some(colors.number),
        Tone::Comment => Some(colors.comment),
        Tone::Sign => Some(kit.colors.muted),
        Tone::Name => Some(colors.name),
    }
}

fn closes(keys: &Keymap, key: &Key) -> Option<Message> {
    (keys.message(key) == Some(Message::QuickView)).then_some(Message::CloseQuickView)
}

fn for_key(key: &Key) -> Option<Message> {
    if key.shift || key.option || key.control {
        return None;
    }
    let name = key.name.as_str();
    if key.command {
        return match name {
            "o" | "down" => Some(Message::QuickOpen),
            // Without Command a layout that is not Latin has another letter there.
            "r" => Some(Message::QuickWay(Way::Source)),
            _ => None,
        };
    }
    match name {
        "left" | "up" => Some(Message::QuickStep { forward: false }),
        "right" | "down" => Some(Message::QuickStep { forward: true }),
        "pageup" => Some(Message::QuickScroll(Reach::PageUp)),
        "pagedown" => Some(Message::QuickScroll(Reach::PageDown)),
        "home" => Some(Message::QuickScroll(Reach::Start)),
        "end" => Some(Message::QuickScroll(Reach::End)),
        "tab" => Some(Message::QuickWay(Way::Bytes)),
        "r" => Some(Message::QuickWay(Way::Source)),
        _ => None,
    }
}
