//! Names for files: which ones can be given, and the dialog that asks for one.

use std::collections::HashSet;

use organza::{NodeId, Slot, Ui, div};
use organza_files::Listing;

use crate::dialog::{self, Bar, field, title, typed};
use crate::kit::{Kit, at};
use crate::work::Work;

/// The most bytes in a name.
const LONGEST: usize = 255;

/// The name without its ending, and the ending with its dot. A folder has none.
pub(crate) fn split(name: &str, folder: bool) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && !folder => name.split_at(dot),
        _ => (name, ""),
    }
}

/// The names that are taken in a folder, for a disk that takes "a" and "A" for
/// one.
#[derive(Default)]
pub(crate) struct Taken(HashSet<String>);

impl Taken {
    /// The names in the folder but those that `goes` says will be free.
    pub fn new(entries: &Listing, goes: impl Fn(u32) -> bool) -> Taken {
        let stay = (0..entries.len()).filter(|&i| !goes(i as u32));
        Taken(stay.map(|i| entries.get(i).name.to_lowercase()).collect())
    }

    /// Takes a name. Returns whether it was free.
    pub fn take(&mut self, name: &str) -> bool {
        self.0.insert(name.to_lowercase())
    }

    /// Why a file cannot get this name.
    pub fn trouble(&self, name: &str) -> Option<&'static str> {
        if name.trim().is_empty() {
            Some("It needs a name.")
        } else if name.contains('/') || name.contains('\0') {
            Some("A name cannot have a / in it.")
        } else if name.starts_with('.') {
            Some("A name that starts with a dot would hide it.")
        } else if name.len() > LONGEST {
            Some("The name is too long.")
        } else if self.0.contains(&name.to_lowercase()) {
            Some("This name is taken.")
        } else {
            None
        }
    }
}

/// The dialog that asks for the name of one file or of a new folder.
pub(crate) struct NameDialog {
    kit: Kit,
    pub node: NodeId,
    folder: String,
    /// The name it has now. A new folder has none.
    old: Option<String>,
    taken: Taken,
    name: Slot,
    bar: Bar,
}

impl NameDialog {
    /// Asks for another name for `old` in `folder`, whose stem is selected.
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

    /// Asks for the name of a new folder.
    pub fn new_folder(ui: &mut Ui, kit: &Kit, folder: &str, taken: Taken) -> NameDialog {
        let free = |name: &String| taken.trouble(name).is_none();
        let mut names = (1..).map(|n| {
            if n == 1 {
                "New folder".into()
            } else {
                format!("New folder {n}")
            }
        });
        let name = names.find(free).unwrap_or_default();
        NameDialog::open(ui, kit, folder, None, (&name, name.len()), taken)
    }

    /// `start` is what stands in the field, and how much of it is selected.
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
            "Rename"
        } else {
            "New folder"
        };
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(words))
            .child(field(kit, "Name", start.0, &name));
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

    /// Says whether the name in the field can be given.
    pub fn show(&self, ui: &mut Ui) {
        let trouble = self.taken.trouble(&typed(ui, &self.name));
        let go = if self.old.is_some() {
            "Rename"
        } else {
            "Create"
        };
        let (note, works) = (trouble.unwrap_or_default(), trouble.is_none());
        self.bar.show(ui, &self.kit, go, works, note, true);
    }

    /// What to do with the name in the field: nothing if it stays as it is.
    /// An error when it cannot be given.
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
        let mut taken = Taken::new(&entries, |i| entries.get(i as usize).name == "b.txt");
        assert!(taken.trouble("ёлка.TXT").is_some(), "capitals do not count");
        assert_eq!(taken.trouble("b.txt"), None, "it goes");
        assert!(taken.take("B.txt") && !taken.take("b.txt"));
        let long = "ы".repeat(128);
        for bad in ["", "  ", "a/b", ".hidden", "..", long.as_str()] {
            assert!(taken.trouble(bad).is_some(), "{bad:?}");
        }
        assert_eq!(taken.trouble(&long[2..]), None);
    }
}
