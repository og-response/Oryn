mod edit;
mod film;
mod pages;
mod paper;
mod sheets;
mod sound;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use organza::style::{Display, LengthPercentageAuto};
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, Fit, Image, ImageFill, ImageId, Key, NodeId, Overlay,
    PointerButton, Role, Slot, Ui, VirtualList, div, rich_text, span, text,
};
use organza_markdown::{CodeColors, MarkdownStyle, markdown};
use organza_widgets::CodeEditor;
use oryn_words::tr;

use crate::contents::{Contents, Line, Pages, Paragraph, Tone, Way, within};
use crate::format;
use crate::icons::Glyph;
use crate::kind::Kind;
use crate::kit::{Kit, TEXT, at, line, show};
use crate::message::{Edit, Message, Reach};
use crate::shortcuts::Keymap;
use crate::symbol::{Frame, Symbol};
use crate::system;
use film::show as show_film;
use pages::PageViews;
use paper::Paper;
use sheets::Sheets;
use sound::SoundView;

const AROUND: f32 = 28.;
const HEAD: f32 = 48.;
const PAD: f32 = 18.;
const EDGE: f32 = 9.;
const PAGE: f32 = 820.;
const SMALL: f32 = 12.5;
const ROW: f32 = 19.;
const ADVANCE: f32 = SMALL * 0.61;
const STAYS: f32 = 2. * ROW;
const FOLDER: f32 = 160.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    Sheet(usize),
    Play,
    Seek(f32),
    Skip { forward: bool },
}

pub(crate) struct QuickView {
    kit: Kit,
    pub node: NodeId,
    name: Slot,
    facts: Slot,
    source: Slot,
    bytes: Slot,
    open: Slot,
    edit: Slot,
    save: Slot,
    stop: Slot,
    is_editing: Rc<Cell<bool>>,
    panel: Slot,
    top: Slot,
    body: Slot,
    foot: Slot,
    style: MarkdownStyle,
    shown: Shown,
}

#[derive(Default)]
enum Shown {
    #[default]
    Words,
    Lines {
        list: Box<VirtualList>,
        lines: Vec<Line>,
        marks: f32,
    },
    Page,
    Picture {
        id: ImageId,
        pixels: (u32, u32),
        size: (u32, u32),
    },
    Paper(Paper),
    Sheets(Box<Sheets>),
    Pages(Box<PageViews>),
    Sound(Box<SoundView>),
    Film(Option<ImageId>),
    Editor(CodeEditor),
}

