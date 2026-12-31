use std::sync::Arc;

use organza::Ui;
use oryn_words::tr;

use super::Window;
use crate::contents::{Draft, EditRequest, EditTask, Edited, Saved};
use crate::dialog::Dialog;
use crate::message::Edit;
use crate::quick::QuickView;
use crate::unsaved::{Question, UnsavedDialog};
use crate::work::Work;

#[derive(Default)]
pub(super) enum Editing {
    #[default]
    Not,
    Opening(EditRequest),
    Asked(u32),
    On(Box<Editor>),
}

pub(super) struct Editor {
    ticket: u32,
    draft: Arc<dyn Draft>,
    saved: Arc<str>,
    typed: bool,
    request: Option<EditRequest>,
    writes: Option<Arc<str>>,
    then: Option<Then>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Then {
    Stop,
    Close,
    Quit,
}

impl Editing {
    pub fn is_on(&self) -> bool {
        matches!(self, Editing::On(_))
    }

    fn next(&mut self) -> Option<EditRequest> {
        match self {
            Editing::On(editor) => editor.request.take(),
            Editing::Opening(request) => {
                let request = request.clone();
                *self = Editing::Asked(request.ticket);
                Some(request)
            }
            _ => None,
        }
    }
}

impl Window {
    pub fn next_edit(&mut self) -> Option<EditRequest> {
        self.quick.as_mut()?.editing.next()
    }

    pub(super) fn is_editing(&self) -> bool {
        self.quick.as_ref().is_some_and(|q| q.editing.is_on())
    }

    pub(super) fn quick_edit(&mut self, ui: &mut Ui, edit: Edit) {
        match edit {
            Edit::Begin => self.begin_edit(),
            Edit::Typed => self.typed(ui),
            Edit::Save => self.save_edit(ui, false),
            Edit::Stop => self.leave_edit(ui, Then::Stop),
            Edit::Discard => self.discard_edit(ui),
        }
    }

    fn begin_edit(&mut self) {
        let in_archive = self.pane.open().archive.is_some();
        self.lists.ticket += 1;
        let ticket = self.lists.ticket;
        if let Some(quick) = &mut self.quick
            && quick.can_edit
            && !in_archive
            && matches!(quick.editing, Editing::Not)
        {
            quick.editing = Editing::Opening(EditRequest {
                ticket,
                task: EditTask::Open {
                    folder: quick.folder.clone(),
                    file: quick.file.clone(),
                },
            });
        }
    }

    pub fn edited(&mut self, ui: &mut Ui, ticket: u32, answer: Result<Edited, String>) {
        self.hear(ui);
        let Some(quick) = &mut self.quick else {
            return;
        };
        match (&mut quick.editing, answer) {
            (Editing::Asked(asked), answer) if *asked == ticket => match answer {
                Ok(Edited::Opened(draft, text)) => {
                    quick.view.edit(ui, &quick.file, &text);
                    quick.editing = Editing::On(Box::new(Editor {
                        ticket,
                        draft,
                        saved: text.into(),
                        typed: false,
                        request: None,
                        writes: None,
                        then: None,
                    }));
                }
                Ok(Edited::Saved(_)) => {}
                Err(why) => {
                    quick.editing = Editing::Not;
                    quick.view.complain(ui, Some(&why));
                }
            },
            (Editing::On(editor), answer) if editor.ticket == ticket => {
                let written = editor.writes.take();
                match answer {
                    Ok(Edited::Saved(Saved::Kept)) => {
                        editor.saved = written.unwrap_or_else(|| editor.saved.clone());
                        self.saved(ui);
                    }
                    Ok(Edited::Saved(Saved::Changed)) => self.ask_about(ui, Question::Changed),
                    Ok(Edited::Saved(Saved::Gone)) => self.ask_about(ui, Question::Gone),
                    Ok(Edited::Opened(..)) => {}
                    Err(why) => {
                        editor.then = None;
                        quick.view.name_facts(ui, tr!("Not saved"));
                        quick.view.complain(ui, Some(&why));
                    }
                }
            }
            _ => {}
        }
    }

