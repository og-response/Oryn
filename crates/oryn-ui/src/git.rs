use std::collections::{HashMap, HashSet};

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
    fn letter(self) -> &'static str {
        match self {
            GitMark::New => "?",
            GitMark::Added => "A",
            GitMark::Changed => "M",
            GitMark::Deleted => "D",
            GitMark::Conflict => "!",
        }
    }

    fn color(self, colors: &Palette) -> Color {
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
pub struct GitState {
    pub branch: String,
    pub detached: bool,
    pub ahead: usize,
    pub behind: usize,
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
