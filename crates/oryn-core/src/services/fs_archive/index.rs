use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use oryn_words::tr;
use zip::result::ZipError;

use super::{
    each_tar_entry, header_times::HeaderTimes, is_finder_folder, known_kind, modified_from,
    parts_of, sevenz, tar_modified, Guard, Picks, Stoppable,
};
use crate::services::archive_format::{tar_stream, ArchiveKind};
use crate::vfs::is_plain_name;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: Option<i64>,
}

struct Entry {
    path: String,
    folder: bool,
    size: u64,
    packed: u64,
    modified: Option<i64>,
}

pub struct Index {
    entries: Vec<Entry>,
    seekable: bool,
    len: u64,
}

impl Index {
    pub fn read(archive: &Path, step: &dyn Fn(u64) -> bool) -> Result<Index> {
        let kind = known_kind(archive)?;
        let file = File::open(archive)?;
        let len = file.metadata()?.len();
        let cancelled = || !step(0);
        let guard = Guard::new(len, &cancelled);
        let file = Stoppable::new(file, step);
        let mut index = Index {
            entries: Vec::new(),
            seekable: matches!(kind, ArchiveKind::Zip),
            len,
        };
        let read = match kind {
            ArchiveKind::Zip => index.read_zip(file, &guard),
            ArchiveKind::Tar(codec) => tar_stream(codec, file)
                .map_err(anyhow::Error::from)
                .and_then(|stream| index.read_tar(guard.stream(stream), &guard)),
            ArchiveKind::SevenZ => index.read_7z(file, &guard),
        };
        read.map_err(|error| guard.check().err().unwrap_or(error))?;
        Ok(index)
    }

    fn read_zip(
        &mut self,
        file: impl std::io::Read + std::io::Seek,
        guard: &Guard<'_>,
    ) -> Result<()> {
        let archive = zip::ZipArchive::new(BufReader::new(file)).map_err(|error| match error {
            ZipError::InvalidArchive(_) => {
                anyhow!(tr!("it is damaged, or it is not a ZIP archive"))
            }
            other => other.into(),
        })?;
        guard.expect(archive.len())?;
        let mut headers = Vec::with_capacity(archive.len());
        for i in 0..archive.len() {
            let entry = archive.by_index_data(i)?;
            let name = entry.name()?.replace('\\', "/");
            let folder = entry.is_dir() || name.ends_with('/');
            let sizes = (entry.size(), entry.compressed_size());
            if self.add(&name, folder, sizes, None) {
                headers.push((entry.central_header_start(), entry.last_modified()));
            }
        }
        let mut times = HeaderTimes::new(archive.into_inner())?;
        for (entry, (header, date)) in self.entries.iter_mut().zip(headers) {
            guard.entry()?;
            entry.modified = modified_from(times.modified(header)?, date).map(seconds);
        }
        Ok(())
    }

    fn read_tar(&mut self, stream: impl std::io::Read, guard: &Guard<'_>) -> Result<()> {
        each_tar_entry(&mut tar::Archive::new(stream), guard, |entry| {
            let kind = entry.header().entry_type();
            if kind.is_file() || kind.is_dir() || kind.is_symlink() || kind.is_hard_link() {
                let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
                let modified = tar_modified(entry);
                self.add(&name, kind.is_dir(), (entry.size(), 0), modified);
            }
            Ok(false)
        })
    }

    fn read_7z(
        &mut self,
        file: impl std::io::Read + std::io::Seek,
        guard: &Guard<'_>,
    ) -> Result<()> {
        let reader = sevenz::open_in(file)?;
        let files = &reader.archive().files;
        guard.expect(files.len())?;
        for entry in files.iter().filter(|entry| !entry.is_anti_item()) {
            let name = entry.name().replace('\\', "/");
            let modified = sevenz::modified(entry);
            self.add(&name, entry.is_directory(), (entry.size(), 0), modified);
        }
        Ok(())
    }

    fn add(
        &mut self,
        name: &str,
        folder: bool,
        (size, packed): (u64, u64),
        modified: Option<SystemTime>,
    ) -> bool {
        let parts = parts_of(name);
        if parts.is_empty() || !parts.iter().all(|part| is_plain_name(part)) {
            return false;
        }
        let path: PathBuf = parts.iter().collect();
        if is_finder_folder(&path, folder) {
            return false;
        }
        self.entries.push(Entry {
            path: parts.join("/"),
            folder,
            size: if folder { 0 } else { size },
            packed,
            modified: modified.map(seconds),
        });
        true
    }

    pub fn folder(&self, inner: &str) -> Option<Vec<Member>> {
        let folder = parts_of(inner);
        let prefix = match &folder[..] {
            [] => String::new(),
            parts => format!("{}/", parts.join("/")),
        };
        let mut there = folder.is_empty();
        let mut members: Vec<Member> = Vec::new();
        let mut known: HashMap<&str, usize> = HashMap::new();
        let mut dated = HashSet::new();
        for entry in &self.entries {
            let Some(rest) = entry.path.strip_prefix(&prefix) else {
                there |= entry.folder && prefix.strip_suffix('/') == Some(&entry.path);
                continue;
            };
            there = true;
            let (name, below) = rest.split_once('/').unwrap_or((rest, ""));
            let own = below.is_empty();
            let at = *known.entry(name).or_insert_with(|| {
                members.push(Member {
                    name: name.into(),
                    folder: false,
                    size: 0,
                    modified: None,
                });
                members.len() - 1
            });
            let member = &mut members[at];
            member.folder |= !own || entry.folder;
            if own && (entry.modified.is_some() || !member.folder) {
                member.modified = entry.modified;
                dated.insert(at);
            } else if !dated.contains(&at) {
                member.modified = member.modified.max(entry.modified);
            }
            member.size = if member.folder { 0 } else { entry.size };
        }
        there.then_some(members)
    }

    pub fn read_for(&self, picks: &Picks) -> u64 {
        if !self.seekable {
            return self.len;
        }
        self.picked(picks).map(|entry| entry.packed).sum()
    }

    pub fn size_of(&self, picks: &Picks) -> u64 {
        self.picked(picks).map(|entry| entry.size).sum()
    }

    fn picked<'a>(&'a self, picks: &'a Picks) -> impl Iterator<Item = &'a Entry> {
        let is_in = |entry: &&Entry| picks.depth_of(&parts_of(&entry.path)).is_some();
        self.entries.iter().filter(is_in)
    }
}

fn seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
