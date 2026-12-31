use std::path::{Path, PathBuf};

use organza::style::Display;
use organza::{Color, El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, button, field, labelled, title, typed};
use crate::format;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, Tick, Ticked, at, enable, line, show};
use crate::message::Message;
use crate::symbol::{Frame, Symbol};
use crate::utility::{
    Finding, Job, Press, Print, Rewrite, Row, Rule, Spot, Spotted, Then, Utility, percent,
};
use crate::work::{Selected, Work};

const WIDTH: f32 = 820.;
const ROW: f32 = 46.;
const ROWS: f32 = 9. * ROW;
const BEFORE: usize = 48;
const PART: usize = 64;
const SYMBOL: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 3.,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Asks,
    Looks,
    Found,
}

struct File {
    path: PathBuf,
    print: Print,
    spots: Vec<Spot>,
    ticked: Vec<bool>,
    refused: Option<String>,
}

impl File {
    fn new(found: Spotted) -> File {
        let (print, spots, refused) = match found.spots {
            Ok((print, spots)) => (print, spots, None),
            Err(why) => (Print::default(), Vec::new(), Some(why)),
        };
        File {
            path: found.path,
            print,
            ticked: vec![true; spots.len()],
            spots,
            refused,
        }
    }

    fn count(&self) -> usize {
        self.ticked.iter().filter(|on| **on).count()
    }

    fn state(&self) -> Ticked {
        match self.count() {
            0 => Ticked::No,
            count if count == self.spots.len() => Ticked::Yes,
            _ => Ticked::Partly,
        }
    }

    fn rewrite(&self) -> Option<Rewrite> {
        let spots = self.spots.iter().zip(&self.ticked);
        let swaps = spots.filter(|(_, on)| **on);
        let swaps: Vec<_> = swaps.map(|(spot, _)| spot.swap.clone()).collect();
        (!swaps.is_empty()).then(|| Rewrite {
            path: self.path.clone(),
            print: self.print,
            swaps,
        })
    }
}

#[derive(Clone, Copy)]
enum Line {
    File(u32),
    Spot(u32, u32),
}

#[derive(Default)]
struct Parts {
    before: Slot,
    changed: Slot,
    after: Slot,
}

struct Cells {
    index: Row,
    file: Slot,
    file_tick: Tick,
    square: Slot,
    symbol: Symbol,
    name: Slot,
    facts: Slot,
    spot: Slot,
    spot_tick: Tick,
    number: Slot,
    old: Parts,
    new: Parts,
}

