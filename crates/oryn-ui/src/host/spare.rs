use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use organza_files::Moved;
use oryn_words::tr;

use super::past::Step;
use super::{Desk, Id, name_of, says, selected, to_free_name, why};
use crate::{Outcome, Spares, Sum};

impl Desk {
    pub(super) fn throw_spares(&self, all: &[Spares]) -> Outcome {
        let Some(utilities) = &self.utilities else {
            return says(tr!("Nothing moved").into());
        };
        let files: Vec<PathBuf> = all.iter().flat_map(Spares::paths).collect();
        let counts = all.iter().map(|spares| spares.paths().len());
        let places = all.iter().zip(counts);
        let places = places.flat_map(|(spares, count)| (0..count).map(move |i| (spares, i)));
        let places: Vec<(&Spares, usize)> = places.collect();
        self.throw(&files, |index| {
            let (spares, place) = places[index];
            utilities.may_go(spares, place)
        })
    }

    pub(super) fn keep_sums(&self, folder: &Path, name: &str, sums: &[Sum]) -> Outcome {
        let Some(utilities) = &self.utilities else {
            return says(tr!("Nothing was made").into());
        };
        let text = utilities.list(sums);
        let mut put = |path: &Path| write_new(path, &text).map(|()| Moved::Whole);
        let made = match put(&folder.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                to_free_name(folder, OsStr::new(name), false, &mut put).map(|(path, _)| path)
            }
            done => done.map(|_| folder.join(name)),
        };
        match made.and_then(|path| Ok((Id::of(&path)?, path))) {
            Ok((id, path)) => {
                let name = name_of(&path);
                let outcome = Outcome {
                    words: tr!("Made {name}", name = name),
                    made: selected(folder, vec![name]),
                    ..Outcome::default()
                };
                self.keep(vec![Step::Copied { path, id }], false, outcome)
            }
            Err(error) => says(tr!(
                "Cannot make {name}: {why}",
                name = name,
                why = why(&error)
            )),
        }
    }
}

fn write_new(path: &Path, text: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(text);
    drop(file);
    written.inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}
