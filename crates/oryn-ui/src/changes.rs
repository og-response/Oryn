use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use organza::style::Display;
use organza::{
    Color, El, FONT_SEMIBOLD, GridShape, Menu, MenuItem, NodeId, Role, Slot, Ui, VirtualGrid, div,
    point, text,
};
use organza_markdown::MarkdownStyle;
use oryn_words::tr;

use crate::dialog::{self, Bar, button, field, title, typed};
use crate::git::{DiffKind, DiffLine, GitAct, GitChanges, GitDiff, GitFile, GitMark};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, Tick, Ticked, at, enable, line, show};
use crate::message::Message;
use crate::system::trash;
use crate::utility::{Finding, Job, Press, Row, Then, Utility};
use crate::work::{Selected, Work};

const WIDTH: f32 = 980.;
const HEIGHT: f32 = 660.;
const SIDE: f32 = 340.;
const ROW: f32 = 44.;
const LINE: f32 = 20.;
const MESSAGE: f32 = 64.;
const BRANCHES: usize = 30;

pub(crate) struct ChangesDialog {
    kit: Kit,
    node: NodeId,
    folder: PathBuf,
    changes: GitChanges,
    known: bool,
    doing: Option<GitAct>,
    queue: VecDeque<GitAct>,
    selected: Option<String>,
    wants_diff: bool,
    diff: Vec<DiffLine>,
    refused: bool,
    note: (String, bool),
    discards: Option<String>,
    names: bool,
    summary: Slot,
    branch: Slot,
    branch_word: Slot,
    pull: Slot,
    push: Slot,
    all: Tick,
    naming: Slot,
    name: Slot,
    file: Slot,
    about: Slot,
    message: Slot,
    files: VirtualGrid<FileCells>,
    lines: VirtualGrid<LineCells>,
    bar: Bar,
}

struct FileCells {
    index: Row,
    tick: Tick,
    press: Slot,
    letter: Slot,
    name: Slot,
    below: Slot,
    discard: Slot,
}

struct LineCells {
    old: Slot,
    new: Slot,
    text: Slot,
}

