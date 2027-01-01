use std::borrow::Cow;
use std::path::PathBuf;

use organza::style::{Dimension, Display};
use organza::{El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, button, field, labelled, title, typed};
use crate::kit::{Kit, SMALL, Segments, Switch, at, enable, line, show};
use crate::message::Message;
use crate::utility::{
    Checked, Finding, Job, Press, Row, Sum, SumKind, Then, Utility, Verdict, percent,
};
use crate::work::{Selected, Work};

const WIDTH: f32 = 720.;
const ROW: f32 = 54.;
const ROWS: f32 = 6. * ROW;
const LINE: f32 = 34.;
const LINES: f32 = 10. * LINE;

const LISTS: [&str; 6] = ["sha256", "sha512", "b3", "blake3", "sha1", "md5"];

pub fn is_sum_list(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let name = lower.strip_suffix(".txt").unwrap_or(&lower);
    let last = name.rsplit_once('.').map(|(_, ending)| ending);
    let word = last.unwrap_or(name);
    let stem = word.strip_suffix("sums").or(word.strip_suffix("sum"));
    let known = |word: &str| LISTS.contains(&word);
    name == "checksums" || stem.is_some_and(known) || last.is_some_and(known)
}

struct SumRow {
    index: Row,
    name: Slot,
    value: Slot,
    same: Slot,
    copy: Slot,
}

pub(crate) struct SumsDialog {
    kit: Kit,
    node: NodeId,
    files: Selected,
    paths: Vec<PathBuf>,
    single: bool,
    kind: SumKind,
    weak: bool,
    sums: Vec<Sum>,
    shown: Vec<usize>,
    whole: Vec<SumKind>,
    running: Vec<SumKind>,
    trouble: Option<String>,
    progress: String,
    kinds: Segments,
    weak_kinds: Segments,
    weak_part: Slot,
    switch: Switch,
    expected: Slot,
    answer: Slot,
    keep: Slot,
    view: Slot,
    rows: VirtualGrid<SumRow>,
    bar: Bar,
}