impl QuickView {
    pub fn open(ui: &mut Ui, kit: &Kit) -> QuickView {
        let [panel, name, facts, source] = <[Slot; 4]>::default();
        let [bytes, open, top, body, foot] = <[Slot; 5]>::default();
        let [edit, save, stop] = <[Slot; 3]>::default();
        let is_editing = Rc::new(Cell::new(false));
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
            .child(
                button(tr!("Edit"), "e", Message::QuickEdit(Edit::Begin))
                    .slot(&edit)
                    .hidden(),
            )
            .child(
                button(tr!("Save"), "cmd-s", Message::QuickEdit(Edit::Save))
                    .slot(&save)
                    .hidden(),
            )
            .child(
                button(tr!("Done"), "escape", Message::QuickEdit(Edit::Stop))
                    .slot(&stop)
                    .hidden(),
            )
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
        let edits = is_editing.clone();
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
                let message = if edits.get() {
                    for_edit_key(key)
                } else {
                    for_key(key).or_else(|| closes(&keys, key))
                };
                message.inspect(|m| inbox.send(ui, m.clone())).is_some()
            })
            .child(head)
            .child(
                div()
                    .slot(&top)
                    .flex_shrink_0()
                    .border_b(1.)
                    .border_color(kit.colors.line)
                    .hidden(),
            )
            .child(
                div()
                    .slot(&body)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_scroll()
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
            edit,
            save,
            stop,
            is_editing,
            panel,
            top,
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

    pub fn room(kit: &Kit, (width, height): (f32, f32)) -> (f32, f32) {
        let beside = 2. * (AROUND + PAD + 1.);
        let above = (kit.captions.height() - AROUND).max(0.);
        let room = (width - beside, height - beside - above - HEAD);
        (room.0.max(1.), room.1.max(1.))
    }

    pub fn is_small(&self, room: (u32, u32)) -> bool {
        let Shown::Picture { pixels, size, .. } = self.shown else {
            return false;
        };
        let wanted = within(size, room);
        wanted.0 > pixels.0 + 1 || wanted.1 > pixels.1 + 1
    }

    pub fn is_blank(&self, ui: &Ui) -> bool {
        ui.children(at(&self.body)).is_empty()
    }

    pub fn clear(&mut self, ui: &mut Ui) {
        match std::mem::take(&mut self.shown) {
            Shown::Picture { id, .. } | Shown::Film(Some(id)) => ui.remove_image(id),
            Shown::Pages(pages) => pages.leave(ui),
            _ => {}
        }
        for part in [&self.top, &self.body] {
            ui.clear_children(at(part));
        }
        show(ui, at(&self.top), Display::Block, false);
        self.complain(ui, None);
        ui.scroll_to(at(&self.body), 0.);
        ui.scroll_to_x(at(&self.body), 0.);
    }

    pub fn name(&self, ui: &mut Ui, name: &str, facts: &str) {
        ui.set_text(at(&self.name), name);
        ui.set_text(at(&self.facts), facts);
        show(ui, at(&self.open), Display::Flex, true);
    }

    pub fn name_facts(&self, ui: &mut Ui, facts: &str) {
        ui.set_text(at(&self.facts), facts);
    }

    pub fn offer_edit(&self, ui: &mut Ui, offered: bool) {
        show(ui, at(&self.edit), Display::Flex, offered);
    }

    pub fn complain(&self, ui: &mut Ui, why: Option<&str>) {
        self.note(ui, why);
        let colors = &self.kit.colors;
        let color = why.map_or(colors.muted, |_| colors.danger);
        ui.set_text_color(at(&self.foot), color);
    }

    pub fn edit(&mut self, ui: &mut Ui, name: &str, text: &str) {
        let body = at(&self.body);
        let line = match &self.shown {
            Shown::Lines { list, lines, .. } => edit::first_line(ui, body, list, lines),
            _ => 0,
        };
        self.clear(ui);
        let editor = edit::editor(&self.kit, &self.style, name, text);
        ui.append(body, edit::page(&editor));
        self.show_editing(ui, true);
        editor.focus(ui);
        edit::go_to_line(ui, &editor, line);
        self.shown = Shown::Editor(editor);
    }

    pub fn typed_text(&self) -> Option<String> {
        match &self.shown {
            Shown::Editor(editor) => Some(editor.text()),
            _ => None,
        }
    }

    pub fn stop_edit(&mut self, ui: &mut Ui) {
        self.clear(ui);
        self.show_editing(ui, false);
        ui.focus(at(&self.panel));
    }

    fn show_editing(&self, ui: &mut Ui, on: bool) {
        self.is_editing.set(on);
        for button in [&self.save, &self.stop] {
            show(ui, at(button), Display::Flex, on);
        }
        for button in [&self.source, &self.bytes, &self.edit, &self.open] {
            show(ui, at(button), Display::Flex, false);
        }
    }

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

    pub fn say(&mut self, ui: &mut Ui, words: &str) {
        self.clear(ui);
        let words = text(words).text_center().text_color(self.kit.colors.muted);
        ui.append(at(&self.body), middle().child(words));
    }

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
        symbol.show(ui, &self.kit, &Kind::Folder, None);
    }

    pub fn show(&mut self, ui: &mut Ui, name: &str, contents: Contents, size: u64) {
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
                    hole: None,
                };
                let whole = LengthPercentageAuto::Percent(1.);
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
            Contents::Paper { paragraphs, cut } => {
                let has_words = |paragraph: &Paragraph| match paragraph {
                    Paragraph::Title(_) => false,
                    Paragraph::Text(words) => !words.trim().is_empty(),
                };
                if !paragraphs.iter().any(has_words) {
                    return self.say(ui, tr!("There is no text in this document"));
                }
                let note = tr!("This is the beginning of the document");
                self.note(ui, cut.then_some(note));
                self.shown = Shown::Paper(Paper::new(ui, body, paragraphs));
            }
            Contents::Sheets(sheets) => {
                if sheets.iter().all(|sheet| sheet.rows.is_empty()) {
                    return self.say(ui, tr!("There is nothing in this document"));
                }
                let sheets = Sheets::new(ui, &self.kit, body, at(&self.top), sheets);
                self.shown = Shown::Sheets(Box::new(sheets));
                self.note_sheet(ui);
            }
            Contents::Pages(pages) => {
                self.shown = Shown::Pages(Box::new(PageViews::new(ui, body, pages)));
            }
            Contents::Sound(sound) => {
                let view = SoundView::new(ui, &self.kit, body, name, sound);
                self.shown = Shown::Sound(Box::new(view));
            }
            Contents::Film(film) => {
                self.shown = Shown::Film(show_film(ui, &self.kit, body, film));
            }
        }
        ui.scroll_to(body, offset);
    }

    fn end(&self, ui: &mut Ui, cut: Option<u64>, size: u64) {
        let words = cut.map(|cut| {
            let (cut, size) = (format::size(cut), format::size(size));
            tr!(
                "This is the beginning: the first {some} of {all}",
                some = cut,
                all = size,
            )
        });
        self.note(ui, words.as_deref());
    }

    fn note(&self, ui: &mut Ui, words: Option<&str>) {
        show(ui, at(&self.foot), Display::Block, words.is_some());
        if let Some(words) = words {
            ui.set_text(at(&self.foot), words);
        }
    }

    fn note_sheet(&self, ui: &mut Ui) {
        if let Shown::Sheets(sheets) = &self.shown {
            let note = tr!("Only the first rows and columns of this sheet are shown");
            self.note(ui, sheets.is_cut().then_some(note));
        }
    }

    pub fn act(&mut self, ui: &mut Ui, act: Act) -> bool {
        match (&mut self.shown, act) {
            (Shown::Sheets(sheets), Act::Sheet(index)) if index != sheets.chosen() => {
                sheets.choose(ui, &self.kit, index);
                self.note_sheet(ui);
            }
            (Shown::Sound(sound), Act::Play) => sound.play(ui),
            (Shown::Sound(sound), Act::Seek(to)) => sound.seek(ui, to),
            (Shown::Sound(sound), Act::Skip { forward }) => sound.skip(ui, forward),
            (Shown::Film(_), Act::Play) => return true,
            _ => {}
        }
        false
    }

    pub fn next_page(&mut self, ui: &Ui) -> Option<(usize, u32, Arc<dyn Pages>)> {
        let Shown::Pages(pages) = &mut self.shown else {
            return None;
        };
        let (page, width) = pages.next(ui)?;
        Some((page, width, pages.pages()))
    }

    pub fn page_drawn(&mut self, ui: &mut Ui, page: usize, width: u32, image: Option<Image>) {
        if let Shown::Pages(pages) = &mut self.shown {
            pages.took(ui, page, width, image);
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

    pub fn settle(&mut self, ui: &mut Ui, now: Instant) {
        let (kit, style) = (&self.kit, &self.style);
        let place = match &mut self.shown {
            Shown::Lines { list, lines, marks } => {
                list.update(ui, &mut |_, index| row(kit, style, &lines[index], *marks));
                None
            }
            Shown::Paper(paper) => {
                paper.settle(ui, kit);
                None
            }
            Shown::Sheets(sheets) => {
                sheets.settle(ui, kit);
                None
            }
            Shown::Sound(sound) => {
                sound.settle(ui, now);
                None
            }
            Shown::Pages(pages) => {
                pages.settle(ui, kit.colors.line);
                pages.place(ui)
            }
            _ => None,
        };
        if place.is_some() {
            self.note(ui, place.as_deref());
        }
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

fn facts_row(kit: &Kit, facts: &[(String, String)]) -> El {
    let fact = |(what, value): &(String, String)| {
        div()
            .flex_row()
            .gap(6.)
            .child(text(what.as_str()).text_color(kit.colors.dim))
            .child(text(value.as_str()).text_color(kit.colors.muted))
    };
    div()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(18.)
        .children(facts.iter().map(fact))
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

fn for_edit_key(key: &Key) -> Option<Message> {
    let edit = match key.name.to_lowercase().as_str() {
        _ if key.option || key.control || key.shift => return None,
        "s" if key.command => Edit::Save,
        "escape" if !key.command => Edit::Stop,
        _ => return None,
    };
    Some(Message::QuickEdit(edit))
}

fn closes(keys: &Keymap, key: &Key) -> Option<Message> {
    (keys.message(key) == Some(Message::QuickView)).then_some(Message::CloseQuickView)
}

fn for_key(key: &Key) -> Option<Message> {
    let name = key.name.as_str();
    if key.option || key.control {
        return None;
    }
    if key.shift {
        return match name {
            "left" if !key.command => Some(Message::Quick(Act::Skip { forward: false })),
            "right" if !key.command => Some(Message::Quick(Act::Skip { forward: true })),
            _ => None,
        };
    }
    if key.command {
        return match name {
            "o" | "down" => Some(Message::QuickOpen),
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
        "space" => Some(Message::Quick(Act::Play)),
        "tab" => Some(Message::QuickWay(Way::Bytes)),
        "r" => Some(Message::QuickWay(Way::Source)),
        "e" => Some(Message::QuickEdit(Edit::Begin)),
        _ => None,
    }
}