impl ChangesDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, folder: PathBuf) -> (ChangesDialog, Job) {
        let [summary, branch, branch_word, pull, push, naming] = <[Slot; 6]>::default();
        let [name, file, about, message, list, view] = <[Slot; 6]>::default();
        let (all, bar) = (Tick::default(), Bar::default());
        let send = |press| Message::InUtility(press);
        let branches = button(kit, "", send(Press::Branches))
            .slot(&branch)
            .role(Role::PopUpButton)
            .gap(8.)
            .min_w_0()
            .child(kit.icon(Glyph::Branch, 15.).flex_shrink_0())
            .child(line("").slot(&branch_word))
            .child(kit.icon(Glyph::Down, 12.).flex_shrink_0());
        let head = div()
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(10.)
            .px(22.)
            .pt(18.)
            .pb(12.)
            .child(title("Git").flex_shrink_0())
            .child(branches)
            .child(
                line("")
                    .slot(&summary)
                    .role(Role::Status)
                    .flex_1()
                    .px(6.)
                    .text_color(kit.colors.muted),
            )
            .child(button(kit, tr!("Pull"), send(Press::Pull)).slot(&pull))
            .child(button(kit, tr!("Push"), send(Press::Push)).slot(&push));
        let naming_row = div()
            .slot(&naming)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(10.)
            .px(22.)
            .pb(12.)
            .child(
                div().flex_1().min_w_0().child(
                    field(kit, tr!("Name of the new branch"), "", &name)
                        .placeholder(tr!("Name of the new branch")),
                ),
            )
            .child(button(kit, tr!("Create"), Message::Confirm).h(32.))
            .hidden();
        let area = |slot: &Slot| {
            kit.widgets
                .scroll_area(div().slot(slot).relative())
                .flex_1()
                .min_h_0()
        };
        let band = || {
            div()
                .h(34.)
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap(8.)
                .px(12.)
                .border_b(1.)
                .border_color(kit.colors.line)
        };
        let side = div()
            .w(SIDE)
            .flex_shrink_0()
            .min_h_0()
            .flex_col()
            .border_r(1.)
            .border_color(kit.colors.line)
            .child(band().child(all.el(kit, tr!("All files"), send(Press::TickAll))))
            .child(area(&list));
        let page = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_col()
            .child(
                band()
                    .child(line("").slot(&file).font_weight(FONT_SEMIBOLD))
                    .child(
                        line("")
                            .slot(&about)
                            .flex_1()
                            .text_size(SMALL)
                            .text_color(kit.colors.muted),
                    ),
            )
            .child(area(&view));
        let words = tr!("What did you change?");
        let content = div()
            .flex_col()
            .child(head)
            .child(naming_row)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex_row()
                    .border_t(1.)
                    .border_b(1.)
                    .border_color(kit.colors.line)
                    .child(side)
                    .child(page),
            )
            .child(
                div().flex_shrink_0().px(22.).py(12.).child(
                    field(kit, tr!("Message of the commit"), "", &message)
                        .multiline()
                        .h(MESSAGE)
                        .placeholder(words),
                ),
            );
        let node = dialog::open(ui, kit, "Git", (WIDTH, Some(HEIGHT)), content, &bar);
        bar.call_cancel(ui, tr!("Close"));
        ui.focus(at(&message));
        let mut dialog = ChangesDialog {
            kit: kit.clone(),
            node,
            changes: GitChanges::default(),
            known: false,
            doing: Some(GitAct::Look),
            queue: VecDeque::new(),
            selected: None,
            wants_diff: false,
            diff: Vec::new(),
            refused: false,
            note: Default::default(),
            discards: None,
            names: false,
            files: VirtualGrid::new(at(&list), GridShape::rows(ROW)),
            lines: VirtualGrid::new(at(&view), GridShape::rows(LINE).padding(6., 0., 6.)),
            summary,
            branch,
            branch_word,
            pull,
            push,
            all,
            naming,
            name,
            file,
            about,
            message,
            bar,
            folder: folder.clone(),
        };
        dialog.fill(ui);
        let act = GitAct::Look;
        (dialog, Job::Git { folder, act })
    }

    fn is_busy(&self) -> bool {
        let looks = matches!(self.doing, None | Some(GitAct::Diff { .. }));
        !looks || !self.queue.is_empty()
    }

    fn has_conflict(&self) -> bool {
        self.changes.files.iter().any(is_conflict)
    }

    fn staged(&self) -> usize {
        let staged = |file: &&GitFile| file.staged.is_some();
        self.changes.files.iter().filter(staged).count()
    }

    fn at_row(&self, row: &Row) -> Option<&GitFile> {
        self.changes.files.get(row.get())
    }

    fn ask(&mut self, act: GitAct) {
        (self.note, self.refused) = (Default::default(), false);
        self.queue.push_back(act);
    }

    fn select(&mut self, ui: &mut Ui, path: Option<String>) {
        if self.selected != path || self.refused {
            self.refused = false;
            self.diff.clear();
            self.selected = path;
            self.wants_diff = self.selected.is_some();
            ui.set_text(at(&self.about), "");
        }
    }

    fn take(&mut self, ui: &mut Ui, changes: GitChanges) {
        (self.changes, self.known) = (changes, true);
        let files = &self.changes.files;
        let is_there = |path: &String| files.iter().any(|file| file.path == *path);
        let first = files.first().map(|file| file.path.clone());
        let path = self.selected.clone().filter(is_there).or(first);
        let is_gone = self.discards.as_ref().is_some_and(|path| !is_there(path));
        if !self.refused {
            self.select(ui, path);
            self.wants_diff = self.selected.is_some();
        }
        if is_gone {
            self.stop_discard(ui);
        }
    }

    fn take_diff(&mut self, ui: &mut Ui, diff: GitDiff) {
        let about = match () {
            _ if diff.binary => tr!("This file is no text").into(),
            _ if diff.lines.is_empty() => tr!("There is nothing to show").into(),
            _ if diff.more => tr!("Only the start is shown").into(),
            _ => {
                let count = |kind| diff.lines.iter().filter(|line| line.kind == kind).count();
                let (new, old) = (count(DiffKind::Added), count(DiffKind::Removed));
                format!("+{new} −{old}")
            }
        };
        ui.set_text(at(&self.about), &about);
        self.diff = diff.lines;
    }

    fn refuse(&mut self, ui: &mut Ui, why: &str) {
        self.queue.clear();
        let first = why.lines().next().unwrap_or_default();
        self.note = (first.into(), true);
        self.refused = why.lines().nth(1).is_some();
        if self.refused {
            let lines = why.lines().map(|text| DiffLine {
                kind: DiffKind::Same,
                old: None,
                new: None,
                text: text.into(),
            });
            self.diff = lines.collect();
            self.wants_diff = false;
            ui.set_text(at(&self.about), "");
        }
    }

    fn end(&mut self, ui: &mut Ui) {
        let done = self.doing.take();
        if self.note.1 {
            return;
        }
        let words = match done {
            Some(GitAct::Commit(message)) => {
                if typed(ui, &self.message) == message {
                    ui.set_input_text(at(&self.message), "");
                }
                tr!("Committed")
            }
            Some(GitAct::Pull) => tr!("Pulled"),
            Some(GitAct::Push { .. }) => tr!("Pushed"),
            Some(GitAct::Switch { .. }) => {
                self.name_branch(ui, false);
                return;
            }
            _ => return,
        };
        self.note = (words.into(), false);
    }

    fn name_branch(&mut self, ui: &mut Ui, names: bool) {
        self.names = names;
        show(ui, at(&self.naming), Display::Flex, names);
        if names {
            ui.set_input_text(at(&self.name), "");
        }
        let field = if names { &self.name } else { &self.message };
        ui.focus(at(field));
    }

    fn tick(&mut self, row: &Row) {
        let Some(file) = self.at_row(row) else { return };
        if is_conflict(file) {
            let words = tr!("Oryn does not solve conflicts. Use Git in the terminal");
            self.note = (words.into(), true);
            return;
        }
        let paths = vec![file.path.clone()];
        let act = match ticked(file) {
            Ticked::Yes => GitAct::Unstage(paths),
            _ => GitAct::Stage(paths),
        };
        self.ask(act);
    }

    fn tick_all(&mut self) {
        let files = self.changes.files.iter().filter(|file| !is_conflict(file));
        let of = |wanted: fn(&GitFile) -> bool| {
            let files = files.clone().filter(|file| wanted(file));
            files.map(|file| file.path.clone()).collect::<Vec<_>>()
        };
        let open = of(|file| file.unstaged.is_some());
        let act = match open.is_empty() {
            true => GitAct::Unstage(of(|file| file.staged.is_some())),
            false => GitAct::Stage(open),
        };
        self.ask(act);
    }

    fn discard(&mut self, ui: &mut Ui, row: &Row) -> Then {
        let Some(file) = self.at_row(row).filter(|file| can_discard(file)) else {
            return Then::Stay;
        };
        if is_new(file) {
            let path = self.changes.top.join(&file.path);
            let path: PathBuf = path.components().collect();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let folder = path.parent().unwrap_or(Path::new(""));
            return Then::Ask(Work::Trash(Selected {
                folder: folder.to_string_lossy().into(),
                names: vec![name.into()],
            }));
        }
        let path = file.path.clone();
        self.select(ui, Some(path.clone()));
        self.discards = Some(path);
        self.bar.warn(ui);
        self.bar.call_cancel(ui, tr!("Cancel"));
        self.bar.focus(ui);
        Then::Stay
    }

    fn stop_discard(&mut self, ui: &mut Ui) -> Option<String> {
        let path = self.discards.take()?;
        self.bar.calm(ui, &self.kit);
        self.bar.call_cancel(ui, tr!("Close"));
        ui.focus(at(&self.message));
        Some(path)
    }

    fn can_commit(&self, ui: &Ui) -> bool {
        let written = !typed(ui, &self.message).trim().is_empty();
        written && self.staged() > 0 && !self.has_conflict() && !self.is_busy()
    }

    fn confirm(&mut self, ui: &mut Ui) {
        if let Some(path) = self.stop_discard(ui) {
            return self.ask(GitAct::Discard(path));
        }
        if self.names && ui.focused_input() != Some(at(&self.message)) {
            let branch = typed(ui, &self.name).trim().to_string();
            if !branch.is_empty() && !self.is_busy() {
                self.ask(GitAct::Switch {
                    branch,
                    create: true,
                });
            }
        } else if self.can_commit(ui) {
            self.ask(GitAct::Commit(typed(ui, &self.message)));
        }
    }

    fn show_branches(&self, ui: &mut Ui) {
        let inbox = &self.kit.inbox;
        let item = |title: &str, press| {
            let inbox = inbox.clone();
            let message = Message::InUtility(press);
            MenuItem::new(title, move |ui| inbox.send(ui, message.clone()))
        };
        let head = &self.changes.head;
        let mut menu = Menu::new(tr!("Branches"));
        for branch in self.changes.branches.iter().take(BRANCHES) {
            let is_open = !head.detached && head.branch == *branch;
            let item = item(branch, Press::Branch(branch.clone()));
            menu = menu.item(item.checked_when(move |_| is_open));
        }
        let menu = menu
            .separator()
            .item(item(tr!("New branch…"), Press::NewBranch));
        let place = ui.bounds(at(&self.branch)).unwrap_or_default();
        let below = point(place.x, place.bottom() + 4.);
        self.kit.menus.open_menu(ui, below, menu);
    }

    fn fill(&mut self, ui: &mut Ui) {
        self.files.set_count(self.changes.files.len());
        self.lines.set_count(self.diff.len());
        self.fill_head(ui);
        self.fill_bar(ui);
        let title = match (&self.selected, self.refused) {
            (_, true) => tr!("Git said"),
            (Some(path), _) => path,
            (None, _) => "",
        };
        ui.set_text(at(&self.file), title);
    }

    fn fill_head(&self, ui: &mut Ui) {
        let (head, files) = (&self.changes.head, &self.changes.files);
        ui.set_text(at(&self.branch_word), &head.words());
        ui.set_access(at(&self.branch), |a| a.label = Some(head.says()));
        let free = self.known && !self.is_busy();
        enable(ui, at(&self.branch), free);
        enable(ui, at(&self.pull), free && head.upstream);
        let pushes = head.ahead > 0 || !head.upstream;
        let has_branch = !head.first && !head.detached;
        enable(ui, at(&self.push), free && pushes && has_branch);
        let staged = files.iter().filter(|file| ticked(file) == Ticked::Yes);
        let all = match (staged.count(), self.staged()) {
            (0, 0) => Ticked::No,
            (whole, _) if whole == files.len() => Ticked::Yes,
            _ => Ticked::Partly,
        };
        self.all.show(ui, &self.kit, all);
        let act = self.queue.front().or(self.doing.as_ref());
        let words = match act {
            Some(GitAct::Pull) => tr!("Pulling").into(),
            Some(GitAct::Push { .. }) => tr!("Pushing").into(),
            Some(GitAct::Commit(_)) => tr!("Committing").into(),
            _ if !self.known => match self.note.1 {
                true => String::new(),
                false => tr!("Looking").into(),
            },
            _ if files.is_empty() => tr!("Nothing has changed").into(),
            _ if self.changes.more => tr!(
                "The first {count} changed file",
                "The first {count} changed files",
                count = files.len(),
            ),
            _ => tr!(
                "{count} changed file",
                "{count} changed files",
                count = files.len()
            ),
        };
        let words = match self.changes.left_out {
            0 => words,
            count => tr!(
                "{found}. {count} item has a name that cannot be shown",
                "{found}. {count} items have names that cannot be shown",
                count = count,
                found = words,
            ),
        };
        ui.set_text(at(&self.summary), &words);
    }

    fn fill_bar(&self, ui: &mut Ui) {
        let (kit, staged) = (&self.kit, self.staged());
        if let Some(path) = &self.discards {
            let note = tr!(
                "Discard the changes in “{name}”? Nothing brings them back",
                name = name_of(path).0,
            );
            return self.bar.show(ui, kit, tr!("Discard"), true, &note, true);
        }
        let go = match staged {
            0 => tr!("Commit").into(),
            _ => tr!(
                "Commit {count} file",
                "Commit {count} files",
                count = staged
            ),
        };
        let (note, bad) = match &self.note {
            (note, bad) if !note.is_empty() => (&note[..], *bad),
            _ if self.has_conflict() => (tr!("There are conflicts to solve first"), false),
            _ if self.changes.files.is_empty() => ("", false),
            _ if staged == 0 => (tr!("Tick the files that go into the commit"), false),
            _ => ("", false),
        };
        self.bar.show(ui, kit, &go, self.can_commit(ui), note, bad);
    }
}

