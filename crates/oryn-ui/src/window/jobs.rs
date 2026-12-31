//! What the user has done, mostly with the selected files. The window asks the
//! host for it and shows how it goes.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use organza::{NodeId, Ui};
use organza_files::local_time;
use oryn_words::{later, tr, translated};

use super::closed::Run;
use super::utility::single_file;
use super::{Kit, Window};
use crate::clash::ClashDialog;
use crate::date::DateDialog;
use crate::delete::DeleteDialog;
use crate::dialog::{self, Dialog};
use crate::folder::{Open, Place};
use crate::kind::{archive_stem, is_app};
use crate::message::Message;
use crate::names::{NameDialog, Taken, split};
use crate::open_with::OpenWithDialog;
use crate::pack::{self, PackDialog, Packing};
use crate::parts::{SplitDialog, is_first_part};
use crate::path_form::PathForm;
use crate::properties::ExamineRequest;
use crate::remake::{RemakeDialog, can_remake};
use crate::rename::RenameDialog;
use crate::rights::RightsPart;
use crate::seal::is_sealed;
use crate::seal::{Locked, Solver};
use crate::search::{Search, SearchDialog};
use crate::send::SendDialog;
use crate::settings::Removal;
use crate::spares::What;
use crate::status::Offers;
use crate::troubles::TroublesDialog;
use crate::utility::{JobRequest, Press};
use crate::work::{Again, Clashes, FoundPath, Outcome, Running, Selected, Troubles, Work};
use crate::works_dialog::WorksDialog;
use crate::zip_dialog::LockDialog;

/// The most files that open at once: each may bring a window.
const OPEN: usize = 20;
pub(super) const IN_ARCHIVE: &str =
    later!("This does not work in an archive. Copy the files out first");

/// The work that the window asks for, and what there is to say about it.
#[derive(Default)]
pub(super) struct Jobs {
    asked: std::collections::VecDeque<Work>,
    /// What the host is at.
    doing: Option<String>,
    paused: bool,
    works: Vec<Running>,
    /// What there is to say besides, until the user goes on. It stands above
    /// the work that goes on.
    said: Option<String>,
    /// How the last thing went, until the user goes on.
    done: Option<Outcome>,
    /// What the button Undo takes back.
    undo: Option<u64>,
    again: Option<Again>,
    /// What the button Show all lists.
    troubles: Troubles,
    /// The new files, to select once their folder is listed with them.
    made: Option<Selected>,
    pub dialog: Option<Dialog>,
    /// The number of the last folder that the host was to look for, or of the
    /// last search.
    pub ticket: u32,
    pub target: Option<u32>,
    pub runs: Vec<Run>,
    /// A question of the host that waits for the dialog to close.
    clashes: Option<Clashes>,
    locked: Option<(Locked, Solver)>,
    /// The question whether to quit, which stands above any other dialog.
    quit: Option<NodeId>,
    /// What the button for the update of Oryn says, while there is one.
    update: Option<String>,
    /// What Properties asks the host.
    pub examine: Option<ExamineRequest>,
    pub job: Option<JobRequest>,
    pub counts: std::collections::VecDeque<JobRequest>,
}

impl Jobs {
    /// The user has gone on. Returns whether there was something to say till now.
    pub fn go_on(&mut self) -> bool {
        self.made = None;
        let said = self.said.take().is_some();
        self.done.take().is_some() || said
    }

    /// What the row at the bottom says about it, and the button for it.
    pub fn say(&self) -> Option<(Cow<'_, str>, Offers)> {
        let done = self.done.as_ref().map(|done| &done.words);
        let words = match (&self.said, done, &self.doing) {
            (None, Some(done), Some(doing)) => format!("{done}. {doing}").into(),
            (said, done, doing) => said.as_ref().or(doing.as_ref()).or(done)?.into(),
        };
        Some((words, self.offers(false)))
    }

    /// The buttons in that row. Other words may stand there, so that these are `hidden`.
    pub fn offers(&self, hidden: bool) -> Offers {
        let done = self.done.as_ref().filter(|_| self.said.is_none());
        // The words tell of a single one.
        let told = if hidden { 0 } else { 1 };
        Offers {
            stop: self.doing.is_some(),
            works: self.works.len() > 1,
            pause: self.doing.is_some() && !self.paused && self.works.len() < 2,
            go_on: self.doing.is_some() && self.paused && self.works.len() < 2,
            again: !hidden && done.is_some() && self.again.is_some(),
            undo: !hidden && done.is_some_and(|done| done.undo.is_some()),
            troubles: done.is_some() && self.troubles.count > told,
        }
    }

    pub fn ask(&mut self, work: Work) {
        self.asked.push_back(work);
    }

    pub fn tell(&mut self, words: String) {
        self.done = None;
        self.said = Some(words);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    Work,
    Program,
}

impl Window {
    /// The next thing to do.
    pub fn next_work(&mut self) -> Option<Work> {
        self.jobs.asked.pop_front()
    }

    /// Says what the host is at, such as "Copying 3 items to Work, 45%". It
    /// stands until [`Window::worked`], with a button that stops it.
    pub fn working(&mut self, ui: &mut Ui, words: impl Into<String>) {
        self.jobs.doing = Some(words.into());
        self.jobs.paused = false;
        self.show_status(ui);
    }

