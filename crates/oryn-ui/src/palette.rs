use std::path::Path;

use organza::style::{Display, LengthPercentageAuto};
use organza::{Color, El, NodeId, Overlay, PointerButton, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{field, typed};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, announce, announcer, at, line, show};
use crate::message::{Message, Step};

const ROW: f32 = 36.;
const ROWS: f32 = 11.;
const PAGE: usize = 10;
const OFTEN: usize = 5;
const FOLDERS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InPalette {
    Filter,
    Step(Step),
    Pick(Option<usize>),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub glyph: Glyph,
    pub name: String,
    pub english: &'static str,
    pub note: String,
    pub key: String,
    pub message: Message,
}

impl Entry {
    fn folder(path: &str) -> Entry {
        let name = Path::new(path).file_name();
        Entry {
            glyph: Glyph::Folder,
            name: name.map_or(path.into(), |name| name.to_string_lossy().into()),
            english: "",
            note: path.into(),
            key: String::new(),
            message: Message::Visit(path.into()),
        }
    }
}

pub(crate) enum Picked {
    Do(Message),
    Find(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Often {
    pub query: String,
    pub most: usize,
}

pub(crate) struct Palette {
    kit: Kit,
    pub node: NodeId,
    field: Slot,
    trouble: Slot,
    none: Slot,
    body: Slot,
    said: Slot,
    entries: Vec<Entry>,
    only_folders: bool,
    folders: Vec<String>,
    shown: Vec<Entry>,
    rows: Vec<NodeId>,
    current: usize,
    asked: Option<Often>,
    pub looks: Option<u32>,
}

impl Palette {
    const WIDTH: f32 = 600.;

    pub fn open(ui: &mut Ui, kit: &Kit, entries: Vec<Entry>, only_folders: bool) -> Palette {
        let [panel, input, trouble, none, body, said] = <[Slot; 6]>::default();
        let words = if only_folders {
            tr!("Type a part of its name, or a whole path")
        } else {
            tr!("Type a command, a folder or a path")
        };
        let pick = Message::InPalette(InPalette::Pick(None));
        let input_el = field(kit, words, "", &input)
            .placeholder(words)
            .h(40.)
            .py(10.)
            .on_change(kit.inbox.sends(Message::InPalette(InPalette::Filter)))
            .on_submit(kit.inbox.sends(pick));
        let (inbox, keys) = (kit.inbox.clone(), kit.keys.clone());
        let label = match only_folders {
            true => tr!("Folders that you use often"),
            false => tr!("All commands"),
        };
        let list = div()
            .slot(&body)
            .role(Role::List)
            .access_label(label)
            .flex_col();
        let el = kit
            .panel(label, 14.)
            .slot(&panel)
            .role(Role::Dialog)
            .w(Self::WIDTH)
            .style(|s| {
                s.max_size.width = LengthPercentageAuto::Percent(1.);
                s.max_size.height = LengthPercentageAuto::Percent(1.);
            })
            .flex_col()
            .overflow_hidden()
            .on_key(move |ui, _, key| {
                let step = match &key.name[..] {
                    _ if key.command || key.option || key.control => None,
                    "up" => Some(Step::Up),
                    "down" => Some(Step::Down),
                    "pageup" => Some(Step::PageUp),
                    "pagedown" => Some(Step::PageDown),
                    _ => None,
                };
                let again = matches!(keys.message(key), Some(Message::OpenPalette { .. }));
                let close = again.then_some(InPalette::Close);
                let message = step.map(InPalette::Step).or(close);
                message.inspect(|m| inbox.send(ui, Message::InPalette(*m)));
                message.is_some()
            })
            .child(div().flex_shrink_0().p(10.).child(input_el))
            .child(
                text("")
                    .slot(&trouble)
                    .flex_shrink_0()
                    .px(20.)
                    .pb(10.)
                    .text_color(kit.colors.danger)
                    .hidden(),
            )
            .child(
                line("")
                    .slot(&none)
                    .flex_shrink_0()
                    .px(20.)
                    .pb(16.)
                    .text_color(kit.colors.muted)
                    .hidden(),
            )
            .child(
                kit.widgets
                    .scroll_area(list.px(8.).pb(8.))
                    .max_h(ROWS * ROW)
                    .min_h_0(),
            )
            .child(announcer(&said));
        let (inbox, inner) = (kit.inbox.clone(), panel.clone());
        let veil = kit
            .veil(20.)
            .flex_col()
            .items_center()
            .on_press(move |ui, _, press| {
                let inside = ui.bounds(at(&inner));
                let beside = !inside.is_some_and(|panel| panel.contains(press.pos));
                if beside && press.button == PointerButton::Primary {
                    inbox.send(ui, Message::InPalette(InPalette::Close));
                }
                beside
            })
            .child(el);
        let close = Message::InPalette(InPalette::Close);
        let overlay = Overlay {
            modal: true,
            on_dismiss: Some(Box::new(kit.inbox.sends(close))),
            ..Default::default()
        };
        let node = ui.open_overlay(veil, overlay);
        ui.focus(at(&input));
        let mut palette = Palette {
            kit: kit.clone(),
            node,
            field: input,
            trouble,
            none,
            body,
            said,
            entries,
            only_folders,
            folders: Vec::new(),
            shown: Vec::new(),
            rows: Vec::new(),
            current: 0,
            asked: None,
            looks: None,
        };
        palette.show(ui);
        palette
    }

    pub fn filter(&mut self, ui: &mut Ui) {
        self.looks = None;
        self.tell(ui, "");
        self.show(ui);
    }

    pub fn next_often(&mut self, ui: &Ui) -> Option<Often> {
        if self.asked.is_some() {
            return None;
        }
        let query = self.query(ui);
        let most = match self.only_folders {
            _ if is_path(&query) => return None,
            true => FOLDERS,
            false if query.is_empty() => return None,
            false => OFTEN,
        };
        self.asked = Some(Often { query, most });
        self.asked.clone()
    }

    pub fn show_often(&mut self, ui: &mut Ui, folders: Vec<String>) {
        let late = self.asked.take().map(|often| often.query) != Some(self.query(ui));
        if !late && self.folders != folders {
            self.folders = folders;
            let current = self.current;
            self.show(ui);
            self.select(ui, current);
        }
    }

    fn query(&self, ui: &Ui) -> String {
        typed(ui, &self.field).trim().into()
    }

    fn show(&mut self, ui: &mut Ui) {
        let query = self.query(ui);
        self.shown = if is_path(&query) {
            vec![Entry {
                name: tr!("Go to {path}", path = query),
                note: String::new(),
                ..Entry::folder(&query)
            }]
        } else {
            let folders = self.folders.iter().map(|path| Entry::folder(path));
            let folders = found(&query, folders.collect());
            let mut shown = if self.only_folders {
                Vec::new()
            } else {
                found(&query, self.entries.clone())
            };
            if self.only_folders || !query.is_empty() {
                shown.extend(folders);
            }
            shown
        };
        let list = at(&self.body);
        ui.clear_children(list);
        let rows = self.shown.iter().enumerate();
        let rows = rows.filter_map(|(at, entry)| ui.append(list, row(&self.kit, at, entry)));
        self.rows = rows.collect();
        let empty = self.shown.is_empty();
        ui.set_text(
            at(&self.none),
            match self.only_folders {
                true if query.is_empty() => tr!("Folders that you open are listed here"),
                _ => tr!("Nothing is found"),
            },
        );
        show(ui, at(&self.none), Display::Block, empty);
        self.current = 0;
        self.select(ui, 0);
        if empty {
            announce(ui, &self.said, tr!("Nothing is found"));
        }
    }

    pub fn step(&mut self, ui: &mut Ui, step: Step) {
        let (at, most) = (self.current, self.rows.len());
        if most == 0 {
            return;
        }
        self.select(
            ui,
            match step {
                Step::Up => at.checked_sub(1).unwrap_or(most - 1),
                Step::Down => (at + 1) % most,
                Step::PageUp => at.saturating_sub(PAGE),
                Step::PageDown => at + PAGE,
                _ => at,
            },
        );
    }

    fn select(&mut self, ui: &mut Ui, to: usize) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let to = to.min(last);
        for (index, on) in [(self.current, false), (to, true)] {
            let Some(&row) = self.rows.get(index) else {
                continue;
            };
            let color = if on {
                self.kit.colors.selected
            } else {
                Color::TRANSPARENT
            };
            ui.set_access(row, |a| a.selected = on);
            ui.set_bg(row, color);
        }
        self.current = to;
        ui.reveal(self.rows[to]);
        let Entry { name, key, .. } = &self.shown[to];
        let words = if key.is_empty() {
            name.clone()
        } else {
            format!("{name}, {key}")
        };
        announce(ui, &self.said, &words);
    }

    pub fn pick(&self, ui: &Ui, index: Option<usize>) -> Option<Picked> {
        let query = self.query(ui);
        if is_path(&query) {
            return self.looks.is_none().then_some(Picked::Find(query));
        }
        let entry = self.shown.get(index.unwrap_or(self.current))?;
        Some(Picked::Do(entry.message.clone()))
    }

    pub fn tell(&self, ui: &mut Ui, why: &str) {
        ui.set_text(at(&self.trouble), why);
        show(ui, at(&self.trouble), Display::Block, !why.is_empty());
        if !why.is_empty() {
            announce(ui, &self.said, why);
        }
    }
}

fn row(kit: &Kit, index: usize, entry: &Entry) -> El {
    let help = match &entry.key[..] {
        "" => &entry.note,
        key => key,
    };
    kit.control(
        &entry.name,
        Message::InPalette(InPalette::Pick(Some(index))),
    )
    .role(Role::ListItem)
    .access_help(help)
    .tab_index(-1)
    .h(ROW)
    .w_full()
    .px(10.)
    .gap(12.)
    .child(kit.icon(entry.glyph, 17.).text_color(kit.colors.muted))
    .child(line(&entry.name[..]).flex_shrink_0().style(|s| {
        s.max_size.width = LengthPercentageAuto::Percent(0.75);
    }))
    .child(
        text(&entry.note)
            .truncate_middle()
            .flex_1()
            .min_w_0()
            .text_size(SMALL)
            .text_color(kit.colors.dim),
    )
    .child(
        text(&entry.key)
            .whitespace_nowrap()
            .flex_shrink_0()
            .text_color(kit.colors.dim),
    )
}

fn is_path(query: &str) -> bool {
    query.starts_with(['/', '~']) || Path::new(query).is_absolute()
}

fn found(query: &str, entries: Vec<Entry>) -> Vec<Entry> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let ranked = entries.into_iter().filter_map(|entry| {
        let texts = [&entry.name[..], entry.english, &entry.note].map(str::to_lowercase);
        Some((rank(&words, &texts)?, entry))
    });
    let mut ranked: Vec<((u32, u32), Entry)> = ranked.collect();
    if ranked.iter().any(|((worst, _), _)| *worst < SCATTERED) {
        ranked.retain(|((worst, _), _)| *worst < SCATTERED);
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

const SCATTERED: u32 = 3;

fn rank(words: &[&str], texts: &[String; 3]) -> Option<(u32, u32)> {
    let ranks = words.iter().map(|word| {
        let ranks = texts.iter().filter_map(|text| rank_in(text, word));
        ranks.min()
    });
    let ranks = ranks.collect::<Option<Vec<u32>>>()?;
    let worst = ranks.iter().copied().max().unwrap_or_default();
    Some((worst, ranks.iter().sum()))
}

fn rank_in(text: &str, word: &str) -> Option<u32> {
    if text.starts_with(word) {
        return Some(0);
    }
    let mut places = text.match_indices(word).map(|(at, _)| at).peekable();
    if places.peek().is_some() {
        let starts = |at: usize| !text[..at].ends_with(char::is_alphanumeric);
        return Some(if places.any(starts) { 1 } else { 2 });
    }
    let mut letters = text.chars();
    let scattered = word.chars().all(|wanted| letters.any(|own| own == wanted));
    scattered.then_some(SCATTERED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(query: &str, names: &[&str]) -> Vec<String> {
        let entries = names.iter().map(|name| Entry {
            name: name.to_string(),
            ..Entry::folder("")
        });
        let found = found(query, entries.collect());
        found.into_iter().map(|entry| entry.name).collect()
    }

    #[test]
    fn the_best_match_comes_first_and_the_order_stays_among_equals() {
        let all = ["Undo", "Open", "Go up now", "Up", "Copy to", "Cut paper"];
        assert_eq!(names("", &all), all);
        assert_eq!(names("up", &all), ["Up", "Go up now"]);
        assert_eq!(
            names("p", &all),
            ["Cut paper", "Open", "Go up now", "Up", "Copy to"]
        );
        assert_eq!(names("NOW  up", &all), ["Go up now"], "in any order");
        assert_eq!(
            names("cpt", &all),
            ["Copy to"],
            "only when nothing is nearer"
        );
        assert_eq!(names("xyz", &all), [""; 0]);
    }

    #[test]
    fn a_command_is_found_by_its_english_name_too() {
        let entry = Entry {
            name: "Свойства".into(),
            english: "Properties",
            ..Entry::folder("")
        };
        for query in ["свой", "prop", "СВОЙ"] {
            assert_eq!(found(query, vec![entry.clone()]).len(), 1, "{query}");
        }
    }

    #[test]
    fn a_path_is_told_from_a_word() {
        assert!(["/", "~", "~/Down"].into_iter().all(is_path));
        assert!(!["", "down", "a/b", "."].into_iter().any(is_path));
        assert_eq!(is_path(r"C:\Work"), cfg!(windows));
    }
}
