use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use organza::style::Display;
use organza::{Color, El, FONT_SEMIBOLD, Slot, Ui, text};
use oryn_words::tr;

use crate::kit::{SMALL, at, show};
use crate::theme::Palette;

const LOWER: f32 = 1.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitMark {
    New,
    Added,
    Changed,
    Deleted,
    Conflict,
}

impl GitMark {
    pub(crate) fn letter(self) -> &'static str {
        match self {
            GitMark::New => "?",
            GitMark::Added => "A",
            GitMark::Changed => "M",
            GitMark::Deleted => "D",
            GitMark::Conflict => "!",
        }
    }

    pub(crate) fn color(self, colors: &Palette) -> Color {
        match self {
            GitMark::New | GitMark::Added => colors.good,
            GitMark::Changed => colors.accent,
            GitMark::Deleted | GitMark::Conflict => colors.danger,
        }
    }

    pub(crate) fn words(self, folder: bool) -> &'static str {
        match (self, folder) {
            (GitMark::New, _) => tr!("Git: not tracked"),
            (GitMark::Added, _) => tr!("Git: added"),
            (GitMark::Changed, false) => tr!("Git: changed"),
            (GitMark::Changed, true) => tr!("Git: changes inside"),
            (GitMark::Deleted, _) => tr!("Git: deleted"),
            (GitMark::Conflict, _) => tr!("Git: conflict"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitHead {
    pub branch: String,
    pub detached: bool,
    pub first: bool,
    pub upstream: bool,
    pub ahead: usize,
    pub behind: usize,
}

impl GitHead {
    pub(crate) fn words(&self) -> String {
        let counts = [(self.ahead, "↑"), (self.behind, "↓")];
        let counts = counts.into_iter().filter(|(count, _)| *count > 0);
        counts.fold(self.branch.clone(), |words, (count, arrow)| {
            format!("{words} {arrow}{count}")
        })
    }

    pub(crate) fn says(&self) -> String {
        let mut says = vec![match self.detached {
            true => tr!("Git commit {commit}, on no branch", commit = self.branch),
            false => tr!("Git branch {branch}", branch = self.branch),
        }];
        if self.ahead > 0 {
            says.push(tr!(
                "{count} commit to push",
                "{count} commits to push",
                count = self.ahead,
            ));
        }
        if self.behind > 0 {
            says.push(tr!(
                "{count} commit to pull",
                "{count} commits to pull",
                count = self.behind,
            ));
        }
        says.join(", ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitFile {
    pub path: String,
    pub staged: Option<GitMark>,
    pub unstaged: Option<GitMark>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitChanges {
    pub top: PathBuf,
    pub head: GitHead,
    pub branches: Vec<String>,
    pub files: Vec<GitFile>,
    pub left_out: usize,
    pub more: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Part,
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitDiff {
    pub lines: Vec<DiffLine>,
    pub binary: bool,
    pub more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitCommit {
    pub id: String,
    pub author: String,
    pub time: i64,
    pub subject: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitPast {
    pub open: GitDiff,
    pub commits: Vec<GitCommit>,
    pub more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitLines {
    pub commits: Vec<Option<GitCommit>>,
    pub lines: Vec<(usize, String)>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PastAct {
    Commits,
    Change(GitCommit),
    Lines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitAct {
    Look,
    Diff {
        path: String,
        new: bool,
        first: bool,
    },
    Stage(Vec<String>),
    Unstage(Vec<String>),
    Discard(String),
    Commit(String),
    Switch {
        branch: String,
        create: bool,
    },
    Pull,
    Push {
        upstream: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitState {
    pub head: GitHead,
    pub marks: HashMap<String, GitMark>,
    pub all_new: bool,
    pub ignored: HashSet<String>,
}

impl GitState {
    pub(crate) fn mark(&self, name: &str) -> Option<GitMark> {
        let is_new = self.all_new && !self.ignored.contains(name);
        let all = is_new.then_some(GitMark::New);
        self.marks.get(name).copied().or(all)
    }
}

#[derive(Default)]
pub(crate) struct Letter {
    slot: Slot,
}

impl Letter {
    pub fn el(&self) -> El {
        text("")
            .slot(&self.slot)
            .flex_shrink_0()
            .text_size(SMALL)
            .font_weight(FONT_SEMIBOLD)
            .relative()
            .top(LOWER)
            .access_hidden()
            .hidden()
    }

    pub fn show(&self, ui: &mut Ui, mark: Option<GitMark>, colors: &Palette) {
        let node = at(&self.slot);
        if let Some(mark) = mark {
            ui.set_text(node, mark.letter());
            ui.set_text_color(node, mark.color(colors));
        }
        show(ui, node, Display::Block, mark.is_some());
    }
}
