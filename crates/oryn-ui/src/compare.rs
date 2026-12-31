use std::path::{Path, PathBuf};

use organza::style::Display;
use organza::{El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use organza_files::local_time;
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::folder::Place;
use crate::format;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, Segments, Tick, Ticked, at, line, show};
use crate::message::Message;
use crate::symbol::{Frame, Symbol};
use crate::system::trash;
use crate::utility::{
    Bring, Couple, Finding, Half, Job, Match, Press, Row, Seen, Shape, Then, Utility, Way, percent,
};
use crate::work::Work;

const WIDTH: f32 = 820.;
const ROW: f32 = 46.;
const ROWS: f32 = 9. * ROW;
const SYMBOL: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 3.,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    ToRight,
    ToLeft,
    Throw,
}

fn act(is: Match, way: Option<Way>, mirror: bool) -> Option<(Act, bool)> {
    match (way?, is) {
        (_, Match::Same) | (Way::Both, Match::Differs) => None,
        (Way::Right | Way::Both, Match::LeftOnly | Match::LeftNewer) => Some((Act::ToRight, true)),
        (Way::Left | Way::Both, Match::RightOnly | Match::RightNewer) => Some((Act::ToLeft, true)),
        (Way::Right, Match::RightNewer | Match::Differs) => Some((Act::ToRight, mirror)),
        (Way::Left, Match::LeftNewer | Match::Differs) => Some((Act::ToLeft, mirror)),
        (Way::Right, Match::RightOnly) | (Way::Left, Match::LeftOnly) => {
            mirror.then_some((Act::Throw, true))
        }
    }
}

#[derive(Default)]
struct Counts {
    new: usize,
    replaced: usize,
    thrown: usize,
}

impl Counts {
    fn whole(&self) -> usize {
        self.new + self.replaced + self.thrown
    }

    fn words(&self) -> String {
        let parts = [
            (self.new, tr!("{count} new", count = self.new)),
            (
                self.replaced,
                tr!("{count} replaced", count = self.replaced),
            ),
            (
                self.thrown,
                tr!(
                    "{count} to the {trash}",
                    count = self.thrown,
                    trash = trash()
                ),
            ),
        ];
        let parts = parts.into_iter().filter(|(count, _)| *count > 0);
        let parts: Vec<_> = parts.map(|(_, words)| words).collect();
        parts.join(", ")
    }
}

struct Item {
    couple: Couple,
    ticked: bool,
}

struct Cells {
    index: Row,
    tick: Tick,
    square: Slot,
    symbol: Symbol,
    name: Slot,
    facts: Slot,
    state: Slot,
    act: Slot,
    compare: Slot,
}