    fn typed(&mut self, ui: &mut Ui) {
        if let Some((view, editor)) = self.editor()
            && !editor.typed
        {
            editor.typed = true;
            view.name_facts(ui, tr!("Not saved"));
        }
    }

    fn saved(&mut self, ui: &mut Ui) {
        let is_new = self.has_unsaved();
        let Some((view, editor)) = self.editor() else {
            return;
        };
        editor.typed = is_new;
        let words = if is_new {
            tr!("Not saved")
        } else {
            tr!("Saved")
        };
        view.name_facts(ui, words);
        view.complain(ui, None);
        if let Some(then) = editor.then.take() {
            self.leave_edit(ui, then);
        }
    }

    fn editor(&mut self) -> Option<(&mut QuickView, &mut Editor)> {
        let quick = self.quick.as_mut()?;
        match &mut quick.editing {
            Editing::On(editor) => Some((&mut quick.view, editor)),
            _ => None,
        }
    }

    fn has_unsaved(&mut self) -> bool {
        self.editor().is_some_and(|(view, editor)| {
            editor.typed && view.typed_text().is_some_and(|text| *text != *editor.saved)
        })
    }

    fn save_edit(&mut self, ui: &mut Ui, over: bool) {
        let is_new = self.has_unsaved();
        let Some((view, editor)) = self.editor() else {
            return;
        };
        if editor.writes.is_some() {
            return;
        }
        if !is_new && !over {
            return self.saved(ui);
        }
        let text: Arc<str> = view.typed_text().unwrap_or_default().into();
        editor.writes = Some(text.clone());
        editor.request = Some(EditRequest {
            ticket: editor.ticket,
            task: EditTask::Save {
                draft: editor.draft.clone(),
                text,
                over,
            },
        });
        view.name_facts(ui, tr!("Saving…"));
        ui.request_frame();
    }

    pub(super) fn leave_edit(&mut self, ui: &mut Ui, then: Then) {
        let is_new = self.has_unsaved();
        if let Some((_, editor)) = self.editor() {
            let waits = editor.writes.is_some();
            editor.then = (waits || is_new).then_some(then);
            if waits {
                return;
            }
            if is_new {
                return self.ask_about(ui, Question::Leave);
            }
        }
        self.end_edit(ui, then);
    }

    fn end_edit(&mut self, ui: &mut Ui, then: Then) {
        match then {
            Then::Stop => {
                if let Some(quick) = self.quick.as_mut().filter(|q| q.editing.is_on()) {
                    quick.editing = Editing::Not;
                    quick.view.stop_edit(ui);
                    self.quick_look_again(ui);
                }
            }
            Then::Close => self.close_quick(ui),
            Then::Quit => self.jobs.ask(Work::Leave),
        }
        self.ask_next(ui);
    }

    fn ask_about(&mut self, ui: &mut Ui, question: Question) {
        if self.jobs.dialog.is_some() {
            return;
        }
        if let Some(quick) = &self.quick {
            let dialog = UnsavedDialog::ask(ui, &self.parts.kit, &quick.file, question);
            self.jobs.dialog = Some(Dialog::Unsaved(dialog));
        }
    }

    pub(super) fn answer_unsaved(&mut self, ui: &mut Ui, question: Question) {
        self.save_edit(ui, question != Question::Leave);
    }

    pub(super) fn keep_editing(&mut self, ui: &mut Ui) {
        if let Some((view, editor)) = self.editor() {
            editor.then = None;
            view.name_facts(ui, tr!("Not saved"));
        }
    }

    fn discard_edit(&mut self, ui: &mut Ui) {
        if !matches!(self.jobs.dialog, Some(Dialog::Unsaved(_))) {
            return;
        }
        self.close_dialog(ui);
        let then = self.editor().and_then(|(_, editor)| editor.then.take());
        if let Some(then) = then {
            self.end_edit(ui, then);
        }
    }

    pub fn may_leave(&mut self, ui: &mut Ui) -> bool {
        self.hear(ui);
        let waits = self
            .editor()
            .is_some_and(|(_, editor)| editor.writes.is_some());
        if !waits && !self.has_unsaved() {
            return true;
        }
        self.leave_edit(ui, Then::Quit);
        false
    }
}
