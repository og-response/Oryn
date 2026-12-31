use std::time::{Duration, Instant};

use organza::{Key, Ui};
use oryn_words::tr;

use super::Window;
use super::pane::Pick;
use crate::folder::Open;
use crate::pattern::Pattern;

const REST: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Word {
    text: String,
    until: Option<Instant>,
}

fn typed(key: &Key) -> Option<&str> {
    let plain = !(key.command || key.option || key.control);
    let mut letters = key.name.chars();
    let single = letters.next().is_some_and(|c| !c.is_control()) && letters.next().is_none();
    match key.name.as_str() {
        _ if !plain => None,
        "space" => Some(" "),
        name => single.then_some(name),
    }
}

impl Window {
    pub(super) fn is_typing(&self) -> bool {
        !self.word.text.is_empty()
    }

    pub(super) fn type_name(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let list = self.pane.files.list();
        let in_files = ui.focused().is_none_or(|focused| focused == list);
        let Some(letter) = typed(key).filter(|_| in_files && ui.overlays().is_empty()) else {
            return false;
        };
        if letter == " " && !self.is_typing() {
            return false;
        }
        self.hear(ui);
        self.word.text += letter;
        self.word.until = None;
        ui.request_frame();
        match place_of(self.pane.open(), &self.word.text) {
            Some(index) => {
                self.pane.columns.go_on();
                self.pick(ui, index, Pick::Only);
                self.pane.reveal(ui, Some(index));
            }
            None => {
                let word = &self.word.text;
                self.jobs
                    .tell(tr!("No name starts with “{word}”", word = word));
                self.show_status(ui);
            }
        }
        true
    }

    pub(super) fn settle_word(&mut self, ui: &mut Ui, now: Instant) {
        if self.is_typing() {
            let until = *self.word.until.get_or_insert(now + REST);
            match now < until {
                true => ui.wake_at(until),
                false => self.word = Word::default(),
            }
        }
    }
}

fn place_of(open: &Open, word: &str) -> Option<usize> {
    let letters = word.chars().count();
    let first = word.chars().next()?;
    let begin = |ahead: usize| open.cursor().map_or(0, |at| at + ahead);
    let from = begin(usize::from(letters == 1));
    let again = || {
        let same = letters > 1 && word.chars().all(|letter| letter == first);
        same.then(|| next(open, &first.to_string(), begin(1)))?
    };
    next(open, word, from).or_else(again)
}

fn next(open: &Open, word: &str, from: usize) -> Option<usize> {
    let fits = Pattern::new(&format!("{word}*"))?.fits(&open.entries);
    let count = open.order.len();
    let mut places = (0..count).map(|ahead| (from + ahead) % count);
    places.find(|&place| fits[open.order[place] as usize])
}