pub(crate) struct CompareDialog {
    kit: Kit,
    node: NodeId,
    folders: [PathBuf; 2],
    now: i64,
    contents: bool,
    same: bool,
    way: Option<Way>,
    mirror: bool,
    ended: bool,
    trouble: String,
    items: Vec<Item>,
    lines: Vec<u32>,
    summary: Slot,
    options: Slot,
    mirrors: Slot,
    by: Segments,
    ways: Segments,
    same_tick: Tick,
    mirror_tick: Tick,
    rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl CompareDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, folders: [PathBuf; 2], now: i64) -> (CompareDialog, Job) {
        let [summary, options, mirrors, body] = <[Slot; 4]>::default();
        let (by, ways, bar) = (Segments::new(2), Segments::new(3), Bar::default());
        let (same_tick, mirror_tick) = (Tick::default(), Tick::default());
        let words = tr!("Compare folders");
        let send = |press| Message::InUtility(press);
        let place = |side: &str, folder: &Path| {
            div()
                .flex_row()
                .gap(8.)
                .child(
                    line(side)
                        .w(56.)
                        .flex_shrink_0()
                        .text_color(kit.colors.muted),
                )
                .child(line(folder.to_string_lossy()).flex_1())
        };
        let row = || div().flex_row().items_center().gap(14.).pt(8.);
        let choices = div()
            .slot(&options)
            .flex_col()
            .child(
                row()
                    .child(ways.el(
                        kit,
                        tr!("Copy"),
                        [Way::Right, Way::Left, Way::Both].map(|way| send(Press::Go(way))),
                    ))
                    .child(div().slot(&mirrors).min_w_0().child(mirror_tick.el(
                        kit,
                        "",
                        send(Press::Mirror),
                    ))),
            )
            .hidden();
        let head = div()
            .flex_shrink_0()
            .flex_col()
            .gap(4.)
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(words))
            .child(place(tr!("Left"), &folders[0]))
            .child(place(tr!("Right"), &folders[1]))
            .child(
                row()
                    .child(by.el(
                        kit,
                        tr!("Compare by"),
                        [false, true].map(|contents| send(Press::Contents(contents))),
                    ))
                    .child(same_tick.el(kit, tr!("Show the same files"), send(Press::Same))),
            )
            .child(choices)
            .child(
                text("")
                    .slot(&summary)
                    .role(Role::Status)
                    .pt(8.)
                    .text_color(kit.colors.muted),
            );
        let list = kit.widgets.scroll_area(div().slot(&body).relative());
        let content = div().flex_col().child(head).child(list.h(ROWS).min_h_0());
        let node = dialog::open(ui, kit, words, (WIDTH, None), content, &bar);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(12., 0., 0.));
        let mut dialog = CompareDialog {
            kit: kit.clone(),
            node,
            folders,
            now,
            contents: false,
            same: false,
            way: None,
            mirror: false,
            ended: false,
            trouble: String::new(),
            items: Vec::new(),
            lines: Vec::new(),
            summary,
            options,
            mirrors,
            by,
            ways,
            same_tick,
            mirror_tick,
            rows,
            bar,
        };
        let job = dialog.begin(ui, false);
        (dialog, job)
    }

    fn begin(&mut self, ui: &mut Ui, contents: bool) -> Job {
        (self.contents, self.ended) = (contents, false);
        (self.items, self.trouble) = (Vec::new(), String::new());
        ui.set_text(at(&self.summary), tr!("Looking"));
        self.arrange();
        self.fill(ui);
        Job::CompareFolders {
            folders: self.folders.clone(),
            contents,
        }
    }

    fn differences(&self) -> usize {
        let items = self.items.iter();
        items.filter(|item| item.couple.is != Match::Same).count()
    }

    fn end(&mut self, ui: &mut Ui, left_out: usize) {
        self.ended = true;
        let differ = self.differences();
        let same = self.items.len() - differ;
        let found = match differ {
            0 => tr!("The folders are the same").into(),
            _ => tr!(
                "{count} difference, {same} the same",
                "{count} differences, {same} the same",
                count = differ,
                same = format::number(same),
            ),
        };
        let words = match left_out {
            0 => found,
            _ => tr!(
                "{found}. {count} item could not be read",
                "{found}. {count} items could not be read",
                count = left_out,
                found = found,
            ),
        };
        ui.set_text(at(&self.summary), &words);
        self.fill(ui);
        self.bar.focus(ui);
    }

    fn arrange(&mut self) {
        let items = self.items.iter().zip(0..);
        let items = items.filter(|(item, _)| self.same || item.couple.is != Match::Same);
        self.lines = items.map(|(_, i)| i).collect();
    }

    fn act(&self, item: &Item) -> Option<Act> {
        Some(act(item.couple.is, self.way, self.mirror)?.0)
    }

    fn go(&mut self, way: Way) {
        self.way = Some(way);
        self.mirror &= way != Way::Both;
        self.tick_all();
    }

    fn tick_all(&mut self) {
        for item in &mut self.items {
            item.ticked = act(item.couple.is, self.way, self.mirror).is_some_and(|(_, on)| on);
        }
    }

    fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for item in self.items.iter().filter(|item| item.ticked) {
            let both = item.couple.left.is_some() && item.couple.right.is_some();
            match self.act(item) {
                Some(Act::Throw) => counts.thrown += 1,
                Some(_) if both => counts.replaced += 1,
                Some(_) => counts.new += 1,
                None => {}
            }
        }
        counts
    }

    fn fill(&mut self, ui: &mut Ui) {
        let kit = &self.kit;
        self.rows.set_count(self.lines.len());
        let by = [
            (tr!("Size and date").into(), !self.contents),
            (tr!("Contents").into(), self.contents),
        ];
        self.by.show(ui, kit, by);
        let words = |way| match way {
            Way::Right => tr!("To the right"),
            Way::Left => tr!("To the left"),
            Way::Both => tr!("Both ways"),
        };
        let ways = [Way::Right, Way::Left, Way::Both];
        let ways = ways.map(|way| (words(way).into(), self.way == Some(way)));
        self.ways.show(ui, kit, ways);
        self.same_tick.show(ui, kit, ticked(self.same));
        self.mirror_tick.show(ui, kit, ticked(self.mirror));
        let mirror = match self.way {
            Some(Way::Right) => tr!(
                "Make it like the left, extra files go to the {trash}",
                trash = trash()
            ),
            Some(Way::Left) => tr!(
                "Make it like the right, extra files go to the {trash}",
                trash = trash()
            ),
            _ => String::new(),
        };
        show(ui, at(&self.mirrors), Display::Flex, !mirror.is_empty());
        self.mirror_tick.name(ui, &mirror);
        let some = self.ended && self.differences() > 0;
        show(ui, at(&self.options), Display::Flex, some);
        self.bar.offer_cancel(ui, some || !self.ended);
        if self.ended && !some {
            let bad = !self.trouble.is_empty();
            let words = &self.trouble;
            return self.bar.show(ui, kit, tr!("Close"), true, words, bad);
        }
        let counts = self.counts();
        let note = match (self.way, counts.whole()) {
            _ if !self.ended => String::new(),
            (None, _) => tr!("Choose where the files go").into(),
            (_, 0) => tr!("Tick what should go there").into(),
            _ => counts.words(),
        };
        let words = match counts.whole() {
            0 => tr!("Sync").into(),
            count => tr!("Sync {count} item", "Sync {count} items", count = count),
        };
        let works = self.ended && counts.whole() > 0;
        self.bar.show(ui, kit, &words, works, &note, false);
    }

    fn item(&self, row: &Row) -> Option<usize> {
        self.lines.get(row.get()).map(|&index| index as usize)
    }

    fn bring(&self, item: &Item) -> Option<Bring> {
        let act = self.act(item)?;
        let couple = &item.couple;
        let [left, right] = &self.folders;
        let whole = |folder: &Path, half: &Half| Half {
            path: folder.join(&half.path),
            seen: half.seen,
        };
        let go = |(from, half): (&Path, &Option<Half>), (to, there): (&Path, &Option<Half>)| {
            let half = half.as_ref()?;
            let there_path = there.as_ref().map(|there| &there.path);
            let place = there_path.or(couple.beside.as_ref()).unwrap_or(&half.path);
            Some(Bring {
                from: Some(whole(from, half)),
                to: to.join(place),
                there: there.as_ref().map(|there| there.seen),
                missing: None,
            })
        };
        let (l, r) = (
            (left.as_path(), &couple.left),
            (right.as_path(), &couple.right),
        );
        match act {
            Act::ToRight => go(l, r),
            Act::ToLeft => go(r, l),
            Act::Throw => {
                let (half, other) = match &couple.left {
                    Some(half) => (whole(left, half), right),
                    None => (whole(right, couple.right.as_ref()?), left),
                };
                let own = couple.left.as_ref().or(couple.right.as_ref())?;
                let missing = other.join(couple.beside.as_ref().unwrap_or(&own.path));
                Some(Bring {
                    from: None,
                    to: half.path,
                    there: Some(half.seen),
                    missing: Some(missing),
                })
            }
        }
    }

    fn compare(&self, row: &Row) -> Then {
        let couple = self.item(row).map(|i| &self.items[i].couple);
        let files = couple.and_then(|couple| {
            let halves = [couple.left.as_ref()?, couple.right.as_ref()?];
            let [left, right] = &self.folders;
            let [l, r] = halves.map(|half| &half.path);
            Some([left.join(l), right.join(r)])
        });
        files.map_or(Then::Stay, |files| {
            let place = |path: PathBuf| Place::At(path.to_string_lossy().into());
            Then::Ask(Work::Compare(files.map(place)))
        })
    }
}

