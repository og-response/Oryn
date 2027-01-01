use organza::Ui;
use oryn_words::{tr, translated};

use super::menu::Takes;
use super::{Window, jobs, selected_folder, utility};
use crate::commands::COMMANDS;
use crate::dialog::Dialog;
use crate::folder::Travel;
use crate::icons::Glyph;
use crate::message::Message;
use crate::palette::{Entry, InPalette, Palette, Picked};
use crate::parts::is_first_part;
use crate::path_form::PathForm;
use crate::programs::{OwnCommand, ProgramsDialog, RunAt};
use crate::saved::SavedAct;
use crate::settings::Removal;
use crate::shortcuts::{ShortcutChange, Shortcuts};
use crate::shortcuts_dialog::ShortcutsDialog;
use crate::work::{FoundPath, ON_SERVER, Work};

impl Window {
    pub(super) fn can(&self, message: &Message) -> bool {
        let (tab, open) = (self.pane.tab(), self.pane.open());
        let results = open.is_results();
        if open.archive.is_some() && !message.works_in_archive() {
            return false;
        }
        if open.is_far() && message.needs_files_here() {
            return false;
        }
        let count = open.selection.count();
        match message {
            Message::Open if open.is_far() => selected_folder(open).is_some(),
            Message::Open
            | Message::QuickView
            | Message::Copy { .. }
            | Message::Send { .. }
            | Message::Rename
            | Message::Compress
            | Message::CompressAs
            | Message::CompressLocked
            | Message::Encrypt
            | Message::Delete
            | Message::Properties
            | Message::Checksums
            | Message::ClearSelection => count > 0,
            Message::Trash => count > 0 && self.settings.removal != Removal::ForGood,
            Message::ShowInFolder => results && count == 1,
            Message::Paste { .. }
            | Message::PasteAsFile
            | Message::NewFolder
            | Message::NewFile => jobs::can_change(open),
            Message::CopyPath(form) => {
                let relative = *form == PathForm::FromOther;
                form.is_offered()
                    && open.archive.is_none()
                    && (count > 0 || open.is_folder())
                    && (!relative || self.beside_folder().is_some())
            }
            Message::MakeLinks | Message::AskDate | Message::PutOnShelf => count > 0,
            Message::OpenWith | Message::OpenInEditor | Message::CopyContents => {
                jobs::plain_files(open).next().is_some()
            }
            Message::ShowTarget => jobs::single_link(open).is_some(),
            Message::Duplicate | Message::Gather => {
                count > 0 && !open.selected().folder.is_nowhere()
            }
            Message::Extract => jobs::are_archives(open),
            Message::Decrypt => jobs::are_sealed(open),
            Message::CompareFiles => self.two_files().is_some(),
            Message::ChooseTags => count > 0 && !self.tags.list().is_empty(),
            Message::AskMask { selects: false } => count > 0,
            Message::SelectExtension => !open.same_extension().is_empty(),
            Message::SelectAll
            | Message::InvertSelection
            | Message::MarkFile
            | Message::AskMask { selects: true } => !open.order.is_empty(),
            Message::Back => tab.next(Travel::Back).is_some(),
            Message::ListSteps(travel) => tab.next(*travel).is_some(),
            Message::Forward => tab.next(Travel::Forward).is_some(),
            Message::Up => open.trail.len() > if results { 0 } else { 1 },
            Message::OpenSearch => open.is_folder() || results,
            Message::Saved(SavedAct::Save) => {
                (open.results.as_ref()).is_some_and(|results| !results.search.all)
            }
            Message::Saved(_) => results,
            Message::StopSearch => self.searching().is_some(),
            Message::ToggleHidden => !results,
            Message::AskFacts(_) => self.pane.files.has_titles(),
            Message::ToggleOwnView => open.is_folder() && open.is_here(),
            Message::NewTab => !open.root().is_nowhere(),
            Message::ReopenTab => !self.pane.closed.is_empty(),
            Message::OnTab(index, act) => self.can_on_tab(*index, *act),
            Message::CloseThisTab => {
                self.pane.tabs.len() > 1 && !self.pane.is_pinned(self.pane.current)
            }
            Message::TogglePanes => self.beside.two_fit,
            Message::SwitchPane | Message::SwapPanes | Message::SyncPanes => {
                self.other.as_ref().is_some_and(|other| other.shown)
            }
            Message::ToggleTerminal => {
                self.drawer.is_offered() && (self.drawer.is_shown() || !open.is_far())
            }
            Message::ToggleSidebar => self.beside.sidebar_fit,
            Message::ToggleDetails => self.beside.details_fit,
            Message::ToggleFavourite(None) => open.is_folder() || selected_folder(open).is_some(),
            Message::FindDuplicates | Message::FindEmptyFolders | Message::ListAll => {
                open.is_here() && open.is_folder()
            }
            Message::DiskSpace
            | Message::CountFolders
            | Message::CompareFolders
            | Message::ReplaceText
            | Message::OpenGit => utility::can_look(open),
            Message::OpenHistory => open.git.is_some() && utility::single_file(open).is_some(),
            Message::RemakePictures => jobs::are_pictures(open),
            Message::SplitFile => utility::single_file(open).is_some(),
            Message::JoinFiles => utility::single_file(open).is_some_and(is_first_part),
            Message::Run(_) => open.is_folder(),
            Message::OpenPalette { folders } => *folders,
            _ => true,
        }
    }