    pub fn set_works(&mut self, ui: &mut Ui, works: Vec<Running>) {
        self.jobs.works = works;
        if self.jobs.works.is_empty() {
            self.close_works(ui);
        } else if let Some(Dialog::Works(dialog)) = &mut self.jobs.dialog {
            dialog.show(ui, &self.jobs.works);
        }
        self.show_status(ui);
    }

    fn close_works(&mut self, ui: &mut Ui) {
        if matches!(self.jobs.dialog, Some(Dialog::Works(_))) {
            self.close_dialog(ui);
            self.ask_next(ui);
        }
    }

    pub fn paused(&mut self, ui: &mut Ui, words: impl Into<String>) {
        self.jobs.doing = Some(words.into());
        self.jobs.paused = true;
        self.show_status(ui);
    }

    /// Says how something went that the user asked for.
    pub fn worked(&mut self, ui: &mut Ui, mut outcome: Outcome) {
        // What the user did so far came before it.
        self.hear(ui);
        if let Some(said) = self.jobs.said.take() {
            outcome.words = format!("{}. {said}", outcome.words);
        }
        self.jobs.doing = None;
        self.jobs.made = outcome.made.clone();
        self.jobs.undo = outcome.undo;
        self.follow(&std::mem::take(&mut outcome.went));
        self.jobs.again = outcome.again.take();
        self.jobs.troubles = std::mem::take(&mut outcome.troubles);
        self.jobs.done = Some(outcome);
        self.list_made();
        self.show_status(ui);
        self.renew_utility(ui);
    }

    /// Says something in the row at the bottom that is no end of any work.
    pub fn say(&mut self, ui: &mut Ui, words: impl Into<String>) {
        self.hear(ui);
        self.jobs.tell(words.into());
        self.show_status(ui);
    }

    /// Asks the user what to do with files whose names are taken. The answer
    /// is [`Work::Settle`].
    pub fn ask(&mut self, ui: &mut Ui, clashes: Clashes) {
        self.hear(ui);
        self.jobs.clashes = Some(clashes);
        self.close_works(ui);
        self.ask_next(ui);
    }

    pub fn ask_password(&mut self, ui: &mut Ui, locked: Locked, solved: Solver) {
        self.hear(ui);
        self.jobs.locked = Some((locked, solved));
        self.ask_next(ui);
    }

    pub fn ask_no_password(&mut self) {
        self.jobs.locked = None;
        self.jobs.dialog = None;
    }

    /// Asks whether to quit although the host is at something. The answer is
    /// [`Work::Quit`], or nothing. Returns false when the question is open already.
    pub fn ask_to_quit(&mut self, ui: &mut Ui, what: Unfinished) -> bool {
        self.hear(ui);
        if self.jobs.quit.is_some() {
            return false;
        }
        self.jobs.quit = Some(dialog::ask_to_quit(ui, &self.parts.kit, what));
        true
    }

    fn close_quit(&mut self, ui: &mut Ui) -> bool {
        let quit = self.jobs.quit.take();
        quit.inspect(|&quit| ui.close_overlay(quit)).is_some()
    }

    /// Shows a button for the update of Oryn, such as "Update to 1.2.3", or
    /// none. A press on it is [`Work::Update`].
    pub fn offer_update(&mut self, ui: &mut Ui, word: Option<String>) {
        self.jobs.update = word;
        self.show_update(ui);
    }

    pub(super) fn show_update(&self, ui: &mut Ui) {
        let word = self.jobs.update.as_deref();
        self.parts.status.offer_update(ui, word);
    }

    /// Opens the question of the host unless another dialog is open.
    pub(super) fn ask_next(&mut self, ui: &mut Ui) {
        if self.has_dialog() || self.is_editing() {
            return;
        }
        if let Some(clashes) = self.jobs.clashes.take() {
            self.close_overlays(ui);
            let now = self.pane.open().now;
            let dialog = ClashDialog::open(ui, &self.parts.kit, clashes, now);
            self.jobs.dialog = Some(Dialog::Clash(dialog));
        } else if let Some((locked, solved)) = self.jobs.locked.take()
            && solved.is_awaited()
        {
            if self.quick.is_none() {
                self.close_overlays(ui);
            }
            self.open_unlock(ui, locked, solved);
        }
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.jobs.dialog.is_some() || self.jobs.quit.is_some()
    }

    /// Closes all dialogs and does nothing of what they are for.
    pub(super) fn cancel_all(&mut self, ui: &mut Ui) {
        self.close_quit(ui);
        if let Some(dialog) = &mut self.jobs.dialog {
            dialog.goes_back(ui);
        }
        self.cancel(ui);
    }

    /// Closes the dialog in front and does nothing of what it is for.
    pub(super) fn cancel(&mut self, ui: &mut Ui) {
        if self.close_quit(ui) {
            return self.ask_next(ui);
        }
        if let Some(dialog) = &mut self.jobs.dialog
            && dialog.goes_back(ui)
        {
            return;
        }
        match self.close_dialog(ui) {
            Some(Dialog::Clash(_)) => self.jobs.asked.push_back(Work::Settle(None)),
            Some(Dialog::Unsaved(_)) => self.keep_editing(ui),
            Some(Dialog::Save(dialog)) => self.search_not_named(ui, dialog),
            _ => {}
        }
        self.ask_next(ui);
    }