impl Utility for CompareDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Seen(count) => {
                let words = tr!(
                    "Looking at {count} item",
                    "Looking at {count} items",
                    count = count,
                );
                ui.set_text(at(&self.summary), &words);
            }
            Finding::Read { done, whole } => {
                let percent = percent(done, whole);
                let words = tr!("Comparing the files, {percent}%", percent = percent);
                ui.set_text(at(&self.summary), &words);
            }
            Finding::Compared(couples) => {
                let item = |couple| Item {
                    couple,
                    ticked: false,
                };
                self.items = couples.into_iter().map(item).collect();
                self.tick_all();
                self.arrange();
            }
            Finding::Done { left_out } => self.end(ui, left_out),
            Finding::Failed(why) => {
                (self.ended, self.trouble) = (true, why);
                ui.set_text(at(&self.summary), "");
                self.fill(ui);
            }
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Contents(contents) if contents != self.contents => {
                return Then::Run(self.begin(ui, contents));
            }
            Press::Same => {
                self.same = !self.same;
                self.arrange();
            }
            Press::Go(way) => self.go(way),
            Press::Mirror => {
                self.mirror = !self.mirror;
                self.tick_all();
            }
            Press::Tick(row) => {
                if let Some(item) = self.item(&row)
                    && self.act(&self.items[item]).is_some()
                {
                    self.items[item].ticked = !self.items[item].ticked;
                }
            }
            Press::Open(row) => return self.compare(&row),
            Press::Confirm if self.ended && self.differences() == 0 => return Then::Close(None),
            Press::Confirm => {
                let ticked = self.items.iter().filter(|item| item.ticked);
                let all: Vec<_> = ticked.filter_map(|item| self.bring(item)).collect();
                if !all.is_empty() {
                    return Then::Close(Some(Work::Sync(all)));
                }
            }
            _ => {}
        }
        self.fill(ui);
        Then::Stay
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, items, lines) = (&self.kit, &self.items, &self.lines);
        let (way, mirror, now) = (self.way, self.mirror, self.now);
        self.rows.update(ui, &mut |_| cells(kit), &mut |ui, cell| {
            let item = lines.get(cell.index);
            let Some(Item { couple, ticked: on }) = item.map(|&item| &items[item as usize]) else {
                return;
            };
            let row = &cell.state;
            row.index.set(cell.index);
            let Some(half) = couple.left.as_ref().or(couple.right.as_ref()) else {
                return;
            };
            let name = half.path.file_name().unwrap_or_default().to_string_lossy();
            let folder = half.seen.shape == Shape::Folder;
            row.symbol.show(ui, &kind(&name, folder), None);
            ui.set_text(at(&row.name), &name);
            let facts = facts_of(couple, now);
            let place = half.path.parent().filter(|above| *above != Path::new(""));
            let facts = match place {
                Some(place) => format!("{} · {facts}", place.to_string_lossy()),
                None => facts,
            };
            ui.set_text(at(&row.facts), &facts);
            ui.set_text(at(&row.state), state_words(couple.is));
            let act = act(couple.is, way, mirror).map(|(act, _)| act);
            show(ui, at(&row.square), Display::Flex, act.is_some());
            row.tick.label(ui, &name);
            row.tick.show(ui, kit, ticked(*on));
            let both = couple.left.is_some() && couple.right.is_some();
            let act = match act {
                Some(act) if *on => act_words(act, both),
                Some(_) => tr!("Stays as it is").into(),
                None => String::new(),
            };
            ui.set_text(at(&row.act), &act);
            let halves = [&couple.left, &couple.right];
            let is_file = |half: &&Option<Half>| {
                half.as_ref()
                    .is_some_and(|half| half.seen.shape == Shape::File)
            };
            let files = couple.is != Match::Same && halves.iter().all(is_file);
            show(ui, at(&row.compare), Display::Flex, files);
            let state = state_words(couple.is);
            let help = [state, &act, &facts].into_iter().filter(|w| !w.is_empty());
            let help = help.collect::<Vec<_>>().join(". ");
            ui.set_access(cell.node, |a| {
                (a.label, a.help) = (Some(name.into()), Some(help));
            });
        });
    }
}

