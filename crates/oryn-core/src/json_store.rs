use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use oryn_words::tr;
use serde::de::{DeserializeOwned, Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::{to_raw_value, RawValue};
use serde_json::Value;

/// A JSON object as it stands in its file: the keys in their order, and each value as it is written.
#[derive(Default)]
pub(crate) struct Object(Vec<(String, Box<RawValue>)>);

impl Object {
    /// Changes a value in its place, or adds it at the end.
    fn set(&mut self, key: &str, value: Box<RawValue>) {
        let mut found = false;
        // A key that is there twice counts as its last one says.
        for (_, old) in self.0.iter_mut().filter(|(name, _)| name == key) {
            old.clone_from(&value);
            found = true;
        }
        if !found {
            self.0.push((key.into(), value));
        }
    }

    /// Takes the values of `new`. A value that only `old` has goes, and all others stay.
    pub(crate) fn update(&mut self, old: &Object, new: Object) {
        let has = |object: &Object, key: &str| object.0.iter().any(|(name, _)| name == key);
        self.0.retain(|(key, _)| !has(old, key) || has(&new, key));
        for (key, value) in new.0 {
            self.set(&key, value);
        }
    }
}

impl<'de> Deserialize<'de> for Object {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;

        impl<'de> Visitor<'de> for Entries {
            type Value = Object;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Object, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Object(entries))
            }
        }

        deserializer.deserialize_map(Entries)
    }
}

impl Serialize for Object {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(key, value)| (key, value)))
    }
}

/// What is in the file, or none without one. A link to a file that is away is an error.
fn bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error)
            if error.kind() == ErrorKind::NotFound && fs::symlink_metadata(path).is_err() =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub fn load<T: DeserializeOwned>(path: &Path, accept: impl FnOnce(&T) -> bool) -> Option<T> {
    read(path, accept).ok().flatten()
}

/// Reads the value in the file, if there is one, before a change of it is saved there. A file that
/// is damaged is put aside. It is an error when that fails or the file cannot be read, as a save
/// would then take the place of what is in it.
pub fn read<T: DeserializeOwned>(
    path: &Path,
    accept: impl FnOnce(&T) -> bool,
) -> io::Result<Option<T>> {
    let Some(bytes) = bytes(path)? else {
        return Ok(None);
    };
    let value = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| serde_json::from_str::<T>(text).ok())
        .filter(accept);
    if value.is_none() {
        fs::rename(path, path.with_extension("json.bad"))?;
    }
    Ok(value)
}

/// Writes a file of its own beside the old one and puts it in its place, so that the file is whole
/// also when another Oryn saves at the same time.
pub fn save<T: Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    write(path, value, false)
}

/// As [`save`], for a file that has secrets in it: no other user can read it at any time. On Windows
/// the folder of the user sees to that.
pub fn save_private<T: Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    write(path, value, true)
}

#[cfg_attr(not(unix), allow(unused_variables))]
fn write<T: Serialize + ?Sized>(path: &Path, value: &T, private: bool) -> std::io::Result<()> {
    static SAVES: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    let (process, save) = (std::process::id(), SAVES.fetch_add(1, Ordering::Relaxed));
    let tmp = path.with_extension(format!("json.{process}-{save}.tmp"));
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let done = options
        .open(&tmp)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&tmp, path));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Reads only what [`load`] can read as well. A raw value alone may hold what no value can be, such
/// as `1e999`.
fn read_object(bytes: &[u8]) -> serde_json::Result<Object> {
    serde_json::from_slice::<Value>(bytes)?;
    serde_json::from_slice(bytes)
}

