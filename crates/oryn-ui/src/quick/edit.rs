use std::path::Path;

use organza::{El, NodeId, Ui, VirtualList};
use organza_markdown::MarkdownStyle;
use organza_widgets::{CodeEditor, CodeOptions, CodePlace};

use super::SMALL;
use crate::contents::Line;
use crate::kit::Kit;
use crate::message::{Edit, Message};

pub(super) fn editor(kit: &Kit, style: &MarkdownStyle, name: &str, text: &str) -> CodeEditor {
    let window = kit.colors.window;
    let theme = organza_widgets::Theme {
        surface: window,
        border: window,
        focus: window,
        radius: 0.,
        ..kit.widgets.clone()
    };
    let inbox = kit.inbox.clone();
    let options = CodeOptions {
        text_size: SMALL,
        font: style.mono.clone(),
        colors: Some(style.code.clone()),
        tabs: text.contains("\n\t"),
        ..CodeOptions::default()
    };
    theme
        .code_editor(&language(name), text)
        .options(options)
        .on_change(move |ui, _| inbox.send(ui, Message::QuickEdit(Edit::Typed)))
}

pub(super) fn page(editor: &CodeEditor) -> El {
    editor.el().size_full()
}

pub(super) fn go_to_line(ui: &mut Ui, editor: &CodeEditor, line: usize) {
    let place = CodePlace { line, column: 0 };
    editor.select(ui, place..place);
}

pub(super) fn first_line(ui: &Ui, body: NodeId, list: &VirtualList, lines: &[Line]) -> usize {
    let top = ui.bounds(body).map_or(0., |body| body.y);
    let seen = list
        .items()
        .filter(|&(_, node)| ui.bounds(node).is_some_and(|row| row.y + row.h > top))
        .map(|(index, _)| index)
        .min();
    let up_to = &lines[..=seen.unwrap_or(0).min(lines.len().saturating_sub(1))];
    let numbers = up_to.iter().filter(|line| !line.mark.is_empty()).count();
    numbers.saturating_sub(1)
}

fn language(name: &str) -> String {
    let path = Path::new(name);
    let word = path.extension().or(path.file_name()).unwrap_or_default();
    word.to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::language;

    #[test]
    fn the_language_follows_the_name() {
        for (name, right) in [
            ("a.RS", "rs"),
            ("Dockerfile", "dockerfile"),
            ("b.tar.py", "py"),
            ("", ""),
        ] {
            assert_eq!(language(name), right);
        }
    }
}