fn ticked(on: bool) -> Ticked {
    if on { Ticked::Yes } else { Ticked::No }
}

fn state_words(is: Match) -> &'static str {
    match is {
        Match::Same => tr!("The same"),
        Match::LeftNewer => tr!("Newer on the left"),
        Match::RightNewer => tr!("Newer on the right"),
        Match::Differs => tr!("Different"),
        Match::LeftOnly => tr!("Only on the left"),
        Match::RightOnly => tr!("Only on the right"),
    }
}

fn act_words(act: Act, both: bool) -> String {
    match (act, both) {
        (Act::ToRight, false) => tr!("Goes to the right").into(),
        (Act::ToLeft, false) => tr!("Goes to the left").into(),
        (Act::ToRight, true) => tr!("Replaces the one on the right").into(),
        (Act::ToLeft, true) => tr!("Replaces the one on the left").into(),
        (Act::Throw, _) => tr!("Goes to the {trash}", trash = trash()),
    }
}

fn facts_of(couple: &Couple, now: i64) -> String {
    let words = |seen: Seen| match seen.shape {
        Shape::Folder => tr!("Folder").into(),
        Shape::Link => tr!("Link").into(),
        Shape::File => {
            let seconds = seen.modified.div_euclid(1_000_000_000) as i64;
            let date = format::date(local_time(seconds), now);
            format!("{}, {date}", format::size(seen.size))
        }
    };
    let halves = [&couple.left, &couple.right];
    let halves = halves.into_iter().flatten().map(|half| words(half.seen));
    let mut halves: Vec<_> = halves.collect();
    halves.dedup();
    halves.join(" ↔ ")
}