pub(crate) struct ReplaceDialog {
    kit: Kit,
    node: NodeId,
    folder: PathBuf,
    hidden: bool,
    case: bool,
    regex: bool,
    phase: Phase,
    looked: Rule,
    more: bool,
    files: Vec<File>,
    lines: Vec<Line>,
    find: Slot,
    replace: Slot,
    names: Slot,
    case_tick: Tick,
    regex_tick: Tick,
    look: Slot,
    summary: Slot,
    view: Slot,
    rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl ReplaceDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        (label, folder): (&str, PathBuf),
        hidden: bool,
    ) -> ReplaceDialog {
        let [find, replace, names, look, summary, view, body] = <[Slot; 7]>::default();
        let (case_tick, regex_tick, bar) = (Tick::default(), Tick::default(), Bar::default());
        let words = tr!("Replace text in {folder}", folder = label);
        let send = |press| Message::InUtility(press);
        let input = |label: &str, slot: &Slot, hint: &str| {
            let input = field(kit, label, "", slot).placeholder(hint);
            labelled(kit, label, input).flex_1().min_w_0()
        };
        let row = || div().flex_row().gap(14.);
        let all = tr!("All files, or *.txt *.md");
        let head = div()
            .flex_shrink_0()
            .flex_col()
            .gap(12.)
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(&words))
            .child(
                row()
                    .child(input(tr!("Text to look for"), &find, ""))
                    .child(input(tr!("Replace with"), &replace, "")),
            )
            .child(
                row()
                    .items_end()
                    .child(input(tr!("Names of the files"), &names, all))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex_row()
                            .items_center()
                            .h(34.)
                            .gap(10.)
                            .child(case_tick.el(kit, tr!("Match case"), send(Press::Case)))
                            .child(regex_tick.el(
                                kit,
                                tr!("Regular expression"),
                                send(Press::Regex),
                            ))
                            .child(
                                button(kit, tr!("Search", context = "button"), send(Press::Look))
                                    .slot(&look),
                            ),
                    ),
            )
            .child(
                text("")
                    .slot(&summary)
                    .role(Role::Status)
                    .text_color(kit.colors.muted),
            );
        let list = kit.widgets.scroll_area(div().slot(&body).relative());
        let list = list.slot(&view).h(ROWS).min_h_0().hidden();
        let content = div().flex_col().child(head).child(list);
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        ui.focus(at(&find));
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(12., 0., 0.));
        let mut dialog = ReplaceDialog {
            kit: kit.clone(),
            node,
            folder,
            hidden,
            case: false,
            regex: false,
            phase: Phase::Asks,
            looked: Rule::default(),
            more: false,
            files: Vec::new(),
            lines: Vec::new(),
            find,
            replace,
            names,
            case_tick,
            regex_tick,
            look,
            summary,
            view,
            rows,
            bar,
        };
        dialog.fill(ui, "");
        dialog
    }

    fn rule(&self, ui: &Ui) -> Rule {
        Rule {
            find: typed(ui, &self.find),
            replace: typed(ui, &self.replace),
            names: typed(ui, &self.names),
            case_sensitive: self.case,
            regex: self.regex,
        }
    }

    fn look(&mut self, ui: &mut Ui) -> Then {
        let rule = self.rule(ui);
        if rule.find.is_empty() {
            return Then::Stay;
        }
        self.forget(ui);
        self.phase = Phase::Looks;
        self.looked = rule.clone();
        ui.set_text(at(&self.summary), tr!("Looking"));
        self.fill(ui, "");
        Then::Run(Job::FindText {
            folder: self.folder.clone(),
            hidden: self.hidden,
            rule,
        })
    }

    fn forget(&mut self, ui: &mut Ui) {
        self.phase = Phase::Asks;
        (self.files, self.lines, self.more) = (Vec::new(), Vec::new(), false);
        ui.set_text(at(&self.summary), "");
    }

    fn retype(&mut self, ui: &mut Ui) -> Then {
        if self.phase != Phase::Asks && self.rule(ui) != self.looked {
            self.forget(ui);
            self.fill(ui, "");
            return Then::Halt;
        }
        self.fill(ui, "");
        Then::Stay
    }

    fn confirm(&mut self, ui: &mut Ui) -> Then {
        let in_field = ui.focused_input().is_some();
        match self.phase {
            Phase::Asks if in_field => self.look(ui),
            Phase::Found if in_field => {
                if self.count() > 0 {
                    self.bar.focus(ui);
                }
                Then::Stay
            }
            Phase::Found => {
                let all: Vec<_> = self.files.iter().filter_map(File::rewrite).collect();
                match all.is_empty() {
                    true => Then::Stay,
                    false => Then::Close(Some(Work::Rewrite(all))),
                }
            }
            _ => Then::Stay,
        }
    }

    fn take(&mut self, files: Vec<Spotted>, more: bool) {
        self.more = more;
        self.files = files.into_iter().map(File::new).collect();
        let files = self.files.iter().zip(0..);
        let lines = files.flat_map(|(file, i)| {
            let spots = (0..file.spots.len() as u32).map(move |spot| Line::Spot(i, spot));
            std::iter::once(Line::File(i)).chain(spots)
        });
        self.lines = lines.collect();
    }

    fn end(&mut self, ui: &mut Ui, left_out: usize) {
        self.phase = Phase::Found;
        let places = self.files.iter().map(|file| file.spots.len()).sum();
        let files = tr!(
            "{count} file",
            "{count} files",
            count = self.files.iter().filter(|f| f.refused.is_none()).count(),
        );
        let mut words = match self.files.len() {
            0 => tr!("This text is in none of the files").into(),
            _ => tr!(
                "{count} place, {files}",
                "{count} places, {files}",
                count = places,
                files = files,
            ),
        };
        if self.more {
            words += ". ";
            words += tr!("There are more. Replace these, then search again");
        }
        if left_out > 0 {
            words = tr!(
                "{found}. {count} item could not be read",
                "{found}. {count} items could not be read",
                count = left_out,
                found = words,
            );
        }
        ui.set_text(at(&self.summary), &words);
        self.fill(ui, "");
    }

    fn count(&self) -> usize {
        self.files.iter().map(File::count).sum()
    }

    fn fill(&mut self, ui: &mut Ui, trouble: &str) {
        let kit = &self.kit;
        self.rows.set_count(self.lines.len());
        show(ui, at(&self.view), Display::Flex, !self.lines.is_empty());
        self.case_tick.show(ui, kit, ticked(self.case));
        self.regex_tick.show(ui, kit, ticked(self.regex));
        let asks = self.phase == Phase::Asks && !typed(ui, &self.find).is_empty();
        enable(ui, at(&self.look), asks);
        let (found, count) = (self.phase == Phase::Found, self.count());
        let words = match count {
            0 => tr!("Replace").into(),
            _ => tr!(
                "Replace {count} place",
                "Replace {count} places",
                count = count,
            ),
        };
        let note = match (found, count) {
            _ if !trouble.is_empty() => trouble.into(),
            (true, 0) if self.files.iter().any(|file| !file.spots.is_empty()) => {
                tr!("Tick what should be replaced").into()
            }
            (true, 1..) => {
                let files = self.files.iter().filter(|file| file.count() > 0).count();
                tr!("In {count} file", "In {count} files", count = files)
            }
            _ => String::new(),
        };
        let bad = !trouble.is_empty();
        self.bar
            .show(ui, kit, &words, found && count > 0, &note, bad);
    }

    fn tick(&mut self, row: &Row) {
        match self.lines.get(row.get()) {
            Some(&Line::File(file)) => {
                let file = &mut self.files[file as usize];
                let on = file.state() != Ticked::Yes;
                file.ticked.fill(on);
            }
            Some(&Line::Spot(file, spot)) => {
                let on = &mut self.files[file as usize].ticked[spot as usize];
                *on = !*on;
            }
            None => {}
        }
    }

    fn open_file(&self, row: &Row) -> Then {
        let Some(&(Line::File(file) | Line::Spot(file, _))) = self.lines.get(row.get()) else {
            return Then::Stay;
        };
        let path = &self.files[file as usize].path;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let folder = path.parent().unwrap_or(Path::new(""));
        Then::Ask(Work::Open(Selected {
            folder: folder.to_string_lossy().into(),
            names: vec![name.into()],
        }))
    }
}

