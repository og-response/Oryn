use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::{Fact, FactSet, FileView, FolderViews, Look, Mode, OtherPane, RowHeight, View, Window};
use organza_files::{Sort, SortKey};

const MODES: [(&str, Mode); 3] = [
    ("list", Mode::List),
    ("grid", Mode::Grid),
    ("columns", Mode::Columns),
];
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

/// The names of what is kept of the other pane begin with this.
const OTHER: &str = "other.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub view: View,
    /// The view and the folder of the active pane.
    pub files: FileView,
    pub folder: Option<PathBuf>,
    pub other: Option<OtherPane>,
    pub own: FolderViews,
}

impl State {
    /// What to keep of a window that closes.
    pub fn of(window: &Window) -> State {
        State {
            view: window.view(),
            files: window.file_view(),
            folder: window.path().map(PathBuf::from),
            other: window.other(),
            own: window.folder_views(),
        }
    }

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
        let (mut other, mut shown) = (OtherPane::default(), None);
        let mut own = Vec::new();
        for (name, value) in text.split('\n').filter_map(|line| line.split_once('=')) {
            if let Some(name) = name.strip_prefix(OTHER) {
                match name {
                    "shown" => shown = value.parse().ok(),
                    "right" => read(value, &mut other.right),
                    "folder" => other.folder = Some(value.into()),
                    name => read_files(name, value, &mut other.files),
                }
                continue;
            }
            match name {
                "sidebar" => read(value, &mut state.view.sidebar),
                "details" => read(value, &mut state.view.details),
                "folder" => state.folder = Some(value.into()),
                "own" => own.extend(read_look(value)),
                name => read_files(name, value, &mut state.files),
            }
        }
        state.own = FolderViews::new(own);
        state.other = shown.map(|shown| OtherPane { shown, ..other });
        state
    }

    fn write(&self) -> String {
        let view = &self.view;
        let mut text = write_files("", &self.files);
        text += &format!("sidebar={}\ndetails={}\n", view.sidebar, view.details);
        text += &write_folder("", self.folder.as_deref().and_then(Path::to_str));
        if let Some(other) = &self.other {
            text += &format!(
                "{OTHER}shown={}\n{OTHER}right={}\n",
                other.shown, other.right
            );
            text += &write_files(OTHER, &other.files);
            text += &write_folder(OTHER, other.folder.as_deref());
        }
        let own = self.own.all();
        text.extend(own.iter().filter_map(|(path, look)| write_look(path, look)));
        text
    }
}

fn read_look(line: &str) -> Option<(PathBuf, Look)> {
    let mut parts = line.splitn(6, ' ');
    let mut view = FileView::default();
    for name in ["mode", "row", "sort", "descending", "icon"] {
        read_files(name, parts.next()?, &mut view);
    }
    let path = parts.next().filter(|path| !path.is_empty())?;
    Some((path.into(), Look::of(&view)))
}

fn write_look(path: &Path, look: &Look) -> Option<String> {
    let path = path.to_str().filter(|path| !path.contains('\n'))?;
    let (mode, row) = (word(&MODES, look.mode), word(&ROWS, look.row));
    let Sort { key, descending } = look.sort;
    let (key, icon) = (word(&KEYS, key), look.icon);
    Some(format!(
        "own={mode} {row} {key} {descending} {icon} {path}\n"
    ))
}

/// Reads one of the lines of [`write_files`].
fn read_files(name: &str, value: &str, files: &mut FileView) {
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
        "hidden" => read(value, &mut files.hidden),
        "groups" => read(value, &mut files.groups),
        "facts" => files.facts = read_facts(value),
        _ => {}
    }
}

const FACTS: [(&str, Fact); 4] = [
    ("modified", Fact::Modified),
    ("pixels", Fact::Pixels),
    ("length", Fact::Length),
    ("size", Fact::Size),
];

fn read_facts(value: &str) -> FactSet {
    let named = |name: &str| value.split(' ').any(|word| word == name);
    let shown = FACTS.iter().filter(|(name, _)| named(name));
    shown.fold(FactSet::none(), |facts, (_, fact)| facts.turned(*fact))
}

