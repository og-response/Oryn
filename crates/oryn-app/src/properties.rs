//! What Properties shows of files.

use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use oryn_core::links::link_target;
use oryn_core::permissions;
use oryn_core::plain_error::plain_error;
use oryn_core::services::fs_room::Meter;
use oryn_ui::host::{Permitted, Tell};
use oryn_ui::{Change, Rights, RightsKind, Traits};
#[cfg(windows)]
use oryn_ui::{HIDDEN, READ_ONLY};
use oryn_words::tr;

/// Tells what is known at once, and then again after each folder that is counted.
pub fn examine(files: &[PathBuf], stop: &AtomicBool, tell: &mut Tell) {
    let (mut traits, mut folders, mut trouble) = (Traits::default(), Vec::new(), None);
    for file in files {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let facts = match file.symlink_metadata() {
            Ok(facts) => facts,
            Err(error) => {
                trouble.get_or_insert(error);
                continue;
            }
        };
        if facts.is_symlink() {
            continue;
        }
        if facts.is_dir() {
            folders.push(file);
        } else {
            traits.size += facts.len();
        }
        let bits = bits(&facts);
        let rights = traits.rights.get_or_insert(Rights {
            kind: KIND,
            all: bits,
            any: bits,
        });
        rights.all &= bits;
        rights.any |= bits;
    }
    traits.partial = trouble.is_some();
    if let [file] = files {
        if let Some(error) = trouble {
            return tell(Err(plain_error(&error.to_string())));
        }
        traits.created = created(file).ok();
        traits.link = link_target(file).map(|(target, there)| {
            let target = target.display();
            if there {
                target.to_string()
            } else {
                tr!("{file} (missing)", file = target)
            }
        });
    }
    let mut left = folders.len();
    traits.counting = left > 0;
    tell(Ok(traits.clone()));
    let meter = Meter {
        stop,
        seen: &AtomicU64::new(0),
    };
    for folder in folders {
        match meter.folder(folder) {
            _ if stop.load(Ordering::Relaxed) => return,
            Some(found) => {
                traits.size += found.bytes;
                traits.files += found.files;
                traits.folders += found.dirs;
                traits.partial |= found.incomplete;
                traits.elsewhere |= found.elsewhere;
            }
            None => traits.partial = true,
        }
        left -= 1;
        traits.counting = left > 0;
        tell(Ok(traits.clone()));
    }
}

/// When the file was made, in seconds since 1970. Not every disk keeps it.
fn created(file: &Path) -> io::Result<i64> {
    let made = file.symlink_metadata()?.created()?;
    let since = made.duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    Ok(since.as_secs() as i64)
}

#[cfg(unix)]
const KIND: RightsKind = RightsKind::Permissions;
#[cfg(windows)]
const KIND: RightsKind = RightsKind::Attributes;

#[cfg(unix)]
fn bits(facts: &Metadata) -> u32 {
    permissions::mode_of(facts)
}

#[cfg(windows)]
fn bits(facts: &Metadata) -> u32 {
    let (read_only, hidden) = permissions::attributes(facts);
    let bit = |on, bit| if on { bit } else { 0 };
    bit(read_only, READ_ONLY) | bit(hidden, HIDDEN)
}

/// Changes what may be done with a file, and with what is in it when the change says so.
#[cfg(unix)]
pub fn permit(file: &Path, change: Change, told: &mut Permitted) {
    match file.symlink_metadata() {
        Ok(facts) => permissions::apply(file, change.of(bits(&facts)), change.contents, told),
        Err(error) => {
            told(file, Some(Err(error)));
        }
    }
}