impl Utility for ChangesDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Changes(changes) => self.take(ui, changes),
            Finding::Diff(diff) => self.take_diff(ui, diff),
            Finding::Refused(why) => self.refuse(ui, &why),
            Finding::Failed(why) => {
                self.refuse(ui, &why);
                self.doing = None;
            }
            Finding::Done { .. } => self.end(ui),
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        match press {
            Press::Tick(row) => self.tick(&row),
            Press::TickAll => self.tick_all(),
            Press::Open(row) => {
                let path = self.at_row(&row).map(|file| file.path.clone());
                self.select(ui, path);
            }
            Press::Discard(row) => {
                self.stop_discard(ui);
                let then = self.discard(ui, &row);
                if then != Then::Stay {
                    return then;
                }
            }
            Press::Branches => self.show_branches(ui),
            Press::Branch(branch) if !self.is_busy() => {
                if self.changes.head.detached || self.changes.head.branch != branch {
                    let create = false;
                    self.ask(GitAct::Switch { branch, create });
                }
            }
            Press::NewBranch => self.name_branch(ui, true),
            Press::Pull if !self.is_busy() => self.ask(GitAct::Pull),
            Press::Push if !self.is_busy() => {
                let upstream = self.changes.head.upstream;
                self.ask(GitAct::Push { upstream });
            }
            Press::Confirm => self.confirm(ui),
            Press::Retype if !self.note.1 => self.note = Default::default(),
            _ => {}
        }
        self.next(ui)
    }

    fn next(&mut self, ui: &mut Ui) -> Then {
        let busy = !matches!(self.doing, None | Some(GitAct::Diff { .. }));
        let act = match self.queue.pop_front_if(|_| !busy) {
            None if self.wants_diff && !busy => {
                self.wants_diff = false;
                let mut files = self.changes.files.iter();
                let file = files.find(|file| Some(&file.path) == self.selected.as_ref());
                file.map(|file| GitAct::Diff {
                    path: file.path.clone(),
                    new: is_new(file),
                    first: self.changes.head.first,
                })
            }
            act => act,
        };
        let then = match act {
            Some(act) => {
                self.doing = Some(act.clone());
                let folder = self.folder.clone();
                Then::Run(Job::Git { folder, act })
            }
            None => Then::Stay,
        };
        self.fill(ui);
        then
    }

    fn renew(&mut self, ui: &mut Ui) -> Then {
        self.queue.push_back(GitAct::Look);
        self.next(ui)
    }

    fn goes_back(&mut self, ui: &mut Ui) -> bool {
        let goes = self.stop_discard(ui).is_some() || self.names;
        if goes {
            self.name_branch(ui, false);
            self.fill(ui);
        }
        goes
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, files, diff) = (&self.kit, &self.changes.files, &self.diff);
        let selected = self.selected.as_deref();
        self.files
            .update(ui, &mut |_| file_cells(kit), &mut |ui, cell| {
                if let Some(file) = files.get(cell.index) {
                    cell.state.index.set(cell.index);
                    let label = cell.state.show(ui, kit, file);
                    let is_open = selected == Some(&file.path[..]);
                    let color = match is_open {
                        true => kit.colors.resting,
                        false => Color::TRANSPARENT,
                    };
                    ui.set_bg(cell.node, color);
                    ui.set_access(cell.node, |a| {
                        a.label = Some(label);
                        a.selected = is_open;
                    });
                }
            });
        self.lines
            .update(ui, &mut |_| line_cells(kit), &mut |ui, cell| {
                if let Some(line) = diff.get(cell.index) {
                    cell.state.show(ui, kit, cell.node, line);
                }
            });
    }
}

