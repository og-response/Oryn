use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::{FileView, Mode, RowHeight, View};
use organza_files::{Sort, SortKey};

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
    pub files: FileView,
    pub folder: Option<PathBuf>,
}

impl State {
    pub fn load(path: &Path) -> State {
        let text = fs::read_to_string(path).unwrap_or_default();
        State::read(&text)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let part = path.with_extension(format!("{}.part", std::process::id()));
        fs::write(&part, self.write())?;
        fs::rename(part, path)
    }

    fn read(text: &str) -> State {
        let mut state = State::default();
        let (view, files) = (&mut state.view, &mut state.files);
        for (name, value) in text.split('\n').filter_map(|line| line.split_once('=')) {
            match name {
                "mode" => pick(&MODES, value, &mut files.mode),
                "row" => pick(&ROWS, value, &mut files.row),
                "sort" => pick(&KEYS, value, &mut files.sort.key),
                "descending" => read(value, &mut files.sort.descending),
                "icon" => {
                    read(value, &mut files.icon);
                    if !files.icon.is_finite() {
                        files.icon = FileView::default().icon;
                    }
                }
                "sidebar" => read(value, &mut view.sidebar),
                "details" => read(value, &mut view.details),
                "hidden" => read(value, &mut files.hidden),
                "folder" => state.folder = Some(value.into()),
                _ => {}
            }
        }
        state
    }

    fn write(&self) -> String {
        let (view, files) = (&self.view, &self.files);
        let Sort { key, descending } = files.sort;
        let mut text = format!(
            "mode={}\nrow={}\nsort={}\ndescending={descending}\nicon={}\nsidebar={}\ndetails={}\nhidden={}\n",
            word(&MODES, files.mode),
            word(&ROWS, files.row),
            word(&KEYS, key),
            files.icon,
            view.sidebar,
            view.details,
            files.hidden,
        );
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
        let files = FileView {
            mode: Mode::List,
            row: RowHeight::Roomy,
            sort: Sort {
                key: SortKey::Modified,
                descending: true,
            },
            icon: 87.5,
            hidden: true,
        };
        let view = View {
            sidebar: false,
            details: false,
            ..View::default()
        };
        let folder = Some("/tmp/a = b/Ёлка\r".into());
        let state = State {
            view,
            files,
            folder,
        };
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
        right.files.row = RowHeight::Compact;
        assert_eq!(State::read(text), right);
        assert_eq!(State::load(Path::new("/no/such/file")), State::default());
    }
}
