use std::path::PathBuf;

use organza::style::Display;
use organza::{Color, El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use organza_files::local_time;
use organza_markdown::MarkdownStyle;
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::diff::{DiffPage, DiffParts, shown};
use crate::format;
use crate::git::{GitCommit, GitDiff, GitLines, GitPast, PastAct};
use crate::kit::{Kit, SMALL, Segments, at, line, show};
use crate::message::Message;
use crate::utility::{Finding, Job, Press, Row, Then, Utility};

const WIDTH: f32 = 980.;
const HEIGHT: f32 = 660.;
const SIDE: f32 = 340.;
const ROW: f32 = 48.;
const LINE: f32 = 20.;
const WHO: f32 = 250.;

struct CommitCells {
    index: Row,
    subject: Slot,
    about: Slot,
}

struct LineCells {
    index: Row,
    who: Slot,
    number: Slot,
    text: Slot,
}

pub(crate) struct HistoryDialog {
    kit: Kit,
    node: NodeId,
    file: PathBuf,
    now: i64,
    past: Option<GitPast>,
    lines: Option<GitLines>,
    shows_lines: bool,
    selected: usize,
    has_change: bool,
    asked: Option<PastAct>,
    trouble: String,
    tabs: Segments,
    summary: Slot,
    commits_page: Slot,
    lines_page: Slot,
    commits: VirtualGrid<CommitCells>,
    written: VirtualGrid<LineCells>,
    page: DiffPage,
    bar: Bar,
}

impl HistoryDialog {
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        name: &str,
        file: PathBuf,
        now: i64,
    ) -> (HistoryDialog, Job) {
        let [summary, commits_page, lines_page, commits, written] = <[Slot; 5]>::default();
        let (tabs, diff, bar) = (Segments::new(2), DiffParts::default(), Bar::default());
        let words = tr!("History of “{name}”", name = name);
        let tab = |lines| Message::InUtility(Press::Contents(lines));
        let area = |slot: &Slot| {
            let area = div().slot(slot).relative();
            kit.widgets.scroll_area(area).min_h_0()
        };
        let head = div()
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(14.)
            .px(22.)
            .pt(18.)
            .pb(12.)
            .child(title(&words).truncate().min_w_0())
            .child(
                line("")
                    .slot(&summary)
                    .role(Role::Status)
                    .flex_1()
                    .text_color(kit.colors.muted),
            )
            .child(
                tabs.el(kit, tr!("Show"), [false, true].map(tab))
                    .flex_shrink_0(),
            );
        let page = |slot: &Slot| {
            div()
                .slot(slot)
                .flex_1()
                .min_h_0()
                .flex_row()
                .border_t(1.)
                .border_color(kit.colors.line)
        };
        let side = area(&commits)
            .w(SIDE)
            .flex_shrink_0()
            .border_r(1.)
            .border_color(kit.colors.line);
        let content = div()
            .flex_col()
            .child(head)
            .child(page(&commits_page).child(side).child(diff.el(kit)))
            .child(
                page(&lines_page)
                    .child(area(&written).flex_1().min_w_0())
                    .hidden(),
            );
        let node = dialog::open(ui, kit, &words, (WIDTH, Some(HEIGHT)), content, &bar);
        bar.offer_cancel(ui, false);
        bar.focus(ui);
        let mut dialog = HistoryDialog {
            kit: kit.clone(),
            node,
            now,
            past: None,
            lines: None,
            shows_lines: false,
            selected: 0,
            has_change: false,
            asked: Some(PastAct::Commits),
            trouble: String::new(),
            tabs,
            commits: VirtualGrid::new(at(&commits), GridShape::rows(ROW)),
            written: VirtualGrid::new(at(&written), GridShape::rows(LINE).padding(6., 0., 6.)),
            page: diff.page(kit),
            summary,
            commits_page,
            lines_page,
            bar,
            file: file.clone(),
        };
        dialog.fill(ui);
        let act = PastAct::Commits;
        (dialog, Job::Past { file, act })
    }

    fn opened(&self) -> Option<&GitDiff> {
        let open = self.past.as_ref().map(|past| &past.open);
        open.filter(|open| open.binary || !open.lines.is_empty())
    }

    fn commit(&self, index: usize) -> Option<&GitCommit> {
        let index = index.checked_sub(usize::from(self.opened().is_some()))?;
        self.past.as_ref()?.commits.get(index)
    }

    fn count(&self) -> usize {
        let commits = self.past.as_ref().map_or(0, |past| past.commits.len());
        commits + usize::from(self.opened().is_some())
    }

    fn select(&mut self, ui: &mut Ui, index: usize) {
        self.selected = index;
        self.page.clear(ui);
        let commit = self.commit(index).cloned();
        let subject = match &commit {
            Some(commit) => &commit.subject,
            None if self.opened().is_some() => tr!("Not committed yet"),
            None => "",
        };
        self.page.call(ui, subject);
        if let (None, Some(open)) = (&commit, self.opened().cloned()) {
            self.page.show(ui, open);
        }
        self.has_change = false;
        self.asked = None;
        self.commits.reveal(ui, index);
    }

    fn go_to(&mut self, ui: &mut Ui, row: &Row) {
        let Some(lines) = &self.lines else { return };
        let Some((commit, _)) = lines.lines.get(row.get()) else {
            return;
        };
        let commit = lines.commits.get(*commit).cloned().flatten();
        let place = (0..self.count()).find(|&index| match (&commit, self.commit(index)) {
            (Some(wanted), Some(commit)) => wanted.id == commit.id,
            (None, None) => true,
            _ => false,
        });
        if let Some(index) = place {
            self.shows_lines = false;
            self.select(ui, index);
        }
    }

    fn has_commits(&self) -> bool {
        let past = self.past.as_ref();
        past.is_some_and(|past| !past.commits.is_empty())
    }

    fn wanted(&self) -> Option<PastAct> {
        if self.past.is_none() {
            return Some(PastAct::Commits);
        }
        if self.shows_lines {
            let is_wanted = self.lines.is_none() && self.has_commits();
            return is_wanted.then_some(PastAct::Lines);
        }
        let commit = self.commit(self.selected).filter(|_| !self.has_change)?;
        Some(PastAct::Change(commit.clone()))
    }

    fn fill(&mut self, ui: &mut Ui) {
        let (kit, lines) = (&self.kit, self.shows_lines);
        let words = [
            (tr!("Commits").to_string(), !lines),
            (tr!("Who wrote each line").to_string(), lines),
        ];
        self.tabs.show(ui, kit, words);
        show(ui, at(&self.commits_page), Display::Flex, !lines);
        show(ui, at(&self.lines_page), Display::Flex, lines);
        let written = self.lines.as_ref().map(|lines| lines.lines.len());
        self.written.set_count(written.unwrap_or(0));
        self.commits.set_count(self.count());
        let more = match lines {
            true => self.lines.as_ref().map(|lines| lines.more),
            false => self.past.as_ref().map(|past| past.more),
        };
        let words = match (more, lines) {
            _ if !self.trouble.is_empty() => String::new(),
            _ if self.past.is_some() && !self.has_commits() => {
                tr!("There is no commit of this file yet").into()
            }
            (None, _) => tr!("Looking").into(),
            (Some(true), _) => tr!("Only the start is shown").into(),
            (Some(false), true) => String::new(),
            (Some(false), false) => {
                let commits = self.past.as_ref().map_or(0, |past| past.commits.len());
                tr!("{count} commit", "{count} commits", count = commits)
            }
        };
        ui.set_text(at(&self.summary), &words);
        let bad = !self.trouble.is_empty();
        self.bar
            .show(ui, kit, tr!("Close"), true, &self.trouble, bad);
    }
}