impl FileCells {
    fn show(&self, ui: &mut Ui, kit: &Kit, file: &GitFile) -> String {
        let (name, below) = name_of(&file.path);
        ui.set_text(at(&self.name), name);
        ui.set_text(at(&self.below), below);
        show(ui, at(&self.below), Display::Block, !below.is_empty());
        let mark = mark_of(file);
        ui.set_text(at(&self.letter), mark.letter());
        ui.set_text_color(at(&self.letter), mark.color(&kit.colors));
        self.tick.label(ui, name);
        let state = ticked(file);
        self.tick.show(ui, kit, state);
        if state == Ticked::Partly {
            self.tick
                .help(ui, tr!("It changed again after it was ticked"));
        }
        let discard = match is_new(file) {
            true => tr!("Move “{name}” to {trash}", name = name, trash = trash()),
            false => tr!("Discard the changes in “{name}”", name = name),
        };
        ui.set_access(at(&self.discard), |a| a.label = Some(discard));
        show(ui, at(&self.discard), Display::Flex, can_discard(file));
        let label = format!("{}. {}", file.path, mark.words(false));
        ui.set_access(at(&self.press), |a| a.label = Some(label.clone()));
        label
    }
}

impl LineCells {
    fn show(&self, ui: &mut Ui, kit: &Kit, node: NodeId, line: &DiffLine) {
        let number = |number: Option<usize>| number.map_or(String::new(), |n| n.to_string());
        ui.set_text(at(&self.old), &number(line.old));
        ui.set_text(at(&self.new), &number(line.new));
        ui.set_text(at(&self.text), &shown(&line.text));
        let (text, bg) = match line.kind {
            DiffKind::Part => (kit.colors.dim, kit.colors.segment),
            DiffKind::Same => (kit.colors.text, Color::TRANSPARENT),
            DiffKind::Added => (kit.colors.text, kit.colors.good.opacity(0.14)),
            DiffKind::Removed => (kit.colors.text, kit.colors.danger.opacity(0.14)),
        };
        ui.set_text_color(at(&self.text), text);
        ui.set_bg(node, bg);
        let says = match line.kind {
            DiffKind::Added => tr!("Added: {line}", line = line.text),
            DiffKind::Removed => tr!("Removed: {line}", line = line.text),
            _ => line.text.clone(),
        };
        ui.set_access(node, |a| a.label = Some(says));
    }
}