    pub(super) fn close_dialog(&mut self, ui: &mut Ui) -> Option<Dialog> {
        let dialog = self.jobs.dialog.take()?;
        ui.close_overlay(dialog.node());
        Some(dialog)
    }

    pub(super) fn settle_dialog(&mut self, ui: &mut Ui) {
        if let Some(dialog) = &mut self.jobs.dialog {
            dialog.settle(ui);
        }
    }

    pub(super) fn refuses(&mut self, ui: &mut Ui, message: &Message) -> bool {
        let refuses = self.pane.open().archive.is_some() && !message.works_in_archive();
        if refuses {
            self.jobs.tell(translated(IN_ARCHIVE).into());
            self.show_status(ui);
        }
        refuses
    }

    /// Has the host do what a message says.
    pub(super) fn work(&mut self, ui: &mut Ui, message: Message) {
        let open = self.pane.open();
        let count = open.selection.count();
        let some = count > 0;
        let work = match message {
            Message::Open => return self.open_selected(ui),
            Message::NewFolder | Message::NewFile | Message::Paste { .. } if !open.is_folder() => {
                self.jobs.tell(tr!("Files cannot be put here").into());
                return self.show_status(ui);
            }
            Message::ShowInFolder => return self.show_in_folder(ui),
            Message::OpenSearch => return self.ask_what(ui),
            Message::ListAll => return self.list_all(),
            Message::Run(name) => return self.run(ui, name),
            Message::StopProgram(number) => Work::StopRun(number),
            Message::ForgetFolders => Work::ForgetFolders,
            Message::NewFolder => return self.name_new(ui, NameDialog::new_folder),
            Message::NewFile => return self.name_new(ui, NameDialog::new_file),
            Message::CopyPath(form) => return self.copy_path(ui, form),
            Message::MakeLinks if some => Work::Link(open.selected()),
            Message::ShowTarget => return self.ask_target(ui),
            Message::AskDate if some => return self.ask_date(ui),
            Message::OpenWith => return self.ask_program(ui),
            Message::OpenInEditor => match plain_files(open).collect::<Vec<_>>() {
                files if files.is_empty() || !self.can(&message) => return,
                files => Work::OpenInEditor(files),
            },
            Message::CopyContents => match plain_files(open).collect::<Vec<_>>() {
                files if files.is_empty() => return,
                files => Work::CopyContents(files),
            },
            Message::PasteAsFile if can_change(open) => Work::PasteAsFile(open.path().into()),
            Message::Gather if some => return self.name_gathering(ui),
            Message::Duplicate if some => {
                let files = open.selected();
                if files.folder.is_empty() {
                    return self.say_one_folder(
                        ui,
                        tr!("Only files of one folder can be duplicated together"),
                    );
                }
                let to = files.folder.clone().into();
                Work::Send {
                    files,
                    moves: false,
                    to,
                }
            }
            Message::Rename => return self.rename_selected(ui),
            Message::Copy { moves } if some => {
                let words = if moves {
                    tr!(
                        "{count} item is ready to move",
                        "{count} items are ready to move",
                        count = count,
                    )
                } else {
                    tr!(
                        "{count} item is ready to paste",
                        "{count} items are ready to paste",
                        count = count,
                    )
                };
                self.jobs.tell(words);
                let files = open.selected();
                Work::Copy { files, moves }
            }
            Message::Paste { moves } if can_change(open) => Work::Paste {
                folder: open.path().into(),
                moves,
            },
            Message::Send { moves } if some => return self.ask_where(ui, moves),
            Message::CompareFiles => match self.two_files() {
                Some(files) => Work::Compare(files),
                None => return,
            },
            Message::Extract if are_archives(open) => Work::Extract(open.selected()),
            Message::Compress if some => match self.packs() {
                Some((files, stem)) => Work::Compress {
                    files,
                    name: pack::whole(&stem, Packing::default().format),
                    packing: Packing::default(),
                    password: None,
                },
                None => {
                    return self.say_one_folder(
                        ui,
                        tr!("Only files of one folder can be compressed together"),
                    );
                }
            },
            Message::CompressAs if some => return self.ask_how(ui),
            Message::CompressLocked if some => return self.ask_password_for_zip(ui),
            Message::Encrypt if some => return self.open_seal(ui),
            Message::Decrypt if are_sealed(open) => return self.open_unseal(ui),
            Message::SplitFile => return self.ask_size(ui),
            Message::RemakePictures => return self.ask_shape(ui),
            Message::JoinFiles => return self.join_parts(ui),
            Message::Trash if some => match self.settings.removal {
                Removal::Trash => Work::Trash(open.selected()),
                Removal::AskThenTrash => return self.ask_to_trash(ui),
                Removal::ForGood => return self.ask_to_delete(ui),
            },
            Message::Delete if some => return self.ask_to_delete(ui),
            Message::Properties if some => return self.open_properties(ui),
            Message::Checksums if some => return self.open_sums(ui),
            Message::FindDuplicates => return self.open_spares(ui, What::Copies),
            Message::FindEmptyFolders => return self.open_spares(ui, What::Empty),
            Message::DiskSpace => return self.open_space(ui),
            Message::CompareFolders => return self.open_compare(ui),
            Message::OpenTrash => return self.open_trash(ui),
            Message::OpenRecent => return self.open_recent(ui),
            Message::OpenGit => return self.open_changes(ui),
            Message::OpenHistory => return self.open_history(ui),
            Message::ReplaceText => return self.open_replace(ui),
            Message::CountFolders => return self.count_folders(ui),
            Message::InUtility(press) => return self.press_utility(ui, press),
            Message::ShowTroubles => return self.list_troubles(ui),
            Message::Undo => Work::Undo(None),
            Message::Redo => Work::Redo,
            Message::UndoThis => Work::Undo(self.jobs.undo),
            Message::Stop => Work::Stop,
            Message::PauseWork(job, on) => Work::PauseWork(job, on),
            Message::StopWork(job) => Work::StopWork(job),
            Message::ShowWorks => return self.list_works(ui),
            Message::Pause(on) => Work::Pause(on),
            Message::TryAgain => match self.jobs.again.take() {
                Some(again) => Work::Again(again),
                None => return,
            },
            Message::Update => Work::Update,
            Message::Confirm => return self.confirm(ui),
            Message::Cancel => return self.cancel(ui),
            message => return self.change_dialog(ui, message),
        };
        self.jobs.asked.push_back(work);
        self.show_status(ui);
    }