impl SumsDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        files: Selected,
        paths: Vec<PathBuf>,
        single: bool,
    ) -> (SumsDialog, Job) {
        let (kinds, weak_kinds) = (
            Segments::new(SumKind::SAFE.len()),
            Segments::new(SumKind::WEAK.len()),
        );
        let [weak_part, expected, answer, keep, view, body] = <[Slot; 6]>::default();
        let (switch, bar) = (Switch::default(), Bar::default());
        let words = tr!("Checksums of {name}", name = files.words());
        let pick = |kind| Message::InUtility(Press::Kind(kind));
        let weak = tr!("SHA-1 and MD5, which are not secure");
        let picks = div()
            .flex_row()
            .items_center()
            .gap(8.)
            .child(kinds.el(kit, tr!("Kind of checksum"), SumKind::SAFE.map(pick)))
            .child(
                div()
                    .slot(&weak_part)
                    .flex_row()
                    .child(weak_kinds.el(kit, weak, SumKind::WEAK.map(pick)))
                    .hidden(),
            )
            .child(div().flex_1())
            .child(
                button(
                    kit,
                    tr!("Create checksum file"),
                    Message::InUtility(Press::KeepSums),
                )
                .slot(&keep),
            );
        let compare = field(kit, tr!("Compare with"), "", &expected)
            .placeholder(tr!("Paste a checksum to compare it"));
        let more = div()
            .flex_row()
            .items_center()
            .gap(8.)
            .child(switch.el(kit, weak, "", Message::InUtility(Press::Weak)))
            .child(text(weak).access_hidden().text_color(kit.colors.muted));
        let height = height(single, false);
        let (above, below) = match single {
            true => (None, Some(picks)),
            false => (Some(picks), None),
        };
        let content = div()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .flex_col()
                    .gap(14.)
                    .px(22.)
                    .pt(22.)
                    .pb(12.)
                    .child(title(&words))
                    .children(above),
            )
            .child(
                kit.widgets
                    .scroll_area(div().slot(&body).relative())
                    .slot(&view)
                    .h(height)
                    .min_h_0(),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex_col()
                    .gap(10.)
                    .px(22.)
                    .py(14.)
                    .border_t(1.)
                    .border_color(kit.colors.line)
                    .child(labelled(kit, tr!("Compare with"), compare))
                    .child(line("").slot(&answer).role(Role::Status))
                    .child(more)
                    .children(below),
            );
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        bar.offer_cancel(ui, false);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(ROW).padding(22., 0., 0.));
        let mut dialog = SumsDialog {
            kit: kit.clone(),
            node,
            files,
            paths,
            single,
            kind: SumKind::default(),
            weak: false,
            sums: Vec::new(),
            shown: Vec::new(),
            whole: Vec::new(),
            running: Vec::new(),
            trouble: None,
            progress: String::new(),
            kinds,
            weak_kinds,
            weak_part,
            switch,
            expected,
            answer,
            keep,
            view,
            rows,
            bar,
        };
        let first = match single {
            true => SumKind::SAFE.to_vec(),
            false => vec![dialog.kind],
        };
        let job = dialog.job(first);
        dialog.fill(ui);
        (dialog, job)
    }

    fn job(&mut self, kinds: Vec<SumKind>) -> Job {
        let whole = &self.whole;
        self.sums.retain(|sum| whole.contains(&sum.kind));
        self.running = kinds.clone();
        self.trouble = None;
        self.progress = tr!("Reading").into();
        Job::Sum {
            files: self.paths.clone(),
            kinds,
        }
    }

    fn missing(&mut self) -> Then {
        let wanted = match (self.single, self.weak) {
            (true, true) => [&SumKind::SAFE[..], &SumKind::WEAK].concat(),
            (true, false) => SumKind::SAFE.to_vec(),
            (false, _) => vec![self.kind],
        };
        let lacks = |kind: &SumKind| !self.whole.contains(kind);
        let lacking: Vec<SumKind> = wanted.into_iter().filter(lacks).collect();
        if lacking.is_empty() || lacking.iter().all(|kind| self.running.contains(kind)) {
            return Then::Stay;
        }
        Then::Run(self.job(lacking))
    }

    fn sort(&mut self) {
        let shows = |kind: SumKind| match self.single {
            true => self.weak || SumKind::SAFE.contains(&kind),
            false => kind == self.kind,
        };
        let shown = 0..self.sums.len();
        self.shown = shown.filter(|&i| shows(self.sums[i].kind)).collect();
        if self.single {
            self.shown.sort_by_key(|&i| self.sums[i].kind);
        }
        self.rows.set_count(self.shown.len());
    }

    fn of_kind(&self) -> Option<Vec<Sum>> {
        let sums = self.sums.iter().filter(|sum| sum.kind == self.kind);
        let sums: Vec<Sum> = sums.cloned().collect();
        let whole = self.whole.contains(&self.kind) && !self.files.folder.is_nowhere();
        let whole = whole && !sums.is_empty() && sums.iter().all(|sum| sum.value.is_ok());
        whole.then_some(sums)
    }

    fn fill(&mut self, ui: &mut Ui) {
        self.sort();
        for (segments, kinds) in [
            (&self.kinds, &SumKind::SAFE[..]),
            (&self.weak_kinds, &SumKind::WEAK[..]),
        ] {
            let words = kinds
                .iter()
                .map(|&kind| (kind.label().into(), kind == self.kind));
            segments.show(ui, &self.kit, words);
        }
        show(ui, at(&self.weak_part), Display::Flex, self.weak);
        let height = height(self.single, self.weak);
        ui.set_style(at(&self.view), |s| {
            s.size.height = Dimension::Length(height)
        });
        self.switch.show(ui, &self.kit, self.weak);
        enable(ui, at(&self.keep), self.of_kind().is_some());
        let (words, good) = self.compared(ui);
        ui.set_text(at(&self.answer), &words);
        let colors = &self.kit.colors;
        let color = match good {
            Some(true) => colors.good,
            Some(false) => colors.danger,
            None => colors.dim,
        };
        ui.set_text_color(at(&self.answer), color);
        let note = self.trouble.as_ref().unwrap_or(&self.progress);
        let bad = self.trouble.is_some();
        self.bar.show(ui, &self.kit, tr!("Close"), true, note, bad);
    }

    fn compared(&self, ui: &Ui) -> (String, Option<bool>) {
        let expected = typed(ui, &self.expected);
        let expected = expected.trim();
        if expected.is_empty() {
            return (String::new(), None);
        }
        let mut shown = self.shown.iter().map(|&i| &self.sums[i]);
        match shown.find(|sum| is_same(sum, expected)) {
            Some(sum) => (
                tr!("The same as {name}", name = &label(sum, self.single)),
                Some(true),
            ),
            None if !self.running.is_empty() => (tr!("Not the same so far").into(), None),
            None if self.trouble.is_some()
                || self.shown.iter().any(|&i| self.sums[i].value.is_err()) =>
            {
                let words = tr!("Not all could be read, and none of the others is the same");
                (words.into(), None)
            }
            None => (tr!("None of these is the same").into(), Some(false)),
        }
    }

    fn keep(&self) -> Then {
        let Some(sums) = self.of_kind() else {
            return Then::Stay;
        };
        let folder = self.files.folder.clone();
        let stem = match &self.files.names[..] {
            [name] => name.clone(),
            _ => tr!("Checksums").into(),
        };
        Then::Close(Some(Work::KeepSums {
            folder,
            name: format!("{stem}{}", self.kind.ending()),
            sums,
        }))
    }
}