impl Utility for HistoryDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Past(past) => {
                self.past = Some(past);
                self.select(ui, 0);
            }
            Finding::Lines(lines) => self.lines = Some(lines),
            Finding::Diff(diff) if matches!(self.asked, Some(PastAct::Change(_))) => {
                self.has_change = true;
                self.page.show(ui, diff);
            }
            Finding::Failed(why) => self.trouble = why,
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        self.trouble.clear();
        match press {
            Press::Open(row) => self.select(ui, row.get()),
            Press::Line(row) => self.go_to(ui, &row),
            Press::Contents(lines) => self.shows_lines = lines,
            Press::Confirm => return Then::Close(None),
            _ => {}
        }
        self.next(ui)
    }

    fn next(&mut self, ui: &mut Ui) -> Then {
        self.fill(ui);
        let wanted = self.wanted();
        if wanted == self.asked {
            return Then::Stay;
        }
        self.asked = wanted.clone();
        wanted.map_or(Then::Stay, |act| {
            let file = self.file.clone();
            Then::Run(Job::Past { file, act })
        })
    }

    fn settle(&mut self, ui: &mut Ui) {
        let mut rows = std::mem::replace(
            &mut self.commits,
            VirtualGrid::new(self.node, GridShape::rows(ROW)),
        );
        rows.update(ui, &mut |_| commit_cells(&self.kit), &mut |ui, cell| {
            if cell.index < self.count() {
                let commit = self.commit(cell.index);
                cell.state.index.set(cell.index);
                let label = cell.state.show(ui, commit, self.now);
                let is_open = cell.index == self.selected;
                let color = match is_open {
                    true => self.kit.colors.resting,
                    false => Color::TRANSPARENT,
                };
                ui.set_bg(cell.node, color);
                ui.set_access(cell.node, |a| {
                    a.label = Some(label);
                    a.selected = is_open;
                });
            }
        });
        self.commits = rows;
        let (kit, lines, now) = (&self.kit, &self.lines, self.now);
        self.written
            .update(ui, &mut |_| line_cells(kit), &mut |ui, cell| {
                if let Some(lines) = lines {
                    cell.state.index.set(cell.index);
                    let label = cell.state.show(ui, lines, cell.index, now);
                    ui.set_access(cell.node, |a| a.label = Some(label));
                }
            });
        self.page.settle(ui);
    }
}

