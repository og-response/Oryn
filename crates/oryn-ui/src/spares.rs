use std::path::{Path, PathBuf};

use organza::style::Display;
use organza::{El, FONT_SEMIBOLD, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use organza_files::local_time;
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::format;
use crate::kit::{Kit, SMALL, Segments, Tick, Ticked, at, line, show};
use crate::message::Message;
use crate::system::trash;
use crate::utility::{Choose, Finding, Job, Press, Row, Spares, Then, Twin, Utility, percent};
use crate::work::{Selected, Work};

const WIDTH: f32 = 760.;
const ROW: f32 = 46.;
const ROWS: f32 = 9. * ROW;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Copies,
    Empty,
}

impl What {
    fn choices(self) -> &'static [Choose] {
        match self {
            What::Copies => &[Choose::None, Choose::ButOldest, Choose::ButNewest],
            What::Empty => &[Choose::None, Choose::All],
        }
    }
}

#[derive(Clone, Copy)]
enum Line {
    Head(usize),
    Item(usize, usize),
}

struct Item {
    twin: Twin,
    ticked: bool,
}

struct Cells {
    index: Row,
    head: Slot,
    head_words: Slot,
    head_size: Slot,
    item: Slot,
    tick: Tick,
    place: Slot,
}

pub(crate) struct SparesDialog {
    kit: Kit,
    node: NodeId,
    what: What,
    folder: PathBuf,
    now: i64,
    groups: Vec<Vec<Item>>,
    lines: Vec<Line>,
    chosen: Option<Choose>,
    ended: bool,
    summary: Slot,
    options: Slot,
    choices: Segments,
    rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl SparesDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        what: What,
        (label, folder): (&str, PathBuf),
        hidden: bool,
        now: i64,
    ) -> (SparesDialog, Job) {
        let [summary, options, body] = <[Slot; 3]>::default();
        let (choices, bar) = (Segments::new(what.choices().len()), Bar::default());
        let words = match what {
            What::Copies => tr!("Duplicates in {folder}", folder = label),
            What::Empty => tr!("Empty folders in {folder}", folder = label),
        };
        let choose = |&choose: &Choose| Message::InUtility(Press::Choose(choose));
        let picks = what.choices().iter().map(choose);
        let head = div()
            .flex_shrink_0()
            .flex_col()
            .gap(4.)
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(&words))
            .child(
                text("")
                    .slot(&summary)
                    .role(Role::Status)
                    .text_color(kit.colors.muted),
            )
            .child(
                div()
                    .slot(&options)
                    .flex_row()
                    .pt(8.)
                    .child(choices.el(kit, tr!("Tick"), picks))
                    .hidden(),
            );
        let content = div().flex_col().child(head).child(
            kit.widgets
                .scroll_area(div().slot(&body).relative())
                .h(ROWS)
                .min_h_0(),
        );
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(22., 0., 0.));
        let mut dialog = SparesDialog {
            kit: kit.clone(),
            node,
            what,
            folder: folder.clone(),
            now,
            groups: Vec::new(),
            lines: Vec::new(),
            chosen: None,
            ended: false,
            summary,
            options,
            choices,
            rows,
            bar,
        };
        dialog.say(ui, tr!("Looking"));
        dialog.fill(ui, "", false);
        let job = match what {
            What::Copies => Job::FindCopies { folder, hidden },
            What::Empty => Job::FindEmpty { folder, hidden },
        };
        (dialog, job)
    }

    fn say(&self, ui: &mut Ui, words: &str) {
        ui.set_text(at(&self.summary), words);
    }

    fn take(&mut self, groups: Vec<Vec<Twin>>) {
        let heads = self.what == What::Copies;
        for twins in groups {
            let group = self.groups.len();
            self.lines.extend(heads.then_some(Line::Head(group)));
            let items = (0..twins.len()).map(|item| Line::Item(group, item));
            self.lines.extend(items);
            let items = twins.into_iter().map(|twin| Item {
                twin,
                ticked: false,
            });
            self.groups.push(items.collect());
        }
    }

    fn end(&mut self, ui: &mut Ui, left_out: usize) {
        self.ended = true;
        let found = match (self.what, self.groups.len()) {
            (What::Copies, 0) => tr!("There are no duplicates").into(),
            (What::Empty, 0) => tr!("There are no empty folders").into(),
            (What::Copies, groups) => {
                let spare = |group: &Vec<Item>| {
                    let size = group.first().map_or(0, |item| item.twin.stamp.size);
                    size * (group.len() as u64 - 1)
                };
                tr!(
                    "{count} group of the same files. {size} can be freed",
                    "{count} groups of the same files. {size} can be freed",
                    count = groups,
                    size = format::size(self.groups.iter().map(spare).sum()),
                )
            }
            (What::Empty, _) => tr!(
                "{count} empty folder",
                "{count} empty folders",
                count = self.lines.len(),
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
        self.say(ui, &words);
        if self.what == What::Empty {
            self.choose(Choose::All);
        } else {
            self.chosen = Some(Choose::None);
        }
        let some = !self.groups.is_empty();
        show(ui, at(&self.options), Display::Flex, some);
        self.bar.offer_cancel(ui, some);
        self.fill(ui, "", false);
        self.bar.focus(ui);
    }

    fn choose(&mut self, choose: Choose) {
        self.chosen = Some(choose);
        for group in &mut self.groups {
            let ages = group.iter().enumerate();
            let ages = ages.map(|(i, item)| (item.twin.stamp.modified, i));
            let stays = match choose {
                Choose::ButOldest => ages.min().map(|(_, i)| i),
                Choose::ButNewest => ages
                    .max_by_key(|&(at, i)| (at, usize::MAX - i))
                    .map(|(_, i)| i),
                Choose::None | Choose::All => None,
            };
            for (i, item) in group.iter_mut().enumerate() {
                item.ticked = choose != Choose::None && stays != Some(i);
            }
        }
    }

    fn item(&self, row: &Row) -> Option<(usize, usize)> {
        match self.lines.get(row.get())? {
            Line::Head(_) => None,
            Line::Item(group, item) => Some((*group, *item)),
        }
    }

    fn tick(&mut self, group: usize, item: usize) -> bool {
        let items = &mut self.groups[group];
        let others = items.iter().enumerate();
        let others = others
            .filter(|(i, other)| *i != item && !other.ticked)
            .count();
        let goes = !items[item].ticked;
        if goes && others == 0 && self.what == What::Copies {
            return false;
        }
        items[item].ticked = goes;
        self.chosen = None;
        true
    }

    fn fill(&mut self, ui: &mut Ui, trouble: &str, bad: bool) {
        self.rows.set_count(self.lines.len());
        let choices = self.what.choices().iter().map(|&choose| {
            let words = match choose {
                Choose::None => tr!("None", context = "tick"),
                Choose::All => tr!("All", context = "tick"),
                Choose::ButOldest => tr!("All but the oldest"),
                Choose::ButNewest => tr!("All but the newest"),
            };
            (words.into(), self.chosen == Some(choose))
        });
        self.choices.show(ui, &self.kit, choices);
        if self.ended && self.groups.is_empty() {
            return self
                .bar
                .show(ui, &self.kit, tr!("Close"), true, trouble, bad);
        }
        let ticked = self.groups.iter().flatten().filter(|item| item.ticked);
        let (count, size) = ticked.fold((0, 0), |(count, size), item| {
            (count + 1, size + item.twin.stamp.size)
        });
        let words = tr!(
            "Move {count} item to the {trash}",
            "Move {count} items to the {trash}",
            count = count,
            trash = trash(),
        );
        let note = match (trouble, count, self.what) {
            ("", 0, _) if self.ended => tr!("Tick what you do not need").into(),
            ("", 1.., What::Copies) => tr!("It takes {size}", size = format::size(size)),
            (trouble, ..) => trouble.into(),
        };
        let works = self.ended && count > 0;
        self.bar.show(ui, &self.kit, &words, works, &note, bad);
    }

    fn spares(&self) -> Vec<Spares> {
        let twins = |group: &[Item], ticked| -> Vec<Twin> {
            let items = group.iter().filter(|item| item.ticked == ticked);
            items.map(|item| item.twin.clone()).collect()
        };
        let groups = self.groups.iter();
        let groups = groups.filter(|group| group.iter().any(|item| item.ticked));
        match self.what {
            What::Copies => groups
                .map(|group| Spares::Copies {
                    goes: twins(group, true),
                    stays: twins(group, false),
                })
                .collect(),
            What::Empty => {
                let folders = groups.flat_map(|group| twins(group, true));
                vec![Spares::Empty(folders.map(|twin| twin.path).collect())]
            }
        }
    }

    fn open_item(&self, row: &Row) -> Then {
        let path = self.item(row).map(|(g, i)| &self.groups[g][i].twin.path);
        let place = path.and_then(|path| Some((path.parent()?, path.file_name()?)));
        place.map_or(Then::Stay, |(folder, name)| {
            Then::Ask(Work::Open(Selected {
                folder: folder.to_string_lossy().into(),
                names: vec![name.to_string_lossy().into()],
            }))
        })
    }
}

impl Utility for SparesDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Seen(count) => {
                let words = match self.what {
                    What::Copies => tr!(
                        "Looking at {count} file",
                        "Looking at {count} files",
                        count = count,
                    ),
                    What::Empty => tr!(
                        "Looking at {count} folder",
                        "Looking at {count} folders",
                        count = count,
                    ),
                };
                self.say(ui, &words);
            }
            Finding::Read { done, whole } => {
                let percent = percent(done, whole);
                self.say(
                    ui,
                    &tr!("Comparing the files, {percent}%", percent = percent),
                );
            }
            Finding::Copies(groups) => self.take(groups),
            Finding::Empty(folders) => {
                let twin = |path| Twin {
                    path,
                    stamp: Default::default(),
                };
                self.take(folders.into_iter().map(|path| vec![twin(path)]).collect());
            }
            Finding::Done { left_out } => self.end(ui, left_out),
            Finding::Failed(why) => {
                self.ended = true;
                self.say(ui, "");
                self.bar.offer_cancel(ui, false);
                self.fill(ui, &why, true);
            }
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Tick(row) => {
                let ticks = self.item(&row).is_none_or(|(g, i)| self.tick(g, i));
                let why = match ticks {
                    true => "",
                    false => tr!("One file of each group always stays"),
                };
                self.fill(ui, why, false);
            }
            Press::Choose(choose) => {
                self.choose(choose);
                self.fill(ui, "", false);
            }
            Press::Open(row) => return self.open_item(&row),
            Press::Confirm if self.ended && self.groups.is_empty() => return Then::Close(None),
            Press::Confirm if self.groups.iter().flatten().any(|item| item.ticked) => {
                return Then::Close(Some(Work::TrashSpares(self.spares())));
            }
            _ => {}
        }
        Then::Stay
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, groups, lines) = (&self.kit, &self.groups, &self.lines);
        let (folder, now, what) = (&self.folder, self.now, self.what);
        self.rows.update(ui, &mut |_| cells(kit), &mut |ui, cell| {
            let Some(&line) = lines.get(cell.index) else {
                return;
            };
            let row = &cell.state;
            row.index.set(cell.index);
            let head = matches!(line, Line::Head(_));
            show(ui, at(&row.head), Display::Flex, head);
            show(ui, at(&row.item), Display::Flex, !head);
            let label = match line {
                Line::Head(group) => {
                    let group = &groups[group];
                    let size = group.first().map_or(0, |item| item.twin.stamp.size);
                    let words = tr!(
                        "{count} same file",
                        "{count} same files",
                        count = group.len()
                    );
                    ui.set_text(at(&row.head_words), &words);
                    let size = tr!("{size} each", size = format::size(size));
                    ui.set_text(at(&row.head_size), &size);
                    words
                }
                Line::Item(group, item) => {
                    let Item { twin, ticked } = &groups[group][item];
                    let (name, place) = words_of(&twin.path, folder);
                    row.tick.name(ui, &name);
                    let ticked = if *ticked { Ticked::Yes } else { Ticked::No };
                    row.tick.show(ui, kit, ticked);
                    let at_time =
                        local_time((twin.stamp.modified.div_euclid(1_000_000_000)) as i64);
                    let place = match what {
                        What::Copies => format!("{} · {place}", format::date(at_time, now)),
                        What::Empty => place,
                    };
                    ui.set_text(at(&row.place), &place);
                    name
                }
            };
            ui.set_access(cell.node, |a| a.label = Some(label));
        });
    }
}

