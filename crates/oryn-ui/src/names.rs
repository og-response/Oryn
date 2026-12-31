use std::collections::{HashMap, HashSet};

use organza::{NodeId, Slot, Ui, div};
use organza_files::Listing;
use oryn_words::tr;

use crate::dialog::{self, Bar, field, title, typed};
use crate::folder::Open;
use crate::kit::{Kit, at};
use crate::system::{WINDOWS, folded};
use crate::work::Work;

const LONGEST: usize = 255;

fn never(name: &str, windows: bool, hidden: bool) -> Option<&'static str> {
    let length = if windows {
        name.encode_utf16().count()
    } else {
        name.len()
    };
    if name.trim().is_empty() {
        Some(tr!("It needs a name."))
    } else if windows && name.contains(|c: char| c < ' ' || r#"/\:*?"<>|"#.contains(c)) {
        Some(tr!(r#"A name cannot have any of / \ : * ? " < > | in it."#))
    } else if name.contains(['/', '\0']) {
        Some(tr!("A name cannot have a / in it."))
    } else if matches!(name, "." | "..") {
        Some(tr!("The system keeps this name for itself."))
    } else if name.starts_with('.') && !hidden {
        Some(tr!("A name that starts with a dot would hide it."))
    } else if windows && name.ends_with(['.', ' ']) {
        Some(tr!("A name cannot end with a dot or a space."))
    } else if windows && is_device(name) {
        Some(tr!("Windows keeps this name for itself."))
    } else if length > LONGEST {
        Some(tr!("The name is too long."))
    } else {
        None
    }
}

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |port| {
        let number = stem.strip_prefix(port).unwrap_or_default();
        matches!(number.as_bytes(), [b'1'..=b'9'])
    };
    matches!(&stem[..], "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

pub(crate) fn split(name: &str, folder: bool) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && !folder => name.split_at(dot),
        _ => (name, ""),
    }
}

#[derive(Default)]
pub(crate) struct Taken {
    names: HashSet<String>,
    hidden: bool,
}

impl Taken {
    pub fn new(entries: &Listing, hidden: bool, goes: impl Fn(u32) -> bool) -> Taken {
        let stay = (0..entries.len()).filter(|&i| !goes(i as u32));
        Taken {
            names: stay.map(|i| folded(entries.get(i).name)).collect(),
            hidden,
        }
    }

    pub fn beside_chosen(open: &Open, hidden: bool) -> HashMap<String, Taken> {
        let new = |entry| {
            let taken = Taken {
                hidden,
                ..Taken::default()
            };
            (open.parent(entry).to_string(), taken)
        };
        let mut all: HashMap<String, Taken> = open.chosen().map(new).collect();
        for entry in 0..open.entries.len() as u32 {
            if let Some(taken) = all.get_mut(open.parent(entry))
                && !open.selection.contains(entry)
            {
                taken.take(open.entries.get(entry as usize).name);
            }
        }
        all
    }

    pub fn take(&mut self, name: &str) -> bool {
        self.names.insert(folded(name))
    }

    pub fn trouble(&self, name: &str) -> Option<&'static str> {
        let taken = || self.names.contains(&folded(name));
        never(name, WINDOWS, self.hidden).or_else(|| taken().then_some(tr!("This name is taken.")))
    }
}

pub(crate) struct NameDialog {
    kit: Kit,
    pub node: NodeId,
    folder: String,
    old: Option<String>,
    taken: Taken,
    name: Slot,
    bar: Bar,
}

impl NameDialog {
    pub fn rename(
        ui: &mut Ui,
        kit: &Kit,
        folder: &str,
        old: &str,
        is_folder: bool,
        taken: Taken,
    ) -> NameDialog {
        let stem = split(old, is_folder).0.len();
        NameDialog::open(ui, kit, folder, Some(old), (old, stem), taken)
    }

    pub fn new_folder(ui: &mut Ui, kit: &Kit, folder: &str, taken: Taken) -> NameDialog {
        let free = |name: &String| taken.trouble(name).is_none();
        let mut names = (1..).map(|n| {
            if n == 1 {
                tr!("New folder").into()
            } else {
                format!("{} {n}", tr!("New folder"))
            }
        });
        let name = names.find(free).unwrap_or_default();
        NameDialog::open(ui, kit, folder, None, (&name, name.len()), taken)
    }