fn about(commit: &GitCommit, now: i64) -> String {
    let date = format::date(local_time(commit.time), now);
    format!("{} · {date}", commit.author)
}

impl CommitCells {
    fn show(&self, ui: &mut Ui, commit: Option<&GitCommit>, now: i64) -> String {
        let (subject, about) = match commit {
            Some(commit) => (&commit.subject[..], about(commit, now)),
            None => (tr!("Not committed yet"), String::new()),
        };
        ui.set_text(at(&self.subject), subject);
        ui.set_text(at(&self.about), &about);
        show(ui, at(&self.about), Display::Block, !about.is_empty());
        format!("{subject}. {about}")
    }
}

impl LineCells {
    fn show(&self, ui: &mut Ui, lines: &GitLines, index: usize, now: i64) -> String {
        let Some((commit, text)) = lines.lines.get(index) else {
            return String::new();
        };
        let before = index
            .checked_sub(1)
            .and_then(|index| lines.lines.get(index));
        let starts = before.is_none_or(|(before, _)| before != commit);
        let who = match lines.commits.get(*commit).and_then(Option::as_ref) {
            Some(commit) => about(commit, now),
            None => tr!("Not committed yet").into(),
        };
        ui.set_text(at(&self.who), if starts { &who } else { "" });
        ui.set_text(at(&self.number), &(index + 1).to_string());
        ui.set_text(at(&self.text), &shown(text));
        format!("{text}. {who}")
    }
}

fn commit_cells(kit: &Kit) -> (El, CommitCells) {
    let cells = CommitCells {
        index: Row::default(),
        subject: Slot::default(),
        about: Slot::default(),
    };
    let open = Message::InUtility(Press::Open(cells.index.clone()));
    let el = kit
        .control("", open)
        .role(Role::ListItem)
        .rounded(0.)
        .px(16.)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .child(line("").slot(&cells.subject).access_hidden())
                .child(
                    line("")
                        .slot(&cells.about)
                        .text_size(SMALL)
                        .text_color(kit.colors.dim)
                        .access_hidden(),
                ),
        );
    (el, cells)
}

fn line_cells(kit: &Kit) -> (El, LineCells) {
    let cells = LineCells {
        index: Row::default(),
        who: Slot::default(),
        number: Slot::default(),
        text: Slot::default(),
    };
    let press = Message::InUtility(Press::Line(cells.index.clone()));
    let mono = MarkdownStyle::new(&kit.widgets).mono;
    let el = kit
        .control("", press)
        .role(Role::ListItem)
        .rounded(0.)
        .gap(10.)
        .px(16.)
        .text_size(SMALL)
        .child(
            line("")
                .slot(&cells.who)
                .w(WHO)
                .flex_shrink_0()
                .text_color(kit.colors.muted)
                .access_hidden(),
        )
        .child(
            text("")
                .slot(&cells.number)
                .w(44.)
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_right()
                .font_family(&mono)
                .text_color(kit.colors.dim)
                .access_hidden(),
        )
        .child(
            line("")
                .slot(&cells.text)
                .flex_1()
                .font_family(&mono)
                .access_hidden(),
        );
    (el, cells)
}
