use std::path::{Path, PathBuf};

use oryn_core::disk_space::{disk_space, mount_of};
use oryn_ui::Disk;
use oryn_ui::host::{self, Drives};

pub struct DiskDrives;

impl Drives for DiskDrives {
    fn list(&self) -> Vec<(String, PathBuf)> {
        let mut drives = host::drives();
        if cfg!(target_os = "linux") {
            let home = mount_of(&host::home());
            drives.extend(home.and_then(|home| own_drive(&home, &drives, room_of)));
        }
        drives
    }

    fn room(&self, drive: &Path) -> Option<Disk> {
        room_of(drive)
    }
}

pub fn room_of(folder: &Path) -> Option<Disk> {
    let room = disk_space(folder).filter(|room| room.total > 0)?;
    Some(Disk {
        free: room.free,
        total: room.total,
    })
}

fn own_drive(
    mount: &Path,
    drives: &[(String, PathBuf)],
    room: impl Fn(&Path) -> Option<Disk>,
) -> Option<(String, PathBuf)> {
    let name = mount.file_name()?.to_string_lossy().into_owned();
    let total = room(mount)?.total;
    let is_part = |(_, path): &(String, PathBuf)| {
        path == mount || (path == Path::new("/") && room(path).is_some_and(|r| r.total == total))
    };
    (!drives.iter().any(is_part)).then(|| (name, mount.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drives_have_the_disk_of_the_system_with_its_room() {
        let drives = DiskDrives.list();
        let home = host::home();
        let root = home.ancestors().last().unwrap();
        let system = drives.iter().find(|(_, path)| path == root).unwrap();
        assert!(!system.0.is_empty());
        let room = DiskDrives.room(root).unwrap();
        assert!(room.total > 0 && room.free <= room.total);
        assert_eq!(DiskDrives.room(&root.join("no such drive")), None);
    }

    #[test]
    fn a_home_folder_on_a_disk_of_its_own_is_a_drive() {
        let sizes = |path: &Path| {
            let total = match path.to_str()? {
                "/" | "/home/me" => 100,
                "/home" => 900,
                "/data" => 500,
                _ => return None,
            };
            Some(Disk { free: 1, total })
        };
        let drives = [
            ("File System".into(), "/".into()),
            ("data".into(), "/data".into()),
        ];
        let own = |mount: &str| own_drive(Path::new(mount), &drives, sizes);
        assert_eq!(own("/home"), Some(("home".into(), "/home".into())));
        for mount in ["/", "/data", "/home/me", "/gone"] {
            assert_eq!(own(mount), None, "{mount}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_of_the_system_that_has_no_size_has_no_room() {
        assert_eq!(room_of(Path::new("/proc")), None);
    }
}