    /// The two files to compare, the left one first: those that are selected in
    /// the active pane, or the one there and the one in the pane beside it.
    pub(super) fn two_files(&self) -> Option<[Place; 2]> {
        let open = self.pane.open();
        let mut here = open.chosen().take(3);
        let first = file(open, here.next()?)?;
        let second = match (here.next(), here.next()) {
            (Some(second), None) => return Some([first, file(open, second)?]),
            (None, _) => self.other.as_ref().filter(|other| other.shown)?.open(),
            _ => return None,
        };
        let second = file(second, second.selection.single()?)?;
        Some(if self.right {
            [second, first]
        } else {
            [first, second]
        })
    }

    /// The folder of the other pane, if it is on the screen and can be used. One
    /// that is still opening is the folder that it was asked for.
    pub(super) fn beside_folder(&self) -> Option<&str> {
        let other = self.other.as_ref().filter(|other| other.shown)?;
        other.tab().target()
    }

    /// Goes to the selected folder, or has the selected files opened.
    pub(super) fn open_selected(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let single = open.selection.single();
        if let Some(place) = single.and_then(|entry| super::entered(open, entry)) {
            return self.go_to(ui, place);
        }
        if single.is_some() && self.can(&Message::Decrypt) {
            return self.open_unseal(ui);
        }
        let files = open.chosen().filter(|&entry| opens(open, entry));
        let files: Vec<u32> = files.collect();
        match files.len() {
            0 if open.selection.count() > 0 => {
                self.jobs.tell(tr!("Folders open one at a time").into());
                self.show_status(ui);
            }
            0 => {}
            1..=OPEN => self
                .jobs
                .asked
                .extend(by_folder(open, &files).map(Work::Open)),
            _ => {
                self.jobs
                    .tell(tr!("At most {most} files open at once", most = OPEN));
                self.show_status(ui);
            }
        }
    }

    /// Goes to the folder that the selected result is in, and selects it there.
    fn show_in_folder(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        if !open.is_results() {
            return;
        }
        match open.selection.single() {
            Some(entry) => {
                let (name, parent) = (name(open, entry), open.parent(entry).into());
                self.open_beside_results(ui, Place::At(parent), Some(name));
            }
            None => {
                self.jobs
                    .tell(tr!("Select one file to show it in its folder").into());
                self.show_status(ui);
            }
        }
    }

    /// Asks what to search for below the open folder. In results it is the search
    /// that found them, to change it.
    fn ask_what(&mut self, ui: &mut Ui) {
        // The path comes back, if one was typed.
        self.close_path(ui);
        let open = self.pane.open();
        if !open.is_here() {
            return;
        }
        if !open.is_folder() && !open.is_results() {
            self.jobs.tell(tr!("Open a folder to search in it").into());
            return self.show_status(ui);
        }
        let search = match &open.results {
            Some(results) => Search {
                all: false,
                ..results.search.clone()
            },
            None => Search {
                folder: open.path().into(),
                hidden: self.pane.view.hidden,
                ..Search::default()
            },
        };
        let dialog = SearchDialog::open(ui, &self.parts.kit, open.trail.clone(), search, None);
        self.jobs.dialog = Some(Dialog::Search(dialog));
    }