/// Changes one value in the object in the file, and keeps all others as they are written there, also
/// those that Oryn does not know. It reads the file anew, as another Oryn may have changed it.
/// Without a file it makes one. A file that cannot be read, or holds no object, stays as it is, and
/// so does a link to a file that is away.
pub fn set<T: Serialize + ?Sized>(path: &Path, key: &str, value: &T) -> io::Result<()> {
    let mut object = match bytes(path)? {
        Some(bytes) => read_object(&bytes).map_err(|error| {
            let words = tr!(
                "{file} is damaged: {why}",
                file = path.display(),
                why = error
            );
            io::Error::new(ErrorKind::InvalidData, words)
        })?,
        None => Object::default(),
    };
    object.set(key, to_raw_value(value)?);
    save(path, &object)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Sample {
        n: u32,
    }

    #[test]
    fn a_missing_file_gives_none_and_no_bad_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        assert_eq!(load::<Sample>(&file, |_| true), None);
        assert!(!tmp.path().join("sample.json.bad").exists());
    }

    #[test]
    fn a_good_file_gives_its_value_and_no_bad_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        fs::write(&file, r#"{"n": 7}"#).unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), Some(Sample { n: 7 }));
        assert!(file.exists());
        assert!(!tmp.path().join("sample.json.bad").exists());
    }

    #[test]
    fn bad_json_is_moved_to_bad_with_its_old_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        let bad = tmp.path().join("sample.json.bad");
        fs::write(&file, "{ not json").unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), None);
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
    }

    #[test]
    fn non_utf8_bytes_are_moved_to_bad_with_their_old_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        let bad = tmp.path().join("sample.json.bad");
        let old = [0xff, 0xfe, b'{', b'"', b'n', b'"', b':', b'1', b'}'];
        fs::write(&file, old).unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), None);
        assert!(!file.exists());
        assert_eq!(fs::read(&bad).unwrap(), old);
    }

    #[test]
    fn a_value_the_check_rejects_is_moved_to_bad() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        let bad = tmp.path().join("sample.json.bad");
        fs::write(&file, r#"{"n": 0}"#).unwrap();
        assert_eq!(load::<Sample>(&file, |s| s.n > 0), None);
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(&bad).unwrap(), r#"{"n": 0}"#);
    }

    #[test]
    fn a_directory_in_place_of_the_file_gives_none_and_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        fs::create_dir(&file).unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), None);
        assert!(file.is_dir());
        assert!(!tmp.path().join("sample.json.bad").exists());
    }

    #[test]
    fn read_tells_a_file_that_is_missing_from_one_that_cannot_be_read() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        assert_eq!(read::<Sample>(&file, |_| true).unwrap(), None);
        fs::write(&file, r#"{"n": 7}"#).unwrap();
        assert_eq!(
            read::<Sample>(&file, |_| true).unwrap(),
            Some(Sample { n: 7 })
        );
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(read::<Sample>(&file, |_| true).is_err());
        assert!(file.is_dir());
    }

    #[test]
    fn read_says_when_a_damaged_file_cannot_be_put_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        fs::write(&file, "{ not json").unwrap();
        fs::create_dir(tmp.path().join("sample.json.bad")).unwrap();
        assert!(read::<Sample>(&file, |_| true).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
    }

    #[test]
    fn save_creates_the_folder_and_writes_pretty_json_without_a_tmp_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("deep").join("sample.json");
        save(&file, &Sample { n: 3 }).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\n  \"n\": 3\n}");
        assert_eq!(fs::read_dir(tmp.path().join("deep")).unwrap().count(), 1);
        assert_eq!(load::<Sample>(&file, |_| true), Some(Sample { n: 3 }));
    }

    #[test]
    fn save_accepts_an_unsized_value_such_as_a_slice() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("list.json");
        let items = vec![Sample { n: 1 }, Sample { n: 2 }];
        save(&file, items.as_slice()).unwrap();
        assert_eq!(
            load::<Vec<Sample>>(&file, |_| true),
            Some(vec![Sample { n: 1 }, Sample { n: 2 }])
        );
    }

    #[test]
    fn save_replaces_an_existing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        save(&file, &Sample { n: 1 }).unwrap();
        save(&file, &Sample { n: 2 }).unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), Some(Sample { n: 2 }));
    }

    #[test]
    fn save_keeps_a_map_as_an_object() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("map.json");
        let mut map = BTreeMap::new();
        map.insert("a".to_string(), vec![1]);
        save(&file, &map).unwrap();
        assert_eq!(
            load::<BTreeMap<String, Vec<u8>>>(&file, |_| true),
            Some(map)
        );
    }

    #[test]
    fn save_reports_an_error_when_the_path_is_a_directory() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(save(tmp.path(), &Sample { n: 1 }).is_err());
    }

    #[test]
    fn save_reports_an_error_for_a_path_with_no_parent() {
        assert!(save(Path::new("/"), &Sample { n: 1 }).is_err());
    }

    #[test]
    fn saves_at_the_same_time_leave_a_whole_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        let (short, long) = (vec![1], vec![2; 2000]);
        for _ in 0..200 {
            let gate = std::sync::Barrier::new(2);
            std::thread::scope(|scope| {
                for value in [&short, &long] {
                    let (file, gate) = (&file, &gate);
                    scope.spawn(move || {
                        gate.wait();
                        // Windows may refuse one of two renames. The other is whole.
                        let done = save(file, value);
                        assert!(done.is_ok() || cfg!(windows), "{done:?}");
                    });
                }
            });
            let kept = load::<Vec<u32>>(&file, |_| true).expect("a whole file");
            assert!(kept == short || kept == long);
        }
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_save_that_fails_leaves_nothing_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        fs::create_dir(&file).unwrap();
        assert!(save(&file, &Sample { n: 1 }).is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn set_changes_one_value_and_keeps_the_others_as_they_are_written() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        // Out of order, with a number that no type here holds, and with a list on two lines.
        let old = r#"{
  "z": 1.10,
  "on": true,
  "big": 123456789012345678901234567890,
  "list": [1,
    2],
  "a": {"y": null, "b": "\u00e9"}
}"#;
        fs::write(&file, old).unwrap();
        set(&file, "on", &false).unwrap();
        let new = old.replace("true", "false");
        assert_eq!(fs::read_to_string(&file).unwrap(), new);
        set(&file, "more", "x").unwrap();
        let new = new.replace("}\n}", "},\n  \"more\": \"x\"\n}");
        assert_eq!(fs::read_to_string(&file).unwrap(), new);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn set_changes_a_key_that_is_there_twice() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        fs::write(&file, r#"{"n": 1, "n": 2}"#).unwrap();
        set(&file, "n", &3).unwrap();
        let read: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(read, serde_json::json!({ "n": 3 }));
    }

    #[test]
    fn set_makes_a_file_that_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("deep").join("sample.json");
        set(&file, "n", &7).unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), Some(Sample { n: 7 }));
    }

    #[cfg(unix)]
    #[test]
    fn set_does_not_replace_a_link_to_a_file_that_is_away() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, away) = (tmp.path().join("sample.json"), tmp.path().join("away.json"));
        std::os::unix::fs::symlink(&away, &file).unwrap();
        assert_eq!(set(&file, "n", &7).unwrap_err().kind(), ErrorKind::NotFound);
        fs::write(&away, r#"{"n": 1}"#).unwrap();
        assert_eq!(load::<Sample>(&file, |_| true), Some(Sample { n: 1 }));
    }

    #[test]
    fn set_leaves_a_file_without_an_object_as_it_is_and_says_why() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        for old in [
            &b"{ \"n\": 1, "[..],
            b"[1, 2]",
            b"null",
            b"",
            b"{\"n\": \"\xff\"}",
        ] {
            fs::write(&file, old).unwrap();
            let error = set(&file, "n", &7).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidData);
            assert!(error.to_string().contains("sample.json is damaged"));
            assert_eq!(fs::read(&file).unwrap(), old);
        }
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn set_does_not_replace_what_it_cannot_read() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.json");
        fs::create_dir(&file).unwrap();
        assert!(set(&file, "n", &7).is_err());
        assert!(file.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = tmp.path().join("locked.json");
            fs::write(&file, r#"{"n": 1}"#).unwrap();
            let mode = |mode| fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
            mode(0o000);
            // Root reads it all the same.
            let unreadable = fs::read(&file).is_err();
            let done = set(&file, "n", &7);
            if unreadable {
                assert_eq!(done.unwrap_err().kind(), ErrorKind::PermissionDenied);
                mode(0o600);
                assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"n": 1}"#);
            }
        }
    }
}