    fn entries(&self) -> Vec<Entry> {
        let keys = &self.parts.kit.keys;
        let commands = COMMANDS.iter().filter_map(|command| {
            let message = (command.message)();
            self.can(&message).then(|| Entry {
                glyph: command.glyph,
                name: command.name().into(),
                english: command.english(),
                note: String::new(),
                key: keys.label(&message),
                message,
            })
        });
        let own = |glyph, name, note, message: Message| Entry {
            glyph,
            name,
            english: "",
            note,
            key: keys.label(&message),
            message,
        };
        let running = self.running.iter().map(|(number, name)| {
            let name = tr!("Stop {name}", name = name);
            own(
                Glyph::Stop,
                name,
                String::new(),
                Message::StopProgram(*number),
            )
        });
        let programs = self.programs.iter().filter_map(|program| {
            let message = Message::Run(program.name.clone());
            let shown = self.can(&message);
            shown.then(|| {
                own(
                    Glyph::Run,
                    program.name.clone(),
                    program.line.clone(),
                    message,
                )
            })
        });
        running.chain(commands).chain(programs).collect()
    }

    pub(super) fn open_palette(&mut self, ui: &mut Ui, folders: bool) {
        self.close_path(ui);
        self.close_overlays(ui);
        let entries = self.entries();
        let palette = Palette::open(ui, &self.parts.kit, entries, folders);
        self.palette = Some(palette);
        self.palette_takes = Some(self.takes_files(true));
        self.ask_often(ui);
    }

    pub(super) fn close_palette(&mut self, ui: &mut Ui) {
        self.palette_takes = None;
        if let Some(palette) = self.palette.take() {
            ui.close_overlay(palette.node);
        }
    }

    fn ask_often(&mut self, ui: &Ui) {
        let palette = self.palette.as_mut();
        if let Some(often) = palette.and_then(|palette| palette.next_often(ui)) {
            self.jobs.ask(Work::FindOften {
                query: often.query,
                most: often.most,
            });
        }
    }

    pub fn found_often(&mut self, ui: &mut Ui, folders: Vec<String>) {
        self.hear(ui);
        if let Some(palette) = &mut self.palette {
            let late = palette.show_often(ui, folders);
            if late {
                self.ask_often(ui);
            }
        }
    }

