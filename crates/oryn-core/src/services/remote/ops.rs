use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use oryn_words::tr;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use super::session::RemoteSession;
use crate::fs_safe::SafeRoot;
use crate::services::fs_vfs::DirListing;
use crate::vfs::types::FileItem;

const WHOLE_FILE: u64 = u64::MAX - 1;
/// How deep work on a whole folder goes, as a server can show folders that never end.
pub(crate) const MAX_DEPTH: usize = 64;

pub struct RemoteEntry {
    pub path: PathBuf,
    pub link: bool,
    pub modified: Option<u64>,
    pub item: FileItem,
}

pub struct RemoteFolder {
    pub entries: Vec<RemoteEntry>,
    /// As in [`Listing`](super::session::Listing): what the server has besides `entries`.
    pub left_out: Vec<String>,
}

pub fn list_entries(session: &RemoteSession, remote_path: &str) -> Result<RemoteFolder> {
    let norm_path = if remote_path.is_empty() {
        "/"
    } else {
        remote_path
    };
    let listing = session.list(Path::new(norm_path)).with_context(|| {
        tr!(
            "Failed to read remote directory: {folder}",
            folder = norm_path
        )
    })?;

    let mut out = Vec::with_capacity(listing.entries.len());
    for (path, stat) in listing.entries {
        let filename = match path.file_name() {
            Some(name) => name.to_string_lossy().to_string(),
            None => continue,
        };
        if filename == "." || filename == ".." {
            continue;
        }
        let is_dir = stat.is_dir;
        let size = if is_dir { None } else { stat.size };
        let mtime = stat
            .mtime
            .map(|t| {
                DateTime::<Utc>::from_timestamp(t as i64, 0)
                    .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let link = stat.link;
        out.push(RemoteEntry {
            path,
            link,
            modified: stat.mtime,
            item: FileItem {
                display: filename.clone(),
                base: filename,
                is_dir,
                size,
                mtime,
            },
        });
    }
    Ok(RemoteFolder {
        entries: out,
        left_out: listing.left_out,
    })
}

pub fn sort_items(items: &mut [FileItem]) {
    items.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.base.to_lowercase().cmp(&b.base.to_lowercase()),
    });
}

pub fn list_dir(session: &RemoteSession, remote_path: &str) -> Result<DirListing> {
    let folder = list_entries(session, remote_path)?;
    let mut file_items: Vec<FileItem> =
        folder.entries.into_iter().map(|entry| entry.item).collect();
    sort_items(&mut file_items);

    Ok(DirListing {
        ok: true,
        items: file_items,
        left_out: folder.left_out,
    })
}

pub fn mkdir(session: &RemoteSession, remote_path: &str) -> Result<()> {
    let path = Path::new(remote_path);
    session
        .mkdir(path)
        .with_context(|| format!("Failed to create remote directory: {}", remote_path))?;
    Ok(())
}

pub fn delete_file(session: &RemoteSession, remote_path: &str) -> Result<()> {
    let path = Path::new(remote_path);
    session
        .unlink(path)
        .with_context(|| format!("Failed to delete remote file: {}", remote_path))?;
    Ok(())
}

pub fn delete_dir_recursive(session: &RemoteSession, remote_path: &str) -> Result<()> {
    delete_dir(session, remote_path, 0)
}

fn delete_dir(session: &RemoteSession, remote_path: &str, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        bail!("{remote_path}: folders are nested too deep");
    }
    let path = Path::new(remote_path);
    let mut inside = None;
    if let Ok(listing) = session.list(path) {
        if !listing.left_out.is_empty() {
            bail!(
                "{remote_path} has files that Oryn cannot work with, so nothing in it was deleted: {:?}",
                listing.left_out
            );
        }
        for (sub_path, stat) in listing.entries {
            let fname = sub_path.file_name().unwrap_or_default().to_string_lossy();
            if fname == "." || fname == ".." {
                continue;
            }
            let sub_path_str = super::ftp::text(&sub_path);
            if stat.is_dir {
                if let Err(e) = delete_dir(session, &sub_path_str, depth + 1) {
                    inside.get_or_insert(e);
                }
            } else {
                let _ = session.unlink(&sub_path);
            }
        }
    }
    // What stayed inside says more than that the folder is not empty.
    session.rmdir(path).map_err(|e| {
        let what = format!("Failed to remove remote directory: {remote_path}");
        inside.unwrap_or_else(|| e.context(what))
    })
}

pub fn download_file(
    session: &RemoteSession,
    remote_path: &str,
    local_dst_path: &Path,
) -> Result<u64> {
    let (Some(parent), Some(name)) = (local_dst_path.parent(), local_dst_path.file_name()) else {
        bail!("Invalid local destination: {}", local_dst_path.display());
    };
    let mut remote_file = session
        .open(Path::new(remote_path))
        .with_context(|| format!("Failed to open remote file: {}", remote_path))?;
    std::fs::create_dir_all(parent)?;
    let total = SafeRoot::open(parent)?
        .write_file(Path::new(name), &mut remote_file, WHOLE_FILE, None)
        .with_context(|| format!("Failed to download {remote_path}"))?;
    remote_file.finish()?;
    Ok(total)
}

pub fn upload_file(
    session: &RemoteSession,
    local_src_path: &Path,
    remote_dst_path: &str,
) -> Result<u64> {
    let mut local_file = File::open(local_src_path).with_context(|| {
        format!(
            "Failed to open local source file: {}",
            local_src_path.display()
        )
    })?;

    let mut remote_file = session
        .create(Path::new(remote_dst_path))
        .with_context(|| format!("Failed to create remote destination: {}", remote_dst_path))?;

    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let n = local_file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        remote_file.write_all(&buffer[..n])?;
        total += n as u64;
    }
    remote_file.finish()?;

    Ok(total)
}
