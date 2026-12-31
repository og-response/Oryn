use organza::Ui;
use oryn_words::tr;

use super::Window;
use super::pane::Pane;
use crate::compare::CompareDialog;
use crate::dialog::Dialog;
use crate::folder::{Open, Place, Travel};
use crate::space::SpaceDialog;
use crate::spares::{SparesDialog, What};
use crate::sums::{CheckDialog, SumsDialog, is_sum_list};
use crate::utility::{Finding, Job, JobRequest, Press, Then, Utility, UtilityDialog};
use crate::view::Mode;

impl Window {
    pub(super) fn open_sums(&mut self, ui: &mut Ui) {
        let (kit, open) = (&self.parts.kit, self.pane.open());
        let files = open.files(open.chosen());
        let single = open.selection.single();
        let single = single.map(|entry| open.entries.get(entry as usize));
        let single = single.filter(|file| !file.folder);
        if single.is_some_and(|file| is_sum_list(file.name)) {
            let list = files.paths().remove(0);
            let (dialog, job) = CheckDialog::open(ui, kit, list);
            return self.open_utility(Box::new(dialog), job);
        }
        let (dialog, job) = SumsDialog::open(ui, kit, files, single.is_some());
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_spares(&mut self, ui: &mut Ui, what: What) {
        if !self.is_in_folder(ui) {
            return;
        }
        let (kit, open) = (&self.parts.kit, self.pane.open());
        let folder = (open.label(), open.path().into());
        let (hidden, now) = (self.pane.view.hidden, open.now);
        let (dialog, job) = SparesDialog::open(ui, kit, what, folder, hidden, now);
        self.open_utility(Box::new(dialog), job);
    }

    fn is_in_folder(&mut self, ui: &mut Ui) -> bool {
        let is = can_look(self.pane.open());
        if !is {
            self.jobs.tell(tr!("Open a folder to look in it").into());
            self.show_status(ui);
        }
        is
    }

    pub(super) fn open_space(&mut self, ui: &mut Ui) {
        if self.is_in_folder(ui) {
            let folder = self.pane.open().path().into();
            let (dialog, job) = SpaceDialog::open(ui, &self.parts.kit, folder);
            self.open_utility(Box::new(dialog), job);
        }
    }

    pub(super) fn open_compare(&mut self, ui: &mut Ui) {
        if !self.is_in_folder(ui) {
            return;
        }
        let Some(sides) = self.two_folders() else {
            let words = tr!("Open a folder in each of the two panes to compare them");
            self.jobs.tell(words.into());
            return self.show_status(ui);
        };
        let (folders, now) = (sides.map(|open| open.path().into()), sides[0].now);
        let (dialog, job) = CompareDialog::open(ui, &self.parts.kit, folders, now);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn two_folders(&self) -> Option<[&Open; 2]> {
        let here = self.pane.open();
        let there = self.other.as_ref().filter(|other| other.shown)?.open();
        let sides = match self.right {
            true => [there, here],
            false => [here, there],
        };
        sides.iter().all(|open| can_look(open)).then_some(sides)
    }

    pub(super) fn count_folders(&mut self, ui: &mut Ui) {
        if !self.is_in_folder(ui) {
            return;
        }
        let sizes = &mut self.pane.open_mut().sizes;
        match sizes.is_counting() {
            true => sizes.halt(),
            false => sizes.want(),
        }
        self.pane.renew_sizes(ui, false);
    }

    pub(super) fn begin_counts(&mut self) {
        let always = self.settings.folder_sizes;
        let panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        for pane in panes.filter(|pane| pane.shown) {
            let always = always && pane.view.mode == Mode::List;
            let open = pane.open_mut();
            if can_look(open)
                && let Some(request) = open.begin_count(&mut self.lists.ticket, always)
            {
                self.jobs.counts.push_back(request);
                pane.files
                    .tiles
                    .renew(pane.tabs[pane.current].open.order.len());
            }
        }
    }

    fn counted(&mut self, ui: &mut Ui, ticket: u32, finding: Finding) {
        let ends = matches!(finding, Finding::Done { .. } | Finding::Failed(_));
        let counts = |pane: &Pane| {
            let mut tabs = pane.tabs.iter();
            tabs.position(|tab| tab.open.sizes.is_for(ticket))
        };
        let panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        let found = panes
            .enumerate()
            .find_map(|(i, pane)| Some((i == 0, counts(pane)?, pane)));
        let Some((active, index, pane)) = found else {
            return;
        };
        let sizes = &mut pane.tabs[index].open.sizes;
        match finding {
            Finding::Weighed(weights) => sizes.take(weights),
            _ if ends => sizes.end(),
            _ => {}
        }
        if index == pane.current {
            pane.renew_sizes(ui, ends);
            if ends && active {
                self.show_selection(ui);
            }
        }
    }

    fn open_utility(&mut self, utility: Box<dyn Utility>, job: Job) {
        let mut dialog = UtilityDialog::new(utility);
        self.lists.ticket += 1;
        self.jobs.job = Some(dialog.run(self.lists.ticket, job));
        self.jobs.dialog = Some(Dialog::Utility(dialog));
    }

    pub(super) fn press_utility(&mut self, ui: &mut Ui, press: Press) {
        let Some(Dialog::Utility(dialog)) = &mut self.jobs.dialog else {
            return;
        };
        match dialog.press(ui, press) {
            Then::Stay => {}
            Then::Run(job) => {
                self.lists.ticket += 1;
                self.jobs.job = Some(dialog.run(self.lists.ticket, job));
            }
            Then::Ask(work) => self.jobs.ask(work),
            Then::Close(work) => {
                self.close_dialog(ui);
                work.into_iter().for_each(|work| self.jobs.ask(work));
                self.ask_next(ui);
            }
            Then::Show { folder, name } => {
                self.close_dialog(ui);
                let folder = Place::At(folder.to_string_lossy().into());
                if name.is_some() {
                    self.ask_for(folder, Travel::To);
                    self.pane.tab_mut().picks = name;
                } else {
                    self.go_to(ui, folder);
                }
                self.ask_next(ui);
            }
        }
    }

    pub fn next_job(&mut self) -> Option<JobRequest> {
        self.jobs
            .job
            .take()
            .or_else(|| self.jobs.counts.pop_front())
    }

    pub fn finding(&mut self, ui: &mut Ui, ticket: u32, finding: Finding) {
        self.hear(ui);
        match &mut self.jobs.dialog {
            Some(Dialog::Utility(dialog)) if dialog.is_for(ticket) => dialog.show(ui, finding),
            _ => self.counted(ui, ticket, finding),
        }
    }
}

pub(super) fn can_look(open: &Open) -> bool {
    open.is_here() && open.takes_files()
}
