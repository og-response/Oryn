use std::path::{Path, PathBuf};

use organza::Ui;
use oryn_words::{tr, translated};

use super::Window;
use super::jobs::can_change;
use super::pane::Pane;
use crate::changes::ChangesDialog;
use crate::compare::CompareDialog;
use crate::dialog::Dialog;
use crate::folder::{Open, Place, Travel};
use crate::history::HistoryDialog;
use crate::recent_dialog::RecentDialog;
use crate::replace::ReplaceDialog;
use crate::seal::{Locked, Solver};
use crate::seal_dialog::{SealDialog, UnsealDialog};
use crate::shelf_dialog::ShelfDialog;
use crate::space::SpaceDialog;
use crate::spares::{SparesDialog, What};
use crate::sums::{CheckDialog, SumsDialog, is_sum_list};
use crate::trash_dialog::TrashDialog;
use crate::utility::{Finding, Job, JobRequest, Press, Then, Utility, UtilityDialog};
use crate::view::Mode;
use crate::work::{FoundPath, ON_SERVER, Selected};
use crate::zip_dialog::UnlockDialog;

impl Window {
    pub(super) fn open_sums(&mut self, ui: &mut Ui) {
        let (kit, open) = (&self.parts.kit, self.pane.open());
        let files = open.files(open.chosen());
        let Some(mut paths) = files.paths() else {
            self.jobs.tell(translated(ON_SERVER).into());
            return self.show_status(ui);
        };
        let single = open.selection.single();
        let single = single.map(|entry| open.entries.get(entry as usize));
        let single = single.filter(|file| !file.folder);
        if single.is_some_and(|file| is_sum_list(file.name)) {
            let list = paths.remove(0);
            let (dialog, job) = CheckDialog::open(ui, kit, list);
            return self.open_utility(Box::new(dialog), job);
        }
        let (dialog, job) = SumsDialog::open(ui, kit, files, paths, single.is_some());
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_seal(&mut self, ui: &mut Ui) {
        let (files, folder) = self.sealing();
        let dialog = SealDialog::open(ui, &self.parts.kit, files, folder);
        self.open_utility(Box::new(dialog), None);
    }

    pub(super) fn open_unseal(&mut self, ui: &mut Ui) {
        let (files, folder) = self.sealing();
        let (dialog, job) = UnsealDialog::open(ui, &self.parts.kit, files, folder);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_unlock(&mut self, ui: &mut Ui, locked: Locked, solved: Solver) {
        let dialog = UnlockDialog::open(ui, &self.parts.kit, locked, solved);
        self.open_utility(Box::new(dialog), None);
    }

    fn sealing(&self) -> (Selected, PathBuf) {
        let files = self.pane.open().selected();
        let first = files.paths().and_then(|paths| paths.into_iter().next());
        let folder = first
            .as_deref()
            .and_then(Path::parent)
            .map(PathBuf::from)
            .unwrap_or_default();
        (files, folder)
    }

    pub(super) fn open_spares(&mut self, ui: &mut Ui, what: What) {
        let Some(path) = self.folder_here(ui) else {
            return;
        };
        let (kit, open) = (&self.parts.kit, self.pane.open());
        let folder = (open.label(), path);
        let (hidden, now) = (self.pane.view.hidden, open.now);
        let (dialog, job) = SparesDialog::open(ui, kit, what, folder, hidden, now);
        self.open_utility(Box::new(dialog), job);
    }

    /// The open folder. Without one on this computer it says why no tool can look into it.
    fn folder_here(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let open = self.pane.open();
        let folder = local_folder(open);
        if folder.is_none() {
            let words = match can_look(open) {
                true => translated(ON_SERVER),
                false => tr!("Open a folder to look in it"),
            };
            self.jobs.tell(words.into());
            self.show_status(ui);
        }
        folder
    }

    pub(super) fn open_space(&mut self, ui: &mut Ui) {
        if let Some(folder) = self.folder_here(ui) {
            let (dialog, job) = SpaceDialog::open(ui, &self.parts.kit, folder);
            self.open_utility(Box::new(dialog), job);
        }
    }

    pub(super) fn open_replace(&mut self, ui: &mut Ui) {
        if let Some(path) = self.folder_here(ui) {
            let (kit, open) = (&self.parts.kit, self.pane.open());
            let folder = (open.label(), path);
            let dialog = ReplaceDialog::open(ui, kit, folder, self.pane.view.hidden);
            self.jobs.dialog = Some(Dialog::Utility(UtilityDialog::new(Box::new(dialog))));
        }
    }

    pub(super) fn open_changes(&mut self, ui: &mut Ui) {
        let Some(folder) = self.folder_here(ui) else {
            return;
        };
        let (dialog, job) = ChangesDialog::open(ui, &self.parts.kit, folder);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_trash(&mut self, ui: &mut Ui) {
        let now = self.pane.open().now;
        let (dialog, job) = TrashDialog::open(ui, &self.parts.kit, now);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_recent(&mut self, ui: &mut Ui) {
        let now = self.pane.open().now;
        let (dialog, job) = RecentDialog::open(ui, &self.parts.kit, now);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_shelf(&mut self, ui: &mut Ui) {
        let (kit, open) = (&self.parts.kit, self.pane.open());
        let to = match open.path().local() {
            Some(folder) if can_change(open) => Ok((open.label().into(), folder)),
            None if can_change(open) => Err(tr!("Files cannot be put on a server yet")),
            _ => Err(tr!("Open a folder first, to put them there")),
        };
        let (dialog, job) = ShelfDialog::open(ui, kit, self.shelf.clone(), to);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn put_on_shelf(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let Some(files) = open.files(open.chosen()).paths() else {
            return self.say(ui, translated(ON_SERVER));
        };
        let added = self.shelf.add(files);
        self.jobs.tell(match added {
            0 => tr!("They are on the shelf already").into(),
            _ => tr!(
                "{count} item is on the shelf now",
                "{count} items are on the shelf now",
                count = self.shelf.len(),
            ),
        });
        self.show_shelf(ui);
        self.show_status(ui);
    }

    pub(super) fn show_shelf(&mut self, ui: &mut Ui) {
        self.set_places(ui, self.places.clone());
    }

    pub(super) fn open_history(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let file = open.files(open.chosen()).paths();
        let file = file.and_then(|files| files.into_iter().next());
        let name = single_file(open).filter(|_| open.git.is_some());
        let Some((name, file)) = name.zip(file) else {
            let words = tr!("Select one file of a Git repository first");
            self.jobs.tell(words.into());
            return self.show_status(ui);
        };
        let kit = &self.parts.kit;
        let (dialog, job) = HistoryDialog::open(ui, kit, name, file, open.now);
        self.open_utility(Box::new(dialog), job);
    }

    pub(super) fn open_compare(&mut self, ui: &mut Ui) {
        let Some(here) = self.folder_here(ui) else {
            return;
        };
        let (folders, now) = (self.two_folders(here), self.pane.open().now);
        let (dialog, job) = CompareDialog::open(ui, &self.parts.kit, folders, now);
        self.open_utility(Box::new(dialog), job);
    }

    fn two_folders(&self, here: PathBuf) -> [PathBuf; 2] {
        let Some(other) = self.other.as_ref().filter(|other| other.shown) else {
            return [here, PathBuf::new()];
        };
        let there = local_folder(other.open())
            .filter(|there| *there != here)
            .unwrap_or_default();
        match self.right {
            true => [there, here],
            false => [here, there],
        }
    }

    pub(super) fn count_folders(&mut self, ui: &mut Ui) {
        if self.folder_here(ui).is_none() {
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

    fn measured(&mut self, ticket: u32, finding: Finding) -> Option<Finding> {
        let mut panes = std::iter::once(&mut self.pane).chain(&mut self.other);
        let found = panes.find_map(|pane| {
            let mut tabs = pane.tabs.iter();
            let index = tabs.position(|tab| tab.open.measures.is_for(ticket))?;
            Some((index, pane))
        });
        let Some((index, pane)) = found else {
            return Some(finding);
        };
        let open = &mut pane.tabs[index].open;
        match finding {
            Finding::Measured(measured) => open.measures.take(measured),
            _ => open.measures.end(),
        }
        if index == pane.current {
            pane.files.tiles.renew(open.order.len());
        }
        None
    }

    fn counted(&mut self, ui: &mut Ui, ticket: u32, finding: Finding) {
        let Some(finding) = self.measured(ticket, finding) else {
            return;
        };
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

    pub(super) fn open_utility(&mut self, utility: Box<dyn Utility>, job: impl Into<Option<Job>>) {
        let mut dialog = UtilityDialog::new(utility);
        if let Some(job) = job.into() {
            self.lists.ticket += 1;
            self.jobs.job = Some(dialog.run(self.lists.ticket, job));
        }
        self.jobs.dialog = Some(Dialog::Utility(dialog));
    }

    pub(super) fn press_utility(&mut self, ui: &mut Ui, press: Press) {
        let Some(Dialog::Utility(dialog)) = &mut self.jobs.dialog else {
            return;
        };
        let then = dialog.press(ui, press);
        self.show_shelf(ui);
        self.go_on(ui, then);
    }

    pub(super) fn renew_utility(&mut self, ui: &mut Ui) {
        if let Some(Dialog::Utility(dialog)) = &mut self.jobs.dialog {
            let then = dialog.renew(ui);
            self.go_on(ui, then);
        }
    }

    pub(super) fn found_in_utility(
        &mut self,
        ui: &mut Ui,
        ticket: u32,
        found: &Result<FoundPath, String>,
    ) {
        if let Some(Dialog::Utility(dialog)) = &mut self.jobs.dialog {
            let found = found.as_ref().map(|found| found.folder.clone());
            let then = dialog.found(ui, ticket, found.map_err(String::clone));
            self.go_on(ui, then);
        }
    }

    fn go_on(&mut self, ui: &mut Ui, then: Then) {
        let Some(Dialog::Utility(dialog)) = &mut self.jobs.dialog else {
            return;
        };
        match then {
            Then::Stay => {}
            Then::Halt => dialog.halt(),
            Then::Run(job) => {
                self.lists.ticket += 1;
                self.jobs.job = Some(dialog.run(self.lists.ticket, job));
            }
            Then::Seek(field, seek) => {
                self.jobs.ticket += 1;
                dialog.seek(self.jobs.ticket, field);
                self.jobs.ask(seek.work(self.jobs.ticket));
            }
            Then::Ask(work) => self.jobs.ask(work),
            Then::Close(work) => {
                self.close_dialog(ui);
                work.into_iter().for_each(|work| self.jobs.ask(work));
                self.ask_next(ui);
            }
            Then::Show { folder, name } => {
                self.close_dialog(ui);
                let folder = Place::At(folder.into());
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
            Some(Dialog::Utility(dialog)) if dialog.is_for(ticket) => {
                let then = dialog.show(ui, finding);
                self.go_on(ui, then);
            }
            _ => self.counted(ui, ticket, finding),
        }
    }
}

pub(super) fn single_file(open: &Open) -> Option<&str> {
    let file = open.entries.get(open.selection.single()? as usize);
    let is_one = !file.folder && open.archive.is_none();
    is_one.then_some(file.name)
}

pub(super) fn can_look(open: &Open) -> bool {
    open.is_here() && open.takes_files()
}

fn local_folder(open: &Open) -> Option<PathBuf> {
    open.path().local().filter(|_| can_look(open))
}