    fn open(
        ui: &mut Ui,
        kit: &Kit,
        folder: &str,
        old: Option<&str>,
        start: (&str, usize),
        taken: Taken,
    ) -> NameDialog {
        let (name, bar) = (Slot::default(), Bar::default());
        let words = if old.is_some() {
            tr!("Rename")
        } else {
            tr!("New folder")
        };
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(words))
            .child(field(kit, tr!("Name"), start.0, &name));
        let node = dialog::open(ui, kit, words, (440., None), content, &bar);
        ui.focus(at(&name));
        ui.set_input_selection(at(&name), 0..start.1);
        let dialog = NameDialog {
            kit: kit.clone(),
            node,
            folder: folder.into(),
            old: old.map(Into::into),
            taken,
            name,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    pub fn show(&self, ui: &mut Ui) {
        let trouble = self.taken.trouble(&typed(ui, &self.name));
        let go = if self.old.is_some() {
            tr!("Rename")
        } else {
            tr!("Create")
        };
        let (note, works) = (trouble.unwrap_or_default(), trouble.is_none());
        self.bar.show(ui, &self.kit, go, works, note, true);
    }

    pub fn work(&self, ui: &Ui) -> Result<Option<Work>, ()> {
        let name = typed(ui, &self.name);
        if self.taken.trouble(&name).is_some() {
            return Err(());
        }
        let folder = self.folder.clone();
        Ok(match &self.old {
            None => Some(Work::NewFolder { folder, name }),
            Some(old) if *old == name => None,
            Some(old) => Some(Work::Rename {
                folder,
                names: vec![(old.clone(), name)],
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::tests::listing;

    #[test]
    fn a_name_is_split_at_its_last_dot_unless_it_starts_there() {
        for (name, folder, parts) in [
            ("a.tar.gz", false, ("a.tar", ".gz")),
            ("Ёлка", false, ("Ёлка", "")),
            (".profile", false, (".profile", "")),
            ("v1.2", true, ("v1.2", "")),
        ] {
            assert_eq!(split(name, folder), parts);
        }
    }

    #[test]
    fn a_name_that_is_taken_or_that_no_file_can_have_is_told() {
        let entries = listing(&["Ёлка.txt", "b.txt"]);
        let mut taken = Taken::new(&entries, false, |i| entries.get(i as usize).name == "b.txt");
        let linux = cfg!(target_os = "linux");
        assert_eq!(taken.trouble("ёлка.TXT").is_none(), linux, "capitals");
        assert!(taken.trouble("Ёлка.txt").is_some());
        assert_eq!(taken.trouble("b.txt"), None, "it goes");
        assert!(taken.take("b.txt") && !taken.take("b.txt"));
        for bad in ["", "  ", "a/b", ".hidden", ".."] {
            assert!(taken.trouble(bad).is_some(), "{bad:?}");
        }
    }

    #[test]
    fn each_system_has_names_that_no_file_can_have() {
        let long = "ы".repeat(256);
        for (name, windows, unix) in [
            ("a b.txt", true, true),
            ("a:b", false, true),
            ("a\\b", false, true),
            ("what?", false, true),
            ("a\tb", false, true),
            ("a.", false, true),
            ("a ", false, true),
            ("Nul", false, true),
            ("com1.txt", false, true),
            ("com0", true, true),
            ("console", true, true),
            ("a/b", false, false),
            (long.as_str(), false, false),
            (&long[2..], true, false),
            (&long[258..], true, true),
        ] {
            let free = |on_windows| never(name, on_windows, false).is_none();
            assert_eq!(free(true), windows, "{name:?} on Windows");
            assert_eq!(free(false), unix, "{name:?} elsewhere");
        }
    }

    #[test]
    fn a_name_can_start_with_a_dot_where_hidden_files_are_shown() {
        for windows in [true, false] {
            assert!(never(".env", windows, false).is_some());
            assert_eq!(never(".env", windows, true), None);
            for name in [".", ".."] {
                assert!(never(name, windows, true).is_some(), "{name:?}");
            }
        }
    }
}
