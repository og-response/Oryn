use organza::Ui;
use oryn_words::tr;

use super::Window;
use crate::dialog::Dialog;
use crate::spares::{SparesDialog, What};
use crate::sums::{CheckDialog, SumsDialog, is_sum_list};
use crate::utility::{Finding, Job, JobRequest, Press, Then, Utility, UtilityDialog};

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
        let (kit, open) = (&self.parts.kit, self.pane.open());
        if !open.is_here() || !open.is_folder() || open.is_results() {
            self.jobs.tell(tr!("Open a folder to look in it").into());
            return self.show_status(ui);
        }
        let folder = (open.label(), open.path().into());
        let (hidden, now) = (self.pane.view.hidden, open.now);
        let (dialog, job) = SparesDialog::open(ui, kit, what, folder, hidden, now);
        self.open_utility(Box::new(dialog), job);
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
        }
    }

    pub fn next_job(&mut self) -> Option<JobRequest> {
        self.jobs.job.take()
    }

    pub fn finding(&mut self, ui: &mut Ui, ticket: u32, finding: Finding) {
        self.hear(ui);
        if let Some(Dialog::Utility(dialog)) = &mut self.jobs.dialog {
            dialog.show(ui, ticket, finding);
        }
    }
}