impl Utility for ReplaceDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        if self.phase != Phase::Looks {
            return;
        }
        match finding {
            Finding::Seen(count) => {
                let words = tr!(
                    "Looking at {count} file",
                    "Looking at {count} files",
                    count = count,
                );
                ui.set_text(at(&self.summary), &words);
            }
            Finding::Read { done, whole } => {
                let words = tr!("Reading, {percent}%", percent = percent(done, whole));
                ui.set_text(at(&self.summary), &words);
            }
            Finding::Spotted { files, more } => self.take(files, more),
            Finding::Done { left_out } => self.end(ui, left_out),
            Finding::Failed(why) => {
                self.forget(ui);
                self.fill(ui, &why);
            }
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Case => {
                self.case = !self.case;
                return self.retype(ui);
            }
            Press::Regex => {
                self.regex = !self.regex;
                return self.retype(ui);
            }
            Press::Retype => return self.retype(ui),
            Press::Look if self.phase == Phase::Asks => return self.look(ui),
            Press::Confirm => return self.confirm(ui),
            Press::Open(row) => return self.open_file(&row),
            Press::Tick(row) => self.tick(&row),
            _ => {}
        }
        self.fill(ui, "");
        Then::Stay
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, files, lines, folder) = (&self.kit, &self.files, &self.lines, &self.folder);
        self.rows.update(ui, &mut |_| cells(kit), &mut |ui, cell| {
            let Some(&line) = lines.get(cell.index) else {
                return;
            };
            let row = &cell.state;
            row.index.set(cell.index);
            let is_file = matches!(line, Line::File(_));
            show(ui, at(&row.file), Display::Flex, is_file);
            show(ui, at(&row.spot), Display::Flex, !is_file);
            let label = match line {
                Line::File(file) => row.show_file(ui, kit, &files[file as usize], folder),
                Line::Spot(file, spot) => {
                    let (file, spot) = (&files[file as usize], spot as usize);
                    row.show_spot(ui, kit, &file.spots[spot], file.ticked[spot])
                }
            };
            ui.set_access(cell.node, |a| a.label = Some(label));
        });
    }
}

impl Cells {
    fn show_file(&self, ui: &mut Ui, kit: &Kit, file: &File, folder: &Path) -> String {
        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
        self.symbol.show(ui, kit, &kind(&name, false), None);
        ui.set_text(at(&self.name), &name);
        let what = match &file.refused {
            Some(why) => why.clone(),
            None => tr!("{count} place", "{count} places", count = file.spots.len()),
        };
        let below = file.path.strip_prefix(folder).ok().and_then(Path::parent);
        let below = below.filter(|below| *below != Path::new(""));
        let facts = match below {
            Some(below) => format!("{} · {what}", below.to_string_lossy()),
            None => what,
        };
        ui.set_text(at(&self.facts), &facts);
        let color = match file.refused {
            Some(_) => kit.colors.danger,
            None => kit.colors.dim,
        };
        ui.set_text_color(at(&self.facts), color);
        show(ui, at(&self.square), Display::Flex, file.refused.is_none());
        self.file_tick.label(ui, &name);
        let state = file.state();
        self.file_tick.show(ui, kit, state);
        if state == Ticked::Partly {
            self.file_tick.help(ui, tr!("Only some of its places"));
        }
        format!("{name}. {facts}")
    }

