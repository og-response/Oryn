use std::path::PathBuf;

use organza::Ui;
use oryn_words::tr;

use super::browser::{Answer, Browser};

pub trait Openers: Send + Sync {
    fn open_with(&self, program: &str, files: &[PathBuf]) -> Result<Vec<String>, String>;

    fn edit(&self, editor: &str, files: &[PathBuf]) -> Result<(), String>;
}

impl Browser {
    pub(super) fn open_with(&mut self, ui: &mut Ui, files: Vec<PathBuf>, program: String) {
        let Some(openers) = self.openers.clone() else {
            return self.has_no_openers(ui);
        };
        let used = files.clone();
        self.outbox
            .start(move |_| Answer::Opened(openers.open_with(&program, &files).map(Some)));
        self.used(used, false);
    }

    pub(super) fn open_in_editor(&mut self, ui: &mut Ui, files: Vec<PathBuf>) {
        let Some(openers) = self.openers.clone() else {
            return self.has_no_openers(ui);
        };
        let used = files.clone();
        let editor = self.settings.editor.clone();
        self.outbox
            .start(move |_| Answer::Opened(openers.edit(&editor, &files).map(|()| None)));
        self.used(used, false);
    }

    pub(super) fn opened(&mut self, ui: &mut Ui, done: Result<Option<Vec<String>>, String>) {
        match done {
            Ok(Some(openers)) => {
                self.settings.openers.clone_from(&openers);
                self.window.set_openers(openers);
            }
            Ok(None) => {}
            Err(why) => self.window.say(ui, why),
        }
    }

    fn has_no_openers(&mut self, ui: &mut Ui) {
        self.window
            .say(ui, tr!("This window opens no other programs"));
    }
}
