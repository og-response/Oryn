use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Archives, Inside, Packed, Step, Weight};
use crate::{Packing, Troubles};

type Extract = dyn Fn(&Path, &Path) -> Result<Troubles, String> + Send + Sync;

/// An archive that opens is a file here whose text is the path of a folder: what is in the folder
/// stands for what is in the archive.
pub struct Fake {
    pub extract: Box<Extract>,
    pub fails: Option<&'static str>,
    pub stops: Arc<AtomicBool>,
    pub troubles: Troubles,
}

pub fn puts(names: &'static [&'static str]) -> Fake {
    fake(move |_, to| {
        for name in names {
            let path = to.join(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, *name).expect("a file");
        }
        Ok(Troubles::default())
    })
}

pub fn fake(
    extract: impl Fn(&Path, &Path) -> Result<Troubles, String> + Send + Sync + 'static,
) -> Fake {
    Fake {
        extract: Box::new(extract),
        fails: None,
        stops: Arc::default(),
        troubles: Troubles::default(),
    }
}

pub fn pack(archive: &Path, contents: &Path) {
    fs::write(archive, contents.to_str().expect("a path")).expect("an archive");
}

fn contents(archive: &Path, folder: &str) -> Result<PathBuf, String> {
    let contents = fs::read_to_string(archive).map_err(|error| error.to_string())?;
    let folder = Path::new(&contents).join(folder);
    let there = !contents.is_empty() && folder.is_dir();
    there.then_some(folder).ok_or("it is damaged".into())
}

impl Archives for Fake {
    fn extract(&self, archive: &Path, to: &Path, step: &mut Step) -> Result<Troubles, String> {
        let done = (self.extract)(archive, to);
        step(1);
        done
    }

    fn compress(
        &self,
        files: &[PathBuf],
        to: &Path,
        packing: Packing,
        step: &mut Step,
    ) -> Result<(), String> {
        let names = files.iter().filter_map(|file| file.file_name()?.to_str());
        let names: Vec<_> = names.collect();
        let text = format!("{} {:?}", names.join(" "), packing.level);
        fs::write(to, text).map_err(|error| error.to_string())?;
        if self.stops.load(Ordering::Relaxed) || !step(1) {
            return Err("Cancelled".into());
        }
        self.fails.map_or(Ok(()), |why| Err(why.into()))
    }

    fn split(&self, path: &Path) -> Option<(PathBuf, String)> {
        let is_archive = |path: &&Path| path.extension().is_some_and(|e| e == "zip");
        let archive = path.ancestors().filter(is_archive).find(|p| p.is_file())?;
        let parts = path.strip_prefix(archive).ok()?.iter();
        let parts: Vec<_> = parts.filter_map(|part| part.to_str()).collect();
        Some((archive.into(), parts.join("/")))
    }

    fn list(&self, archive: &Path, folder: &str) -> Result<Vec<Packed>, String> {
        let files = fs::read_dir(contents(archive, folder)?).expect("a folder");
        let packed = files.map(|file| {
            let file = file.expect("a file");
            let facts = file.metadata().expect("its facts");
            Packed {
                name: file.file_name().into_string().expect("a name"),
                folder: facts.is_dir(),
                size: facts.len(),
                modified: 60,
            }
        });
        Ok(packed.collect())
    }

    fn weigh(&self, files: &Inside) -> Result<Weight, String> {
        let folder = contents(&files.archive, &files.folder)?;
        let sizes = files.names.iter().map(|name| {
            let facts = fs::metadata(folder.join(name));
            facts.map_or(0, |facts| facts.len())
        });
        let whole = sizes.sum();
        Ok(Weight {
            read: whole,
            written: whole,
        })
    }

    fn take_out(&self, files: &Inside, to: &Path, step: &mut Step) -> Result<Troubles, String> {
        let folder = contents(&files.archive, &files.folder)?;
        for name in files.names.iter().filter(|name| folder.join(name).exists()) {
            let copied = organza_files::copy(&folder.join(name), &to.join(name), &mut |_| true);
            copied.map_err(|error| error.to_string())?;
        }
        if self.stops.load(Ordering::Relaxed) || !step(1) {
            return Err("Cancelled".into());
        }
        match self.fails {
            Some(why) => Err(why.into()),
            None => Ok(self.troubles.clone()),
        }
    }
}