fn write_facts(facts: FactSet) -> String {
    let shown = FACTS.iter().filter(|(_, fact)| facts.has(*fact));
    let names: Vec<&str> = shown.map(|(name, _)| *name).collect();
    names.join(" ")
}

fn write_files(of: &str, files: &FileView) -> String {
    let Sort { key, descending } = files.sort;
    let facts = match files.facts == FileView::default().facts {
        true => String::new(),
        false => format!("{of}facts={}\n", write_facts(files.facts)),
    };
    let groups = if files.groups {
        format!("{of}groups=true\n")
    } else {
        String::new()
    };
    format!(
        "{of}mode={}\n{of}row={}\n{of}sort={}\n{of}descending={descending}\n{of}icon={}\n{of}hidden={}\n{groups}{facts}",
        word(&MODES, files.mode),
        word(&ROWS, files.row),
        word(&KEYS, key),
        files.icon,
        files.hidden,
    )
}

fn write_folder(of: &str, folder: Option<&str>) -> String {
    let folder = folder.filter(|folder| !folder.contains('\n'));
    folder.map_or(String::new(), |folder| format!("{of}folder={folder}\n"))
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
            groups: true,
            facts: FactSet::default().turned(Fact::Size).turned(Fact::Length),
            ..FileView::default()
        };
        let view = View {
            sidebar: false,
            details: false,
            ..View::default()
        };
        let folder = Some("/tmp/a = b/Ёлка\r".into());
        let mut state = State {
            view,
            files,
            folder,
            other: None,
            own: FolderViews::default(),
        };
        state.own.set(&"/tmp/a = b/Ёлка\r".into(), Look::of(&files));
        state.own.set(&"/".into(), Look::of(&FileView::default()));
        assert_eq!(State::read(&state.write()), state);
        for (shown, right) in [(true, false), (false, true)] {
            state.other = Some(OtherPane {
                shown,
                right,
                files: FileView {
                    icon: 200.,
                    mode: Mode::Columns,
                    ..FileView::default()
                },
                folder: Some("/tmp/other = c".into()),
            });
            assert_eq!(State::read(&state.write()), state);
        }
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

    #[test]
    fn a_file_from_before_two_panes_is_read_and_so_is_a_new_one_by_an_old_oryn() {
        let old = "mode=list\nrow=roomy\nsort=size\ndescending=true\nicon=90\nhidden=true\n\
                   sidebar=false\ndetails=true\nfolder=/tmp\n";
        let mut state = State::read(old);
        assert_eq!(state.folder, Some("/tmp".into()));
        assert_eq!(state.files.mode, Mode::List);
        assert_eq!(state.other, None);
        assert_eq!(state.write(), old, "with one pane nothing is new");
        state.other = Some(OtherPane::default());
        let text = state.write();
        // What an old one does not know comes after, under names it passes over.
        let new = text.strip_prefix(old).expect("the lines of before");
        assert!(new.lines().all(|line| line.starts_with(OTHER)));
    }

    #[test]
    fn a_look_that_is_broken_is_left_out() {
        for line in ["own=", "own=list", "own=list compact name true 80 "] {
            assert_eq!(State::read(line), State::default(), "{line}");
        }
    }

    #[test]
    fn another_pane_that_is_broken_leaves_the_rest_as_it_is() {
        let read = |lines: &str| State::read(&format!("folder=/tmp\n{lines}"));
        for lines in [
            "other.shown=maybe\nother.folder=/",
            "other.\nother.mode=list",
        ] {
            assert_eq!(read(lines), read(""), "{lines}");
        }
        let state = read("other.shown=true\nother.mode=tiles\nother.icon=inf\nother.x=1");
        let other = OtherPane {
            shown: true,
            ..OtherPane::default()
        };
        assert_eq!(state.other, Some(other));
        assert_eq!(state.folder, Some("/tmp".into()));
    }
}