fn words_of(path: &Path, folder: &Path) -> (String, String) {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let below = path.strip_prefix(folder).ok().and_then(Path::parent);
    let below = below.filter(|below| *below != Path::new(""));
    let place = below.map_or_else(
        || tr!("In this folder").into(),
        |below| below.to_string_lossy().into_owned(),
    );
    (name.to_string_lossy().into(), place)
}

fn cells(kit: &Kit) -> (El, Cells) {
    let cells = Cells {
        index: Row::default(),
        head: Slot::default(),
        head_words: Slot::default(),
        head_size: Slot::default(),
        item: Slot::default(),
        tick: Tick::default(),
        place: Slot::default(),
    };
    let tick = Message::InUtility(Press::Tick(cells.index.clone()));
    let open = Message::InUtility(Press::Open(cells.index.clone()));
    let head = div()
        .slot(&cells.head)
        .flex_1()
        .min_w_0()
        .flex_row()
        .items_center()
        .gap(10.)
        .child(
            text("")
                .slot(&cells.head_words)
                .whitespace_nowrap()
                .font_weight(FONT_SEMIBOLD),
        )
        .child(line("").slot(&cells.head_size).text_color(kit.colors.muted));
    let item = div()
        .slot(&cells.item)
        .flex_1()
        .min_w_0()
        .flex_row()
        .items_center()
        .gap(12.)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .child(cells.tick.el(kit, "", tick).min_w_0())
                .child(
                    line("")
                        .slot(&cells.place)
                        .pl(26.)
                        .text_size(SMALL)
                        .text_color(kit.colors.dim),
                ),
        )
        .child(kit.text_button(tr!("Open"), "", open));
    let el = div()
        .flex_row()
        .items_center()
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(head)
        .child(item);
    (el, cells)
}