fn is_conflict(file: &GitFile) -> bool {
    file.unstaged == Some(GitMark::Conflict)
}

fn is_new(file: &GitFile) -> bool {
    file.unstaged == Some(GitMark::New)
}

fn can_discard(file: &GitFile) -> bool {
    file.unstaged.is_some() && !is_conflict(file)
}

fn mark_of(file: &GitFile) -> GitMark {
    let mark = file.unstaged.filter(|mark| *mark != GitMark::Changed);
    mark.or(file.staged).unwrap_or(GitMark::Changed)
}

fn ticked(file: &GitFile) -> Ticked {
    match (file.staged, file.unstaged) {
        _ if is_conflict(file) => Ticked::No,
        (Some(_), None) => Ticked::Yes,
        (Some(_), Some(_)) => Ticked::Partly,
        (None, _) => Ticked::No,
    }
}

fn name_of(path: &str) -> (&str, &str) {
    let inside = path.strip_suffix('/').unwrap_or(path);
    let start = inside.rfind('/').map_or(0, |slash| slash + 1);
    (&path[start..], &path[..start])
}

fn shown(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\t' => shown.push_str("\u{a0}\u{a0}\u{a0}\u{a0}"),
            ' ' => shown.push('\u{a0}'),
            letter if letter.is_control() => shown.push('\u{fffd}'),
            letter => shown.push(letter),
        }
    }
    shown
}