    /// Brings the answer to a [`Work::Search`]: the time now, in seconds since
    /// 1970 in UTC, if the search has begun, or why it cannot be done.
    pub fn search_begins(&mut self, ui: &mut Ui, ticket: u32, begins: Result<i64, String>) {
        self.hear(ui);
        let Some(Dialog::Search(dialog)) = &mut self.jobs.dialog else {
            return self.known_search_begins(ui, ticket, begins);
        };
        if dialog.waits.take_if(|waits| *waits == ticket).is_none() {
            return self.known_search_begins(ui, ticket, begins);
        }
        match begins {
            Ok(now) => {
                let trail = std::mem::take(&mut dialog.trail);
                let search = dialog.search.clone();
                self.close_dialog(ui);
                self.make_room(ui, None);
                self.show_results(ui, ticket, trail, search, now);
                self.ask_next(ui);
            }
            Err(why) => dialog.show(ui, Some(&why)),
        }
    }

    fn name_new(&mut self, ui: &mut Ui, ask: fn(&mut Ui, &Kit, &str, Taken) -> NameDialog) {
        let open = self.pane.open();
        if can_change(open) {
            let taken = Taken::new(&open.entries, self.pane.view.hidden, |_| false);
            let dialog = ask(ui, &self.parts.kit, open.path(), taken);
            self.jobs.dialog = Some(Dialog::Name(dialog));
        }
    }

    fn copy_path(&mut self, ui: &mut Ui, form: PathForm) {
        if !self.can(&Message::CopyPath(form)) {
            return;
        }
        let open = self.pane.open();
        let mut files: Vec<_> = open
            .chosen()
            .map(|entry| {
                let folder = open.entries.get(entry as usize).folder;
                (open.place_of(entry).path(), folder)
            })
            .collect();
        if files.is_empty() {
            files.push((open.path().into(), true));
        }
        ui.copy_text(&form.all(&files, self.beside_folder().map(Path::new)));
        self.jobs.tell(form.words(files.len()));
        self.show_status(ui);
    }

    fn ask_program(&mut self, ui: &mut Ui) {
        if !self.can(&Message::OpenWith) {
            return;
        }
        let files: Vec<_> = plain_files(self.pane.open()).collect();
        let recent = self.settings.openers.clone();
        let dialog = OpenWithDialog::open(ui, &self.parts.kit, files, recent);
        self.jobs.dialog = Some(Dialog::OpenWith(dialog));
    }

    fn ask_date(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let dates = open
            .chosen()
            .map(|entry| open.entries.get(entry as usize).modified);
        let newest = dates.max().filter(|&date| date != 0);
        let start = newest.map_or(open.now, local_time);
        let dialog = DateDialog::open(ui, &self.parts.kit, open.selected(), start);
        self.jobs.dialog = Some(Dialog::Date(dialog));
    }

    fn ask_target(&mut self, ui: &mut Ui) {
        let Some(link) = single_link(self.pane.open()) else {
            return;
        };
        self.jobs.ticket += 1;
        self.jobs.target = Some(self.jobs.ticket);
        self.jobs.ask(Work::FindTarget {
            ticket: self.jobs.ticket,
            link,
        });
        self.show_status(ui);
    }

    fn found_target(&mut self, ui: &mut Ui, ticket: u32, found: &Result<FoundPath, String>) {
        if self.jobs.target.take_if(|own| *own == ticket).is_none() {
            return;
        }
        match found {
            Ok(found) => self.open_found(ui, found),
            Err(why) => {
                self.jobs.tell(why.clone());
                self.show_status(ui);
            }
        }
    }

    fn name_gathering(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let files = open.selected();
        if files.folder.is_empty() {
            return self.say_one_folder(ui, tr!("Only files of one folder can go into a new one"));
        }
        let elsewhere = |entry| open.parent(entry) != files.folder;
        let taken = Taken::new(&open.entries, self.pane.view.hidden, elsewhere);
        let chosen = open.chosen().map(|entry| open.entries.get(entry as usize));
        let stems: Vec<_> = chosen.map(|file| split(file.name, file.folder).0).collect();
        let dialog = NameDialog::gather(ui, &self.parts.kit, files, &stems, taken);
        self.jobs.dialog = Some(Dialog::Name(dialog));
    }

    fn rename_selected(&mut self, ui: &mut Ui) {
        let (open, kit) = (self.pane.open(), &self.parts.kit);
        let hidden = self.pane.view.hidden;
        self.jobs.dialog = match open.selection.single() {
            Some(entry) => {
                let old = open.entries.get(entry as usize);
                let folder = open.parent(entry);
                let goes = |other| other == entry || open.parent(other) != folder;
                let taken = Taken::new(&open.entries, hidden, goes);
                let dialog = NameDialog::rename(ui, kit, folder, old.name, old.folder, taken);
                Some(Dialog::Name(dialog))
            }
            None if open.selection.count() > 0 => {
                Some(Dialog::Rename(RenameDialog::open(ui, kit, open, hidden)))
            }
            None => None,
        };
    }

    fn say_one_folder(&mut self, ui: &mut Ui, words: &str) {
        self.jobs.tell(words.into());
        self.show_status(ui);
    }

    fn packs(&self) -> Option<(Selected, String)> {
        let open = self.pane.open();
        let files = open.selected();
        let single = open.selection.single();
        let single = single.map(|entry| open.entries.get(entry as usize));
        let stem = pack::stem(single.map(|file| (file.name, file.folder)));
        (!files.folder.is_empty()).then_some((files, stem))
    }