    fn show_spot(&self, ui: &mut Ui, kit: &Kit, spot: &Spot, on: bool) -> String {
        ui.set_text(at(&self.number), &format::number(spot.line));
        let before = last(&spot.before, BEFORE);
        let (old, new) = (first(&spot.old, PART), first(&spot.swap.text, PART));
        let after = shown(&spot.after);
        for (parts, changed) in [(&self.old, &old), (&self.new, &new)] {
            ui.set_text(at(&parts.before), &before);
            ui.set_text(at(&parts.changed), changed);
            ui.set_text(at(&parts.after), &after);
        }
        let label = tr!(
            "Line {line}: {old} becomes {new}",
            line = spot.line,
            old = format!("{before}{old}{after}"),
            new = format!("{before}{new}{after}"),
        );
        self.spot_tick.label(ui, &label);
        self.spot_tick.show(ui, kit, ticked(on));
        label
    }
}

fn ticked(on: bool) -> Ticked {
    if on { Ticked::Yes } else { Ticked::No }
}

fn shown(text: &str) -> String {
    let letter = |letter| match letter {
        '\n' => Some('↵'),
        '\r' => None,
        ' ' | '\t' => Some('\u{a0}'),
        letter if letter.is_control() => Some('\u{fffd}'),
        letter => Some(letter),
    };
    text.chars().filter_map(letter).collect()
}

fn first(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => shown(&text[..end]) + "…",
        None => shown(text),
    }
}

fn last(text: &str, most: usize) -> String {
    let text = text.trim_start();
    match text.char_indices().nth_back(most) {
        Some((start, letter)) => format!("…{}", shown(&text[start + letter.len_utf8()..])),
        None => shown(text),
    }
}

fn cells(kit: &Kit) -> (El, Cells) {
    let cells = Cells {
        index: Row::default(),
        file: Slot::default(),
        file_tick: Tick::default(),
        square: Slot::default(),
        symbol: Symbol::default(),
        name: Slot::default(),
        facts: Slot::default(),
        spot: Slot::default(),
        spot_tick: Tick::default(),
        number: Slot::default(),
        old: Parts::default(),
        new: Parts::default(),
    };
    let tick = || Message::InUtility(Press::Tick(cells.index.clone()));
    let open = Message::InUtility(Press::Open(cells.index.clone()));
    let whole = |slot: &Slot| {
        div()
            .slot(slot)
            .flex_1()
            .min_w_0()
            .flex_row()
            .items_center()
            .gap(12.)
    };
    let file = whole(&cells.file)
        .child(
            div().w(24.).flex_shrink_0().child(
                div()
                    .slot(&cells.square)
                    .child(cells.file_tick.el(kit, "", tick())),
            ),
        )
        .child(cells.symbol.el(kit, SYMBOL))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .child(line("").slot(&cells.name))
                .child(line("").slot(&cells.facts).text_size(SMALL)),
        )
        .child(kit.text_button(tr!("Open"), "", open));
    let part = |parts: &Parts, color: Color| {
        div()
            .flex_row()
            .min_w_0()
            .text_size(SMALL)
            .child(text("").slot(&parts.before).whitespace_nowrap())
            .child(
                text("")
                    .slot(&parts.changed)
                    .whitespace_nowrap()
                    .rounded(3.)
                    .text_color(color)
                    .bg(color.opacity(0.14)),
            )
            .child(line("").slot(&parts.after).flex_1())
    };
    let spot = whole(&cells.spot)
        .pl(36.)
        .child(cells.spot_tick.el(kit, "", tick()).flex_shrink_0())
        .child(
            text("")
                .slot(&cells.number)
                .w(44.)
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(SMALL)
                .text_color(kit.colors.dim),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .gap(2.)
                .text_color(kit.colors.muted)
                .child(part(&cells.old, kit.colors.danger))
                .child(part(&cells.new, kit.colors.good)),
        );
    let el = div()
        .flex_row()
        .items_center()
        .px(10.)
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(file)
        .child(spot);
    (el, cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_and_odd_parts_are_made_short_and_plain() {
        assert_eq!(first("a\r\n\tb\u{1}", 9), "a↵\u{a0}b\u{fffd}");
        assert_eq!(first("привет", 3), "при…");
        assert_eq!(first("при", 3), "при");
        assert_eq!(last("  привет", 3), "…вет");
        assert_eq!(last("  при", 3), "при");
    }
}
