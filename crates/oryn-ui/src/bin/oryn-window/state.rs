//! What the window looked like when it was closed, to open it so again. The
//! file has a line with a name and a value for each thing. What is not in it,
//! or cannot be read, is as in a new window.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use organza_files::{Sort, SortKey};
use oryn_ui::{Mode, RowHeight, View};

const MODES: [(&str, Mode); 2] = [("list", Mode::List), ("grid", Mode::Grid)];
const ROWS: [(&str, RowHeight); 3] = [
    ("compact", RowHeight::Compact),
    ("normal", RowHeight::Normal),
    ("roomy", RowHeight::Roomy),
];
const KEYS: [(&str, SortKey); 3] = [
    ("name", SortKey::Name),
    ("modified", SortKey::Modified),
    ("size", SortKey::Size),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub view: View,
    pub folder: Option<PathBuf>,
}

impl State {
    pub fn load(path: &Path) -> State {
        let text = fs::read_to_string(path).unwrap_or_default();
        State::read(&text)
    }

    /// Writes the file whole or not at all.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Another window may be closing too.
        let part = path.with_extension(format!("{}.part", std::process::id()));
        fs::write(&part, self.write())?;
        fs::rename(part, path)
    }

    fn read(text: &str) -> State {
        let mut state = State::default();
        let view = &mut state.view;
        for (name, value) in text.split('\n').filter_map(|line| line.split_once('=')) {
            match name {
                "mode" => pick(&MODES, value, &mut view.mode),
                "row" => pick(&ROWS, value, &mut view.row),
                "sort" => pick(&KEYS, value, &mut view.sort.key),
                "descending" => read(value, &mut view.sort.descending),
                "icon" => {
                    read(value, &mut view.icon);
                    if !view.icon.is_finite() {
                        view.icon = View::default().icon;
                    }
                }
                "sidebar" => read(value, &mut view.sidebar),
                "details" => read(value, &mut view.details),
                "folder" => state.folder = Some(value.into()),
                _ => {}
            }
        }
        state
    }

    fn write(&self) -> String {
        let view = &self.view;
        let Sort { key, descending } = view.sort;
        let mut text = format!(
            "mode={}\nrow={}\nsort={}\ndescending={descending}\nicon={}\nsidebar={}\ndetails={}\n",
            word(&MODES, view.mode),
            word(&ROWS, view.row),
            word(&KEYS, key),
            view.icon,
            view.sidebar,
            view.details,
        );
        // A name may have a line break in it.
        let folder = self.folder.as_deref().and_then(Path::to_str);
        if let Some(folder) = folder.filter(|folder| !folder.contains('\n')) {
            text.push_str(&format!("folder={folder}\n"));
        }
        text
    }
}

fn pick<T: Copy>(words: &[(&str, T)], word: &str, to: &mut T) {
    if let Some((_, value)) = words.iter().find(|(w, _)| *w == word) {
        *to = *value;
    }
}

fn read<T: std::str::FromStr>(word: &str, to: &mut T) {
    if let Ok(value) = word.parse() {
        *to = value;
    }
}

fn word<'a, T: PartialEq>(words: &[(&'a str, T)], value: T) -> &'a str {
    let found = words.iter().find(|(_, v)| *v == value);
    found.map_or("", |(word, _)| word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_again() {
        let view = View {
            mode: Mode::List,
            row: RowHeight::Roomy,
            sort: Sort {
                key: SortKey::Modified,
                descending: true,
            },
            icon: 87.5,
            sidebar: false,
            details: false,
            ..View::default()
        };
        let folder = Some("/tmp/a = b/Ёлка\r".into());
        let state = State { view, folder };
        assert_eq!(State::read(&state.write()), state);
        let state = State {
            folder: Some("/tmp/a\nmode=grid".into()),
            ..state
        };
        assert_eq!(State::read(&state.write()).folder, None);
    }

    #[test]
    fn what_cannot_be_read_is_as_in_a_new_window() {
        let text = "mode=tiles\nicon=NaN\nsidebar=maybe\nno value\nother=1\nrow=compact";
        let mut right = State::default();
        right.view.row = RowHeight::Compact;
        assert_eq!(State::read(text), right);
        assert_eq!(State::load(Path::new("/no/such/file")), State::default());
    }
}