    fn packing(&mut self, ui: &mut Ui) -> Option<(Selected, String, Taken)> {
        let Some((files, stem)) = self.packs() else {
            let words = tr!("Only files of one folder can be compressed together");
            self.say_one_folder(ui, words);
            return None;
        };
        let open = self.pane.open();
        let elsewhere = |entry| open.parent(entry) != files.folder;
        let taken = Taken::new(&open.entries, self.pane.view.hidden, elsewhere);
        Some((files, stem, taken))
    }

    fn ask_how(&mut self, ui: &mut Ui) {
        if let Some((files, stem, taken)) = self.packing(ui) {
            let dialog = PackDialog::open(ui, &self.parts.kit, files, &stem, taken);
            self.jobs.dialog = Some(Dialog::Pack(dialog));
        }
    }

    fn ask_password_for_zip(&mut self, ui: &mut Ui) {
        if let Some((files, stem, taken)) = self.packing(ui) {
            let dialog = LockDialog::open(ui, &self.parts.kit, files, &stem, taken);
            self.open_utility(Box::new(dialog), None);
        }
    }

    fn ask_to_trash(&mut self, ui: &mut Ui) {
        let files = self.pane.open().selected();
        let dialog = DeleteDialog::trash(ui, &self.parts.kit, files);
        self.jobs.dialog = Some(Dialog::Delete(dialog));
    }

    fn ask_size(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let Some((entry, _)) = open.selection.single().zip(single_file(open)) else {
            self.jobs.tell(tr!("Select one file to split").into());
            return self.show_status(ui);
        };
        let file = open.files([entry].into_iter()).paths().remove(0);
        let whole = open.entries.get(entry as usize).size;
        let dialog = SplitDialog::open(ui, &self.parts.kit, file, whole);
        self.jobs.dialog = Some(Dialog::Split(dialog));
    }

    fn ask_shape(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let files = open.selected();
        if files.folder.is_empty() || !are_pictures(open) {
            let words = tr!("Select pictures of one folder: PNG, JPEG, WebP, GIF or BMP");
            self.jobs.tell(words.into());
            return self.show_status(ui);
        }
        let dialog = RemakeDialog::open(ui, &self.parts.kit, files);
        self.jobs.dialog = Some(Dialog::Remake(dialog));
    }

    fn join_parts(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        if single_file(open).is_some_and(is_first_part) {
            let first = open.files(open.chosen()).paths().remove(0);
            self.jobs.asked.push_back(Work::Join(first));
        } else {
            let words = tr!("Select the first part, the one whose name ends in .001");
            self.jobs.tell(words.into());
        }
        self.show_status(ui);
    }

    fn ask_to_delete(&mut self, ui: &mut Ui) {
        let open = self.pane.open();
        let dialog = DeleteDialog::ask(ui, &self.parts.kit, open, open.selected());
        self.jobs.dialog = Some(Dialog::Delete(dialog));
    }

    /// Asks where the selected files go. The answer starts as the folder of the
    /// other pane when there are two on the screen, or else as their own.
    fn ask_where(&mut self, ui: &mut Ui, moves: bool) {
        let open = self.pane.open();
        let own = (open.chosen().next()).map_or(open.path(), |entry| open.parent(entry));
        let start = self.beside_folder().unwrap_or(own).into();
        let dialog = SendDialog::open(ui, &self.parts.kit, open.selected(), moves, start);
        self.jobs.dialog = Some(Dialog::Send(dialog));
    }

    /// Brings the answer to a [`Work::FindFolder`] or a [`Work::ChooseFolder`]:
    /// the folder, or why there is none, which is empty if the user chose none.
    pub fn found(&mut self, ui: &mut Ui, ticket: u32, found: Result<FoundPath, String>) {
        // The user may have cancelled it or typed something else before it.
        self.hear(ui);
        self.found_path(ui, ticket, &found);
        self.found_in_palette(ui, ticket, &found);
        self.found_in_utility(ui, ticket, &found);
        self.found_target(ui, ticket, &found);
        if let Some(Dialog::Send(dialog)) = &mut self.jobs.dialog
            && let Some(work) = dialog.found(ui, ticket, found)
        {
            self.close_dialog(ui);
            self.jobs.asked.push_back(work);
            self.ask_next(ui);
        }
    }

    fn list_works(&mut self, ui: &mut Ui) {
        let dialog = WorksDialog::open(ui, &self.parts.kit, &self.jobs.works);
        self.jobs.dialog = Some(Dialog::Works(dialog));
    }

    fn list_troubles(&mut self, ui: &mut Ui) {
        let troubles = self.jobs.troubles.clone();
        let dialog = TroublesDialog::open(ui, &self.parts.kit, troubles);
        self.jobs.dialog = Some(Dialog::Troubles(dialog));
    }