fn file_cells(kit: &Kit) -> (El, FileCells) {
    let cells = FileCells {
        index: Row::default(),
        tick: Tick::default(),
        press: Slot::default(),
        letter: Slot::default(),
        name: Slot::default(),
        below: Slot::default(),
        discard: Slot::default(),
    };
    let send = |press: fn(Row) -> Press| Message::InUtility(press(cells.index.clone()));
    let press = kit
        .control("", send(Press::Open))
        .slot(&cells.press)
        .flex_1()
        .min_w_0()
        .h_full()
        .gap(9.)
        .hover_bg(Color::TRANSPARENT)
        .child(
            text("")
                .slot(&cells.letter)
                .w(12.)
                .flex_shrink_0()
                .text_size(SMALL)
                .font_weight(FONT_SEMIBOLD)
                .access_hidden(),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .child(line("").slot(&cells.name).access_hidden())
                .child(
                    line("")
                        .slot(&cells.below)
                        .text_size(SMALL)
                        .text_color(kit.colors.dim)
                        .access_hidden(),
                ),
        );
    let discard = kit
        .icon_button(Glyph::Undo, 15., "", send(Press::Discard))
        .slot(&cells.discard);
    let el = div()
        .role(Role::ListItem)
        .flex_row()
        .items_center()
        .pl(12.)
        .pr(6.)
        .gap(4.)
        .child(cells.tick.el(kit, "", send(Press::Tick)).flex_shrink_0())
        .child(press)
        .child(discard);
    (el, cells)
}