fn height(single: bool, weak: bool) -> f32 {
    let kinds = match (single, weak) {
        (true, false) => SumKind::SAFE.len(),
        (true, true) => SumKind::SAFE.len() + SumKind::WEAK.len(),
        (false, _) => return ROWS,
    };
    kinds as f32 * ROW
}

fn label(sum: &Sum, single: bool) -> Cow<'_, str> {
    match single {
        true => sum.kind.label().into(),
        false => sum.name.to_string_lossy(),
    }
}

fn is_same(sum: &Sum, expected: &str) -> bool {
    let value = sum.value.as_ref();
    value.is_ok_and(|value| value.eq_ignore_ascii_case(expected))
}

impl Utility for SumsDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Read { done, whole } => {
                let percent = percent(done, whole);
                self.progress = tr!("Reading, {percent}%", percent = percent);
            }
            Finding::Sums(sums) => self.sums.extend(sums),
            Finding::Done { .. } => {
                self.whole.append(&mut self.running);
                self.progress = String::new();
                if self.sums.is_empty() {
                    self.progress = tr!("There are no files in it").into();
                }
            }
            Finding::Failed(why) => {
                self.running.clear();
                self.trouble = Some(why);
            }
            _ => {}
        }
        self.fill(ui);
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        let then = match press {
            Press::Kind(kind) => {
                self.kind = kind;
                self.missing()
            }
            Press::Weak => {
                self.weak = !self.weak;
                if !self.weak && SumKind::WEAK.contains(&self.kind) {
                    self.kind = SumKind::default();
                }
                self.missing()
            }
            Press::CopySum(row) => {
                let sum = self.shown.get(row.get()).map(|&i| &self.sums[i]);
                let value = sum.map(|sum| sum.value.clone());
                if let Some(Ok(value)) = value {
                    ui.copy_text(&value);
                    if self.running.is_empty() {
                        self.progress = tr!("Copied").into();
                    }
                }
                Then::Stay
            }
            Press::KeepSums => return self.keep(),
            Press::Confirm if ui.focused_input().is_none() => return Then::Close(None),
            _ => Then::Stay,
        };
        self.fill(ui);
        then
    }

    fn settle(&mut self, ui: &mut Ui) {
        let expected = typed(ui, &self.expected);
        let expected = expected.trim();
        let (kit, sums, shown, single) = (&self.kit, &self.sums, &self.shown, self.single);
        self.rows
            .update(ui, &mut |_| sum_row(kit), &mut |ui, cell| {
                let Some(sum) = shown.get(cell.index).map(|&i| &sums[i]) else {
                    return;
                };
                let row = &cell.state;
                row.index.set(cell.index);
                let (words, color) = match &sum.value {
                    Ok(value) => (value, kit.colors.text),
                    Err(why) => (why, kit.colors.danger),
                };
                let label = label(sum, single);
                ui.set_text(at(&row.name), &label);
                ui.set_text(at(&row.value), words);
                ui.set_text_color(at(&row.value), color);
                show(ui, at(&row.same), Display::Block, is_same(sum, expected));
                show(ui, at(&row.copy), Display::Flex, sum.value.is_ok());
                ui.set_access(at(&row.copy), |a| {
                    a.label = Some(tr!("Copy the checksum of {name}", name = &label));
                });
                ui.set_access(cell.node, |a| a.label = Some(label.into_owned()));
            });
    }
}

fn sum_row(kit: &Kit) -> (El, SumRow) {
    let row = SumRow {
        index: Row::default(),
        name: Slot::default(),
        value: Slot::default(),
        same: Slot::default(),
        copy: Slot::default(),
    };
    let copy = Message::InUtility(Press::CopySum(row.index.clone()));
    let head = div()
        .flex_row()
        .gap(8.)
        .text_size(SMALL)
        .child(line("").slot(&row.name).text_color(kit.colors.muted))
        .child(
            text(tr!("The same"))
                .slot(&row.same)
                .whitespace_nowrap()
                .text_color(kit.colors.good)
                .hidden(),
        );
    let el = div()
        .flex_row()
        .items_center()
        .gap(12.)
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .gap(2.)
                .child(head)
                .child(line("").slot(&row.value).selectable()),
        )
        .child(kit.text_button(tr!("Copy"), "", copy).slot(&row.copy));
    (el, row)
}

struct CheckRow {
    name: Slot,
    verdict: Slot,
}

pub(crate) struct CheckDialog {
    kit: Kit,
    node: NodeId,
    lines: Vec<Checked>,
    counts: [usize; 4],
    summary: Slot,
    rows: VirtualGrid<CheckRow>,
    bar: Bar,
}