/// Changes whether a file is read-only, and whether it is hidden.
#[cfg(windows)]
pub fn permit(file: &Path, change: Change, told: &mut Permitted) {
    let changed = file.symlink_metadata().and_then(|facts| {
        if facts.is_symlink() {
            return Err(io::Error::other(tr!("a link stays as it is")));
        }
        let (old, new) = (bits(&facts), change.of(bits(&facts)));
        if old == new {
            return Ok(());
        }
        permissions::set_attributes(file, new & READ_ONLY != 0, new & HIDDEN != 0)
    });
    told(file, Some(changed));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that is told of the files, until `stop_after` of it.
    fn told(files: &[PathBuf], stop_after: usize) -> Vec<Result<Traits, String>> {
        let (stop, mut told) = (AtomicBool::new(stop_after == 0), Vec::new());
        examine(files, &stop, &mut |found| {
            told.push(found);
            stop.store(told.len() >= stop_after, Ordering::Relaxed);
        });
        told
    }

    /// The last thing that is told, but for the time.
    fn found(files: &[PathBuf]) -> Traits {
        let last = told(files, usize::MAX).pop().expect("an answer");
        Traits {
            created: None,
            ..last.expect("they are there")
        }
    }

    /// A folder with two folders of files in it, and a file.
    fn room() -> (tempfile::TempDir, [PathBuf; 3]) {
        let room = tempfile::tempdir().expect("a folder");
        let [one, two, file] = ["one", "two", "file"].map(|name| room.path().join(name));
        std::fs::create_dir_all(one.join("deep")).expect("a folder");
        std::fs::create_dir(&two).expect("a folder");
        for (path, size) in [
            (one.join("a"), 10),
            (one.join("deep").join("b"), 200),
            (two.join("c"), 3000),
            (file.clone(), 40000),
        ] {
            std::fs::write(path, vec![0; size]).expect("a file");
        }
        (room, [one, two, file])
    }

    #[test]
    fn a_file_has_its_size_and_the_time_it_was_made() {
        let (_room, [_, _, file]) = room();
        let mut told = told(std::slice::from_ref(&file), usize::MAX);
        let traits = told.remove(0).expect("the file is there");
        assert!(told.is_empty(), "there is no more to tell");
        assert_eq!((traits.size, traits.counting), (40000, false));
        let made = file.metadata().unwrap().created().ok();
        let made = made.map(|at| at.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64);
        assert_eq!(traits.created, made);
    }

    #[test]
    fn the_folders_are_told_one_after_the_other() {
        let (_room, files) = room();
        let told = told(&files, usize::MAX).into_iter().map(Result::unwrap);
        let told: Vec<_> = told
            .map(|t| (t.size, t.files, t.folders, t.counting))
            .collect();
        let right = [
            (40000, 0, 0, true),
            (40210, 2, 1, true),
            (43210, 3, 1, false),
        ];
        assert_eq!(told, right);
    }

    #[test]
    fn nothing_is_told_once_the_dialog_is_gone() {
        let (_room, files) = room();
        assert!(told(&files, 0).is_empty());
        assert_eq!(told(&files, 1).len(), 1);
        assert_eq!(told(&files, 2).len(), 2);
    }

    #[test]
    fn a_file_that_is_gone_says_so_and_one_of_many_leaves_the_rest() {
        let (room, [one, _, file]) = room();
        let gone = room.path().join("gone");
        let told = told(std::slice::from_ref(&gone), usize::MAX);
        assert!(matches!(&told[..], [Err(why)] if !why.contains("os error")));
        let traits = found(&[gone, one, file]);
        assert_eq!((traits.size, traits.partial), (40210, true));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_says_so_and_leaves_the_rest() {
        use std::os::unix::fs::PermissionsExt;

        let (_room, [one, two, _]) = room();
        let set = |mode| std::fs::set_permissions(&one, PermissionsExt::from_mode(mode)).unwrap();
        set(0);
        let readable = std::fs::read_dir(&one).is_ok();
        let traits = found(&[one.clone(), two]);
        set(0o755);
        assert_eq!(traits.partial, !readable, "only root can read it");
        assert_eq!(traits.size, if readable { 3210 } else { 3000 });
    }

    #[cfg(unix)]
    #[test]
    fn a_link_says_where_it_leads_and_its_target_is_not_counted() {
        let (room, [one, ..]) = room();
        let [link, broken] = ["link", "broken"].map(|name| room.path().join(name));
        std::os::unix::fs::symlink(&one, &link).unwrap();
        std::os::unix::fs::symlink("nowhere", &broken).unwrap();
        let traits = found(std::slice::from_ref(&link));
        assert_eq!((traits.size, traits.files, traits.counting), (0, 0, false));
        assert_eq!(traits.link, Some(one.display().to_string()));
        let traits = found(&[broken]);
        assert!(traits.link.unwrap().ends_with("nowhere (missing)"));
    }

    /// Changes the files, and returns how many were changed and which were not.
    fn change(files: &[PathBuf], change: Change) -> (usize, Vec<PathBuf>) {
        let (mut done, mut refused) = (0, Vec::new());
        for file in files {
            permit(file, change, &mut |path, changed| {
                match changed.expect("no links are in the folders") {
                    Ok(()) => done += 1,
                    Err(_) => refused.push(path.to_path_buf()),
                }
                true
            });
        }
        (done, refused)
    }

    fn rights(files: &[PathBuf]) -> (u32, u32) {
        let rights = found(files).rights.expect("there are files");
        assert_eq!(rights.kind, KIND);
        (rights.all, rights.any)
    }

    #[cfg(windows)]
    #[test]
    fn read_only_and_hidden_are_changed_and_the_rest_stays() {
        let (room, [one, _, file]) = room();
        let files = [one, file];
        assert_eq!(rights(&files), (0, 0));
        let give = |give| Change {
            give,
            ..Change::default()
        };
        assert_eq!(change(&files[..1], give(READ_ONLY)), (1, vec![]));
        assert_eq!(rights(&files), (0, READ_ONLY));
        assert_eq!(change(&files, give(HIDDEN)), (2, vec![]));
        assert_eq!(rights(&files), (HIDDEN, READ_ONLY | HIDDEN));
        let take = Change {
            take: READ_ONLY | HIDDEN,
            ..Change::default()
        };
        assert_eq!(change(&files, take), (2, vec![]));
        assert_eq!(rights(&files), (0, 0));
        assert_eq!(change(&files, take), (2, vec![]), "there is nothing to do");
        let gone = room.path().join("gone");
        assert_eq!(
            change(std::slice::from_ref(&gone), take),
            (0, vec![gone.clone()])
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_refuses_says_that_there_is_no_permission() {
        let (_room, [_, _, file]) = room();
        let access = |how: &[&str]| {
            let mut icacls = std::process::Command::new("icacls");
            let done = icacls.arg(&file).args(how).output().expect("icacls");
            assert!(done.status.success(), "{done:?}");
        };
        // *S-1-1-0 is everyone, in every language of Windows.
        access(&["/deny", "*S-1-1-0:(WA)"]);
        let change = Change {
            give: READ_ONLY,
            ..Change::default()
        };
        let mut told = Vec::new();
        permit(&file, change, &mut |_, changed| {
            told.push(changed.map(|changed| changed.map_err(|error| error.kind())));
            true
        });
        access(&["/remove:d", "*S-1-1-0"]);
        assert_eq!(told, [Some(Err(io::ErrorKind::PermissionDenied))]);
        assert_eq!(rights(std::slice::from_ref(&file)), (0, 0));
    }

    #[cfg(windows)]
    #[test]
    fn what_has_become_a_link_by_then_stays_as_it_is() {
        use std::os::windows::process::CommandExt;

        let (room, [one, two, _]) = room();
        let link = room.path().join("link");
        // A junction needs no rights, unlike the other links.
        let mut shell = std::process::Command::new("cmd");
        let (at, to) = (link.display(), one.display());
        shell.raw_arg(format!("/c mklink /J \"{at}\" \"{to}\""));
        assert!(shell.output().expect("a shell").status.success());
        let give = Change {
            give: HIDDEN,
            ..Change::default()
        };
        assert_eq!(
            change(&[link.clone(), two.clone()], give),
            (1, vec![link.clone()])
        );
        assert_eq!(bits(&link.symlink_metadata().unwrap()), 0);
        assert_eq!((rights(&[one]), rights(&[two])), ((0, 0), (HIDDEN, HIDDEN)));
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_changed_for_each_file_and_for_what_is_in_a_folder() {
        use std::os::unix::fs::PermissionsExt;

        let (room, [one, two, file]) = room();
        let set = |path: &Path, mode| {
            std::fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
        };
        let mode = |path: &Path| bits(&path.symlink_metadata().unwrap());
        let link = room.path().join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        set(&one, 0o1755);
        set(&one.join("a"), 0o600);
        set(&two, 0o700);
        set(&two.join("c"), 0o755);
        set(&file, 0o4640);
        assert_eq!(rights(&[one.clone(), file.clone(), link]), (0o640, 0o5755));
        let group = Change {
            give: 0o020,
            take: 0o004,
            ..Change::default()
        };
        assert_eq!(change(&[one.clone(), file.clone()], group), (2, vec![]));
        assert_eq!((mode(&one), mode(&file)), (0o1771, 0o4660));
        assert_eq!(mode(&one.join("a")), 0o600, "it is in the folder");
        let inside = Change {
            give: 0o050,
            contents: true,
            ..Change::default()
        };
        assert_eq!(change(&[two.clone(), file.clone()], inside), (3, vec![]));
        assert_eq!((mode(&two), mode(&file)), (0o750, 0o4670));
        assert_eq!(mode(&two.join("c")), 0o750, "as its folder");
        let gone = room.path().join("gone");
        assert_eq!(
            change(std::slice::from_ref(&gone), group),
            (0, vec![gone.clone()])
        );
    }
}