    fn change_dialog(&mut self, ui: &mut Ui, message: Message) {
        match (&mut self.jobs.dialog, message) {
            (Some(Dialog::Utility(_)), Message::Retype) => self.press_utility(ui, Press::Retype),
            (Some(Dialog::Name(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::Rename(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::Pack(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::Remake(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::Remake(dialog)), Message::Reshape(change)) => dialog.reshape(ui, change),
            (Some(Dialog::OpenWith(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::OpenWith(dialog)), Message::TakeProgram(line)) => dialog.take(ui, &line),
            (Some(Dialog::Date(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::Mask(_)), Message::Retype) => self.count_mask(ui),
            (Some(Dialog::Split(dialog)), Message::Retype) => dialog.show(ui),
            (Some(Dialog::Split(dialog)), Message::PartSize(size)) => dialog.set_size(ui, size),
            (Some(Dialog::Pack(dialog)), Message::PackFormat(format)) => {
                dialog.set_format(ui, format);
            }
            (Some(Dialog::Pack(dialog)), Message::PackLevel(level)) => {
                dialog.set_level(ui, level);
            }
            (Some(Dialog::Rename(dialog)), Message::Letters(letters)) => {
                dialog.set_letters(ui, letters);
            }
            (Some(Dialog::Rename(dialog)), Message::Number(on)) => dialog.set_number(ui, on),
            (Some(Dialog::Send(dialog)), Message::Retype) => dialog.retype(ui),
            (Some(Dialog::Save(dialog)), Message::Retype) => dialog.show(ui, None),
            (Some(Dialog::Search(dialog)), Message::Retype) => dialog.show(ui, None),
            (Some(Dialog::Search(dialog)), Message::Flip(flag)) => dialog.flip(ui, flag),
            (Some(Dialog::Send(dialog)), Message::Browse) => {
                self.jobs.ticket += 1;
                let work = dialog.browse(ui, self.jobs.ticket);
                self.jobs.asked.extend(work);
            }
            (Some(Dialog::Clash(dialog)), Message::Choose { row, choice }) => {
                dialog.choose(ui, row.map(|row| row.get()), choice);
            }
            (Some(Dialog::Properties(dialog)), Message::Right(bit)) => {
                dialog.change(ui, |rights, ui| rights.press(ui, bit));
            }
            (Some(Dialog::Properties(dialog)), Message::RightsInside) => {
                dialog.change(ui, RightsPart::press_contents);
            }
            (Some(Dialog::Properties(dialog)), Message::Retype) => {
                dialog.change(ui, RightsPart::retype);
            }
            (Some(Dialog::Shortcuts(dialog)), Message::Retype) => dialog.filter(ui),
            (Some(Dialog::Shortcuts(dialog)), Message::Shortcut(edit)) => {
                let changes = dialog.edit(ui, edit);
                self.set_keys(changes);
            }
            (Some(Dialog::Programs(dialog)), Message::Retype) => dialog.retype(ui),
            (Some(Dialog::Programs(dialog)), Message::Program(edit)) => {
                let work = dialog.edit(ui, edit);
                self.jobs.asked.extend(work);
            }
            (Some(Dialog::Tags(dialog)), Message::Retype) => dialog.retype(ui),
            (Some(Dialog::Tags(dialog)), Message::EditTags(edit)) => {
                let work = dialog.edit(ui, edit);
                self.jobs.asked.extend(work);
            }
            _ => {}
        }
    }

    /// Does what the dialog is for, if what stands in it can be done.
    fn confirm(&mut self, ui: &mut Ui) {
        if self.close_quit(ui) {
            return self.jobs.asked.push_back(Work::Quit);
        }
        let work = match &mut self.jobs.dialog {
            Some(Dialog::Unsaved(dialog)) => {
                let question = dialog.question;
                self.close_dialog(ui);
                return self.answer_unsaved(ui, question);
            }
            Some(Dialog::Utility(_)) => return self.press_utility(ui, Press::Confirm),
            Some(Dialog::Mask(_)) => return self.use_mask(ui),
            Some(Dialog::Name(dialog)) => dialog.work(ui),
            Some(Dialog::Date(dialog)) => dialog.work(ui).map(Some),
            Some(Dialog::OpenWith(dialog)) => dialog.work(ui).map(Some),
            Some(Dialog::Rename(dialog)) => dialog.work(),
            Some(Dialog::Pack(dialog)) => dialog.work(ui).map(Some),
            Some(Dialog::Remake(dialog)) => dialog.work(ui).map(Some),
            Some(Dialog::Split(dialog)) => dialog.work(ui).map(Some),
            Some(Dialog::Clash(dialog)) => Ok(Some(dialog.work())),
            Some(Dialog::Delete(dialog)) => Ok(Some(dialog.work())),
            // It stays open until the folder is found.
            Some(Dialog::Send(dialog)) => {
                self.jobs.ticket += 1;
                let work = dialog.check(ui, self.jobs.ticket);
                return self.jobs.asked.extend(work);
            }
            Some(Dialog::Properties(dialog)) => dialog.work(),
            Some(Dialog::Shortcuts(dialog)) => {
                if let Some(changes) = dialog.take(ui) {
                    return self.set_keys(changes);
                }
                Ok(None)
            }
            Some(Dialog::Programs(dialog)) => match dialog.work(ui) {
                Ok(Some(work)) => return self.jobs.asked.push_back(work),
                Ok(None) => Ok(None),
                Err(()) => return,
            },
            Some(Dialog::Save(dialog)) => match dialog.work(ui) {
                Ok(Some(work)) => return self.jobs.asked.push_back(work),
                done => done,
            },
            Some(Dialog::Tags(dialog)) => match dialog.work(ui) {
                Ok(Some(work)) => return self.jobs.asked.push_back(work),
                Ok(None) => Ok(None),
                Err(()) => return,
            },
            Some(Dialog::Troubles(_) | Dialog::Works(_)) => Ok(None),
            // It stays open until the host says that it can be done.
            Some(Dialog::Search(dialog)) => {
                self.jobs.ticket += 1;
                let work = dialog.begin(ui, self.jobs.ticket);
                return self.jobs.asked.extend(work);
            }
            None => return,
        };
        if let Ok(work) = work {
            self.close_dialog(ui);
            self.jobs.asked.extend(work);
            self.ask_next(ui);
        }
    }

    /// Has the folder of the files that were just made listed again. One that has
    /// only now come may have been read before they were there.
    pub(super) fn list_made(&mut self) {
        if let Some(made) = &self.jobs.made {
            let folder = made.folder.clone();
            self.changed(&folder);
        }
    }

    /// Selects the files that were just made, if they are listed by now.
    pub(super) fn select_made(&mut self, ui: &mut Ui) {
        if self.pane.select_made(ui, &mut self.jobs.made) {
            self.show_selection(ui);
        }
    }

    /// Selects them in the other pane, unless they are in the active one too,
    /// which does not count when it is about to leave.
    pub(super) fn select_made_beside(&mut self, ui: &mut Ui) {
        let here = self.pane.tab();
        if let Some(other) = &mut self.other
            && other.shown
            && (here.leaves() || other.open().path() != here.open.path())
        {
            other.select_made(ui, &mut self.jobs.made);
        }
    }
}

/// Whether files can be put into the folder.
pub(super) fn can_change(open: &Open) -> bool {
    open.is_here() && open.gone.is_none() && open.takes_files()
}

pub(super) fn plain_files(open: &Open) -> impl Iterator<Item = PathBuf> {
    let files = open.chosen().filter(|_| open.archive.is_none());
    let files = files.filter(|&entry| !open.entries.get(entry as usize).folder);
    files.map(|entry| open.place_of(entry).path())
}

pub(super) fn single_link(open: &Open) -> Option<PathBuf> {
    let entry = open.selection.single()?;
    let is_link = open.archive.is_none() && open.entries.get(entry as usize).link;
    is_link.then(|| open.place_of(entry).path())
}

pub(super) fn are_archives(open: &Open) -> bool {
    are_all(open, |name| archive_stem(name).is_some())
}

pub(super) fn are_pictures(open: &Open) -> bool {
    are_all(open, can_remake)
}

pub(super) fn are_sealed(open: &Open) -> bool {
    are_all(open, is_sealed)
}

fn are_all(open: &Open, right: impl Fn(&str) -> bool) -> bool {
    let mut chosen = open.chosen().peekable();
    chosen.peek().is_some()
        && chosen.all(|entry| {
            let file = open.entries.get(entry as usize);
            !file.folder && right(file.name)
        })
}

/// Where the entry is, unless it is a folder.
fn file(open: &Open, entry: u32) -> Option<Place> {
    let folder = open.entries.get(entry as usize).folder;
    (!folder).then(|| open.place_of(entry))
}

/// Whether the entry opens as a file does. An application is a folder that does.
fn opens(open: &Open, entry: u32) -> bool {
    let entry = open.entries.get(entry as usize);
    !entry.folder || is_app(entry.name)
}

/// These entries by their folders, which are more than one only for results and
/// for the files with a tag.
fn by_folder(open: &Open, entries: &[u32]) -> impl Iterator<Item = Selected> + use<> {
    let mut files: Vec<Selected> = Vec::new();
    for &entry in entries {
        let folder = open.parent(entry);
        let known = files.iter().position(|files| files.folder == folder);
        let known = known.unwrap_or_else(|| {
            files.push(Selected {
                folder: folder.into(),
                names: Vec::new(),
            });
            files.len() - 1
        });
        files[known].names.push(name(open, entry));
    }
    files.into_iter()
}

fn name(open: &Open, entry: u32) -> String {
    open.entries.get(entry as usize).name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::Crumb;
    use crate::results::Results;
    use crate::search::Hit;

    /// Each guard holds without the others: what may be done in results can change.
    #[test]
    fn results_are_taken_where_they_were_found_and_no_file_is_put_among_them() {
        let trail = ["/", "/home"].map(|path| Crumb {
            label: path.into(),
            path: path.into(),
        });
        let mut open = Open::searched(trail.into(), Results::new(1, Search::default()), 0);
        let hit = |parent: &str| Hit {
            parent: parent.into(),
            name: "b.txt".into(),
            ..Hit::default()
        };
        open.add(vec![hit("/home/a"), hit("/home/c")]);
        open.selection.only(&open.entries, 0);
        let one = Selected {
            folder: "/home/a".into(),
            names: vec!["b.txt".into()],
        };
        assert_eq!(open.selected(), one);
        open.selection.toggle(&open.entries, 1);
        let both = ["/home/a/b.txt", "/home/c/b.txt"].map(std::path::PathBuf::from);
        assert_eq!(open.selected().paths(), both);
        assert!(!can_change(&open));
        assert_eq!((open.path(), open.root()), ("", "/home"));
    }
}