impl CheckDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, list: PathBuf) -> (CheckDialog, Job) {
        let (summary, body, bar) = (Slot::default(), Slot::default(), Bar::default());
        let name = list.file_name().unwrap_or_default().to_string_lossy();
        let words = tr!("Files listed in {name}", name = name);
        let content = div()
            .flex_col()
            .child(
                div()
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
                    ),
            )
            .child(
                kit.widgets
                    .scroll_area(div().slot(&body).relative())
                    .h(LINES)
                    .min_h_0(),
            );
        let node = dialog::open(ui, kit, &words, (WIDTH, None), content, &bar);
        bar.show(ui, kit, tr!("Close"), true, tr!("Reading"), false);
        bar.offer_cancel(ui, false);
        bar.focus(ui);
        let rows = VirtualGrid::new(at(&body), GridShape::rows(LINE).padding(22., 0., 0.));
        let dialog = CheckDialog {
            kit: kit.clone(),
            node,
            lines: Vec::new(),
            counts: [0; 4],
            summary,
            rows,
            bar,
        };
        (dialog, Job::CheckList(list))
    }

    fn summary(&self) -> String {
        let [right, changed, missing, other] = self.counts;
        let some = |count: usize, words: &dyn Fn() -> String| (count > 0).then(words);
        let words = [
            some(right, &|| {
                tr!("{count} is right", "{count} are right", count = right)
            }),
            some(changed, &|| {
                tr!("{count} changed", "{count} changed", count = changed)
            }),
            some(missing, &|| {
                tr!("{count} is missing", "{count} are missing", count = missing)
            }),
            some(other, &|| {
                tr!(
                    "{count} was not checked",
                    "{count} were not checked",
                    count = other
                )
            }),
        ];
        words.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    fn close(&self, ui: &mut Ui, note: &str, bad: bool) {
        self.bar.show(ui, &self.kit, tr!("Close"), true, note, bad);
    }
}

fn place(verdict: &Verdict) -> usize {
    match verdict {
        Verdict::Right => 0,
        Verdict::Changed => 1,
        Verdict::Missing => 2,
        Verdict::Unread(_) | Verdict::Invalid => 3,
    }
}

impl Utility for CheckDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Read { done, whole } => {
                let percent = percent(done, whole);
                self.close(ui, &tr!("Reading, {percent}%", percent = percent), false);
            }
            Finding::Checked(lines) => {
                for line in &lines {
                    self.counts[place(&line.verdict)] += 1;
                }
                self.lines.extend(lines);
                self.rows.set_count(self.lines.len());
                ui.set_text(at(&self.summary), &self.summary());
            }
            Finding::Done { .. } => {
                self.lines
                    .sort_by_key(|line| line.verdict == Verdict::Right);
                self.rows.set_count(self.lines.len());
                let note = match (self.lines.len(), self.counts[0]) {
                    (0, _) => tr!("There are no checksums in it"),
                    (all, right) if all == right => tr!("All files are as they are listed"),
                    _ => "",
                };
                self.close(ui, note, false);
            }
            Finding::Failed(why) => self.close(ui, &why, true),
            _ => {}
        }
    }

    fn press(&mut self, _: &mut Ui, press: Press) -> Then {
        match press {
            Press::Confirm => Then::Close(None),
            _ => Then::Stay,
        }
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, lines) = (&self.kit, &self.lines);
        self.rows
            .update(ui, &mut |_| check_row(kit), &mut |ui, cell| {
                let Some(line) = lines.get(cell.index) else {
                    return;
                };
                let (words, color) = match &line.verdict {
                    Verdict::Right => (tr!("Right", context = "checksum"), kit.colors.good),
                    Verdict::Changed => (tr!("Changed"), kit.colors.danger),
                    Verdict::Missing => (tr!("Missing"), kit.colors.danger),
                    Verdict::Unread(why) => (&why[..], kit.colors.muted),
                    Verdict::Invalid => (tr!("Not a line for a file here"), kit.colors.muted),
                };
                ui.set_text(at(&cell.state.name), &line.name);
                ui.set_text(at(&cell.state.verdict), words);
                ui.set_text_color(at(&cell.state.verdict), color);
                ui.set_access(cell.node, |a| a.label = Some(line.name.clone()));
            });
    }
}

fn check_row(kit: &Kit) -> (El, CheckRow) {
    let row = CheckRow {
        name: Slot::default(),
        verdict: Slot::default(),
    };
    let el = div()
        .flex_row()
        .items_center()
        .gap(16.)
        .border_t(1.)
        .border_color(kit.colors.line)
        .child(line("").slot(&row.name).flex_1())
        .child(line("").slot(&row.verdict).max_w(WIDTH / 2.));
    (el, row)
}