    pub(super) fn in_palette(&mut self, ui: &mut Ui, message: InPalette) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        match message {
            InPalette::Filter => {
                palette.filter(ui);
                self.ask_often(ui);
            }
            InPalette::Step(step) => palette.step(ui, step),
            InPalette::Close => self.close_palette(ui),
            InPalette::Pick(index) => match palette.pick(ui, index) {
                Some(Picked::Do(message)) => {
                    let mut takes = self.palette_takes.take();
                    self.close_palette(ui);
                    if let Some(Takes::Files { compares, .. }) = &mut takes {
                        *compares = message == Message::CompareFiles;
                    }
                    let same = takes.is_some_and(|takes| self.still_takes(&takes));
                    if same || !message.takes_files() {
                        return self.update(ui, message);
                    }
                    let words = tr!("The selection has changed, so nothing was done");
                    self.jobs.tell(words.into());
                    self.show_status(ui);
                }
                Some(Picked::Find(path)) => {
                    self.jobs.ticket += 1;
                    palette.looks = Some(self.jobs.ticket);
                    self.jobs.ask(Work::FindFolder {
                        ticket: self.jobs.ticket,
                        path,
                        opens: true,
                    });
                }
                None => {}
            },
        }
    }

    pub(super) fn found_in_palette(
        &mut self,
        ui: &mut Ui,
        ticket: u32,
        found: &Result<FoundPath, String>,
    ) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        if palette.looks.take_if(|looks| *looks == ticket).is_none() {
            return;
        }
        match found {
            Ok(found) => {
                self.close_palette(ui);
                self.open_found(ui, found);
            }
            Err(why) => palette.tell(ui, why),
        }
    }

    pub(super) fn open_shortcuts(&mut self, ui: &mut Ui) {
        self.close_path(ui);
        let dialog = ShortcutsDialog::open(ui, &self.parts.kit, &self.programs);
        self.jobs.dialog = Some(Dialog::Shortcuts(dialog));
    }

    pub(super) fn open_programs(&mut self, ui: &mut Ui) {
        self.close_path(ui);
        let dialog = ProgramsDialog::open(ui, &self.parts.kit, self.programs.clone());
        self.jobs.dialog = Some(Dialog::Programs(dialog));
    }

    pub(super) fn set_keys(&mut self, changes: Vec<ShortcutChange>) {
        if !changes.is_empty() {
            self.jobs.ask(Work::SetKeys(changes));
        }
    }

    pub fn set_shortcuts(&mut self, ui: &mut Ui, saved: Shortcuts, trouble: Option<&str>) {
        self.hear(ui);
        if self.parts.kit.keys.set(saved) {
            self.parts.sidebar.show_keys(ui);
            self.parts.header.toolbar.show_keys(ui);
            self.parts.header.tools.show_keys(ui, self.beside.keys);
        }
        if let Some(Dialog::Shortcuts(dialog)) = &mut self.jobs.dialog {
            dialog.show(ui, trouble);
        } else if let Some(why) = trouble {
            self.say(ui, why);
        }
    }

    pub fn set_own_commands(
        &mut self,
        ui: &mut Ui,
        programs: Vec<OwnCommand>,
        trouble: Option<&str>,
    ) {
        self.hear(ui);
        self.programs = programs;
        if let Some(Dialog::Programs(dialog)) = &mut self.jobs.dialog {
            dialog.show(ui, &self.programs, trouble);
        } else if let Some(why) = trouble {
            self.say(ui, why);
        }
    }

    pub(super) fn run(&mut self, ui: &mut Ui, name: String) {
        let open = self.pane.open();
        if !self.programs.iter().any(|program| program.name == name) {
            self.jobs
                .tell(tr!("There is no command “{name}” any more", name = name));
            return self.show_status(ui);
        }
        if !open.is_folder() {
            self.jobs.tell(tr!("Commands run in a folder").into());
            return self.show_status(ui);
        }
        let cursor = self.pane.cursor().and_then(|index| open.order.get(index));
        let file = cursor
            .copied()
            .filter(|&entry| open.selection.contains(entry));
        let file = file.or_else(|| open.chosen().next());
        let shown = self.other.as_ref().filter(|other| other.shown);
        let other = shown.map(|other| other.open()).filter(|o| o.is_folder());
        let Some((folder, selected)) = open.path().local().zip(open.selected().paths()) else {
            self.jobs.tell(translated(ON_SERVER).into());
            return self.show_status(ui);
        };
        let at = RunAt {
            folder,
            file: file.and_then(|entry| open.place_of(entry).location().local()),
            selected,
            other: other.and_then(|other| other.path().local()),
        };
        self.jobs.ask(Work::Run { name, at });
    }

    pub fn set_running(&mut self, running: Vec<(u64, String)>) {
        self.running = running;
    }
}