fn cells(kit: &Kit) -> (El, Cells) {
    let cells = Cells {
        index: Row::default(),
        tick: Tick::default(),
        square: Slot::default(),
        symbol: Symbol::default(),
        name: Slot::default(),
        facts: Slot::default(),
        state: Slot::default(),
        act: Slot::default(),
        compare: Slot::default(),
    };
    let tick = Message::InUtility(Press::Tick(cells.index.clone()));
    let open = Message::InUtility(Press::Open(cells.index.clone()));
    let small = |slot: &Slot| {
        line("")
            .slot(slot)
            .text_size(SMALL)
            .text_color(kit.colors.dim)
    };
    let el = div()
        .flex_row()
        .items_center()
        .gap(12.)
        .px(10.)
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(
            div().w(24.).flex_shrink_0().child(
                div()
                    .slot(&cells.square)
                    .child(cells.tick.el(kit, "", tick)),
            ),
        )
        .child(cells.symbol.el(kit, SYMBOL))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .child(line("").slot(&cells.name))
                .child(small(&cells.facts)),
        )
        .child(
            div()
                .w(190.)
                .flex_shrink_0()
                .flex_col()
                .child(line("").slot(&cells.state))
                .child(small(&cells.act)),
        )
        .child(
            div().w(92.).flex_shrink_0().child(
                kit.text_button(tr!("Compare"), "", open)
                    .slot(&cells.compare),
            ),
        );
    (el, cells)
}
