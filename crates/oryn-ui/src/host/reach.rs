use std::collections::HashSet;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::path::{Path, PathBuf};

use organza_files::FileId;

use super::past::Step;
use super::seal::Turn;
use super::{Task, archives, aside_in, link};
use crate::Spares;
use crate::parts::{joined, needed};
use crate::remake::new_name;
use crate::system::folded;

#[derive(Debug, Default)]
struct Paths {
    own: Vec<u64>,
    above: Vec<u64>,
}

impl Paths {
    fn of<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Paths {
        let hasher = BuildHasherDefault::<DefaultHasher>::default();
        let mut all = Paths::default();
        let mut folder = PathBuf::new();
        for path in paths {
            let path = PathBuf::from(folded(&path.to_string_lossy()));
            all.own.push(hasher.hash_one(&path));
            let parent = path.parent().unwrap_or(Path::new(""));
            if folder != parent {
                let above = parent.ancestors().map(|above| hasher.hash_one(above));
                all.above.extend(above);
                folder = parent.into();
            }
        }
        for hashes in [&mut all.own, &mut all.above] {
            hashes.sort_unstable();
            hashes.dedup();
            hashes.shrink_to_fit();
        }
        all
    }

    fn is_within(&self, other: &Paths) -> bool {
        share(&self.own, &other.own) || share(&self.above, &other.own)
    }

    fn meets(&self, other: &Paths) -> bool {
        self.is_within(other) || other.is_within(self)
    }
}

fn share(a: &[u64], b: &[u64]) -> bool {
    let (few, many) = if a.len() < b.len() { (a, b) } else { (b, a) };
    few.iter().any(|hash| many.binary_search(hash).is_ok())
}

#[derive(Debug, Default)]
pub struct Reach {
    reads: Paths,
    adds: Paths,
    writes: Paths,
}

impl Reach {
    pub fn of(task: &Task) -> Reach {
        let all = |files: &[PathBuf]| Paths::of(files.iter().map(PathBuf::as_path));
        let writes = |writes| Reach {
            writes,
            ..Reach::default()
        };
        match task {
            Task::Put {
                files, to, moves, ..
            } => {
                let new = files
                    .iter()
                    .filter_map(|file| Some(to.join(file.file_name()?)));
                let new: Vec<_> = new.collect();
                let (moved, reads) = match moves {
                    true => (&files[..], Paths::default()),
                    false => (&[][..], all(files)),
                };
                let writes = new.iter().chain(moved).map(PathBuf::as_path);
                Reach {
                    reads,
                    writes: Paths::of(writes),
                    ..Reach::default()
                }
            }
            Task::NewFolder { folder, name } | Task::NewFile { folder, name } => Reach {
                adds: Paths::of([folder.join(name).as_path()]),
                ..Reach::default()
            },
            Task::PasteAsFile { folder, pasted } => Reach {
                adds: Paths::of([folder.join(pasted.name(1)).as_path()]),
                ..Reach::default()
            },
            Task::Link(files) => {
                let new: Vec<_> = files.iter().map(|file| link::beside(file, 1)).collect();
                Reach {
                    reads: all(files),
                    adds: all(&new),
                    ..Reach::default()
                }
            }
            Task::Gather { files, name } => {
                let new = files.first().and_then(|file| file.parent());
                let new = new.map(|folder| folder.join(name));
                writes(Paths::of(files.iter().chain(&new).map(PathBuf::as_path)))
            }
            Task::Rename { folder, names } => {
                let both = names.iter().flat_map(|(old, new)| [old, new]);
                let mut both: Vec<_> = both.map(|name| folder.join(name)).collect();
                if names.len() > 1 {
                    let folders: HashSet<_> = both.iter().filter_map(|p| p.parent()).collect();
                    let aside: Vec<_> = folders.into_iter().map(aside_in).collect();
                    both.extend(aside);
                }
                writes(all(&both))
            }
            Task::Extract(files) => {
                let new: Vec<_> = files
                    .iter()
                    .filter_map(|f| archives::folder_of(f))
                    .collect();
                Reach {
                    reads: all(files),
                    adds: all(&new),
                    ..Reach::default()
                }
            }
            Task::Encrypt { files, with } => Reach::beside(files, Turn::Encrypt(with)),
            Task::Decrypt { files, with } => Reach::beside(files, Turn::Decrypt(with)),
            Task::Compress { files, name, .. } => {
                let new = files.first().and_then(|file| file.parent());
                let new = new.map(|folder| folder.join(name));
                Reach {
                    reads: all(files),
                    adds: Paths::of(new.as_deref()),
                    ..Reach::default()
                }
            }
            Task::Split { file, .. } => {
                let ending = |ending: &str| {
                    let mut path = file.clone().into_os_string();
                    path.push(ending);
                    PathBuf::from(path)
                };
                let new = [ending(".001"), ending(".sha256")];
                Reach {
                    reads: Paths::of([file.as_path()]),
                    adds: all(&new),
                    ..Reach::default()
                }
            }
            Task::Join(first) => Reach {
                reads: all(&needed(first)),
                adds: Paths::of(joined(first).as_deref()),
                ..Reach::default()
            },
            Task::Remake(files, how) => {
                let new = files
                    .iter()
                    .map(|file| file.with_file_name(new_name(file, how.format)));
                let (new, files): (Vec<_>, _) = (new.collect(), all(files));
                match how.replace {
                    true => Reach {
                        writes: files,
                        adds: all(&new),
                        ..Reach::default()
                    },
                    false => Reach {
                        reads: files,
                        adds: all(&new),
                        ..Reach::default()
                    },
                }
            }
            Task::TrashSpares(spares) => {
                let goes: Vec<_> = spares.iter().flat_map(Spares::paths).collect();
                let stays = spares.iter().flat_map(|spares| match spares {
                    Spares::Copies { stays, .. } => &stays[..],
                    Spares::Empty(_) => &[],
                });
                Reach {
                    reads: Paths::of(stays.map(|twin| twin.path.as_path())),
                    writes: all(&goes),
                    ..Reach::default()
                }
            }
            Task::Restore(items) => {
                let places = items.iter().filter_map(|item| item.place.as_ref());
                let paths = items.iter().map(|item| &item.path).chain(places);
                writes(Paths::of(paths.map(PathBuf::as_path)))
            }
            Task::Purge(items) => writes(Paths::of(items.iter().map(|item| item.path.as_path()))),
            Task::Sync(all) => {
                let from = all.iter().filter_map(|sync| sync.from.as_ref());
                Reach {
                    reads: Paths::of(from.map(|half| half.path.as_path())),
                    writes: Paths::of(all.iter().map(|sync| sync.to.as_path())),
                    ..Reach::default()
                }
            }
            Task::Rewrite(all) => Reach {
                writes: Paths::of(all.iter().map(|file| file.path.as_path())),
                ..Reach::default()
            },
            Task::KeepSums { folder, name, .. } => Reach {
                adds: Paths::of([folder.join(name).as_path()]),
                ..Reach::default()
            },
            Task::Date(files, _) => writes(all(files)),
            Task::Trash(files) | Task::Delete(files) | Task::Permit(files, _) => writes(all(files)),
            Task::Undo(_) | Task::Redo(_) => Reach::default(),
        }
    }

