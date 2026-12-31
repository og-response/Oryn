use organza::{NodeId, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::kit::Kit;
use crate::message::{Edit, Message};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Question {
    Leave,
    Changed,
    Gone,
}

pub(crate) struct UnsavedDialog {
    pub node: NodeId,
    pub question: Question,
}

impl UnsavedDialog {
    pub fn ask(ui: &mut Ui, kit: &Kit, name: &str, question: Question) -> UnsavedDialog {
        let (words, note, go) = match question {
            Question::Leave => (
                tr!("Save the changes to {name}?", name = name),
                tr!("What is not saved is lost."),
                tr!("Save"),
            ),
            Question::Changed => (
                tr!("Another program changed {name}", name = name),
                tr!("Saving now replaces what it wrote with the text that is here."),
                tr!("Replace"),
            ),
            Question::Gone => (
                tr!("{name} is not here any more", name = name),
                tr!("Saving now makes the file again."),
                tr!("Save"),
            ),
        };
        let content = div()
            .flex_col()
            .gap(8.)
            .p(22.)
            .child(title(&words))
            .child(text(note).text_color(kit.colors.muted));
        let bar = if question == Question::Leave {
            Bar::with(tr!("Do not save"), Message::QuickEdit(Edit::Discard))
        } else {
            Bar::default()
        };
        let node = dialog::open(ui, kit, &words, (480., None), content, &bar);
        bar.show(ui, kit, go, true, "", false);
        if question == Question::Changed {
            bar.warn(ui);
        }
        bar.focus(ui);
        UnsavedDialog { node, question }
    }
}