fn line_cells(kit: &Kit) -> (El, LineCells) {
    let cells = LineCells {
        old: Slot::default(),
        new: Slot::default(),
        text: Slot::default(),
    };
    let number = |slot: &Slot| {
        text("")
            .slot(slot)
            .w(44.)
            .flex_shrink_0()
            .whitespace_nowrap()
            .text_right()
            .text_color(kit.colors.dim)
            .access_hidden()
    };
    let el = div()
        .role(Role::ListItem)
        .flex_row()
        .items_center()
        .gap(6.)
        .pr(12.)
        .font_family(&MarkdownStyle::new(&kit.widgets).mono)
        .text_size(SMALL)
        .child(number(&cells.old))
        .child(number(&cells.new))
        .child(line("").slot(&cells.text).flex_1().pl(8.).access_hidden());
    (el, cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_a_name_and_the_folder_it_is_in() {
        assert_eq!(name_of("a"), ("a", ""));
        assert_eq!(name_of("one/two/a b"), ("a b", "one/two/"));
        assert_eq!(name_of("one/new/"), ("new/", "one/"));
    }

    #[test]
    fn a_line_keeps_its_room_and_shows_no_control_characters() {
        assert_eq!(
            shown("\ta \u{1b}"),
            "\u{a0}\u{a0}\u{a0}\u{a0}a\u{a0}\u{fffd}"
        );
    }
}