    fn beside(files: &[PathBuf], turn: Turn) -> Reach {
        let new: Vec<_> = files.iter().filter_map(|file| turn.target(file)).collect();
        Reach {
            reads: Paths::of(files.iter().map(PathBuf::as_path)),
            adds: Paths::of(new.iter().map(PathBuf::as_path)),
            ..Reach::default()
        }
    }

    pub fn back(steps: &[Step]) -> Reach {
        let both = |step| match step {
            &Step::Moved {
                ref before,
                ref now,
                ..
            }
            | &Step::Thrown {
                ref before,
                ref now,
            } => [Some(before), Some(now)],
            Step::Copied { path, .. } | Step::Folder(path) | Step::NoFolder(path) => {
                [Some(path), None]
            }
            Step::Dated { path, .. } => [Some(path), None],
            Step::Rewritten(file) => [Some(&file.path), None],
        };
        let paths = steps.iter().flat_map(both).flatten();
        Reach {
            writes: Paths::of(paths.map(PathBuf::as_path)),
            ..Reach::default()
        }
    }

    pub fn meets(&self, other: &Reach) -> bool {
        let one_way = |a: &Reach, b: &Reach| {
            a.writes.meets(&b.reads) || a.writes.meets(&b.adds) || a.reads.is_within(&b.adds)
        };
        self.writes.meets(&other.writes)
            || self.adds.meets(&other.adds)
            || one_way(self, other)
            || one_way(other, self)
    }
}

#[derive(Debug, Default)]
pub struct Disks(Vec<FileId>);

impl Disks {
    pub fn of(task: &Task) -> Disks {
        match task {
            Task::Put {
                files, to, moves, ..
            } => {
                let from = files.iter().filter_map(|file| file.parent());
                Disks::between(from.map(|from| (from, to.as_path())), !moves)
            }
            Task::Extract(files)
            | Task::Compress { files, .. }
            | Task::Encrypt { files, .. }
            | Task::Decrypt { files, .. }
            | Task::Remake(files, _) => {
                let folders = files.iter().filter_map(|file| file.parent());
                Disks::between(folders.map(|folder| (folder, folder)), true)
            }
            Task::Split { file, .. } | Task::Join(file) => Disks::between(
                file.parent().map(|folder| (folder, folder)).into_iter(),
                true,
            ),
            Task::Restore(items) => {
                let ways = items
                    .iter()
                    .filter_map(|item| Some((item.path.parent()?, item.place.as_ref()?.parent()?)));
                Disks::between(ways, false)
            }
            Task::Sync(all) => {
                let ways = all.iter().filter_map(|sync| {
                    let from = sync.from.as_ref()?;
                    Some((from.path.parent()?, sync.to.parent()?))
                });
                Disks::between(ways, true)
            }
            _ => Disks::default(),
        }
    }

    pub fn back(steps: &[Step]) -> Disks {
        let went = steps.iter().filter_map(Step::went);
        let folders = went.filter_map(|(before, now)| Some((now.parent()?, before.parent()?)));
        Disks::between(folders, false)
    }

    fn between<'a>(ways: impl Iterator<Item = (&'a Path, &'a Path)>, always: bool) -> Disks {
        let disk = |path: &Path| FileId::of(&path.canonicalize().ok()?).ok();
        let mut disks = Disks::default();
        for (from, to) in ways.collect::<HashSet<_>>() {
            if let (Some(from), Some(to)) = (disk(from), disk(to))
                && (always || !from.is_on_disk_of(to))
            {
                disks.add(from);
                disks.add(to);
            }
        }
        disks
    }

    fn add(&mut self, disk: FileId) {
        if !self.0.iter().any(|known| known.is_on_disk_of(disk)) {
            self.0.push(disk);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn meets(&self, other: &Disks) -> bool {
        let has = |disk: &FileId| other.0.iter().any(|known| known.is_on_disk_of(*disk));
        self.0.iter().any(has)
    }
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
