//! The list of all files that have a tag.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::folder::tag_path;
use crate::{Crumb, Folder, Tags};

/// The files with this tag, from every folder. Those that are gone are left out.
pub fn tagged(tags: &Tags, tag: &str, now: i64) -> Folder {
    let mut folders: BTreeMap<&Path, HashSet<&str>> = BTreeMap::new();
    for file in tags.files_with(tag).map(Path::new) {
        let name = file.file_name().and_then(|name| name.to_str());
        if let (Some(folder), Some(name)) = (file.parent(), name) {
            folders.entry(folder).or_default().insert(name);
        }
    }
    let listed = folders.into_iter().filter_map(|(folder, names)| {
        let files = organza_files::list(folder, |file| names.contains(file.name));
        Some((folder.to_string_lossy().into_owned(), files.ok()?))
    });
    let trail = vec![Crumb {
        label: tag.into(),
        path: tag_path(tag),
    }];
    Folder::of_many(trail, listed.collect(), now)
}
