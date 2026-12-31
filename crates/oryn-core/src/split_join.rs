use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path};

use crate::tools::checksum::{self, Algo, Hasher};

pub const MOST_PARTS: u64 = 9_999;
const BUF: usize = 1 << 20;
const SUM: Algo = Algo::Sha256;

pub type Step<'a> = dyn FnMut(u64) -> bool + 'a;

#[derive(Debug)]
pub enum Failure {
    Stopped,
    NoSize,
    TooMany,
    NotFirst,
    Changed,
    Taken(OsString),
    Missing(OsString),
    Damaged { list: OsString },
    Unlisted { list: OsString },
    BadList { list: OsString, error: io::Error },
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Failure {
        Failure::Io(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joined {
    pub parts: usize,
    pub checked: bool,
}

fn suffixed(name: &OsStr, suffix: &str) -> OsString {
    let mut out = name.to_owned();
    out.push(suffix);
    out
}

fn part_name(name: &OsStr, index: u64, width: usize) -> OsString {
    suffixed(name, &format!(".{index:0width$}"))
}

fn part_names(name: &OsStr, len: u64, size: u64) -> Result<Vec<OsString>, Failure> {
    if size == 0 {
        return Err(Failure::NoSize);
    }
    let count = len.div_ceil(size).max(1);
    if count > MOST_PARTS {
        return Err(Failure::TooMany);
    }
    let width = count.to_string().len().max(3);
    Ok((1..=count).map(|i| part_name(name, i, width)).collect())
}

fn sum_name(name: &OsStr) -> OsString {
    suffixed(name, &format!(".{}", SUM.ext()))
}

fn name_of(path: &Path) -> &OsStr {
    path.file_name().unwrap_or_default()
}

fn open(path: &Path) -> io::Result<File> {
    if !fs::metadata(path)?.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    File::open(path)
}

fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

struct Pump<'a, 'b> {
    hasher: Hasher,
    buf: Vec<u8>,
    step: &'a mut Step<'b>,
}

impl<'a, 'b> Pump<'a, 'b> {
    fn new(step: &'a mut Step<'b>) -> Pump<'a, 'b> {
        Pump {
            hasher: Hasher::new(SUM),
            buf: vec![0; BUF],
            step,
        }
    }

    fn carry(&mut self, from: &mut File, to: &mut dyn Write, most: u64) -> Result<u64, Failure> {
        let mut done = 0;
        while done < most {
            let want = (most - done).min(BUF as u64) as usize;
            let read = match from.read(&mut self.buf[..want]) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            };
            self.hasher.update(&self.buf[..read]);
            to.write_all(&self.buf[..read])?;
            done += read as u64;
            if !(self.step)(read as u64) {
                return Err(Failure::Stopped);
            }
        }
        Ok(done)
    }
}

pub fn split(
    file: &Path,
    size: u64,
    to: &Path,
    step: &mut Step<'_>,
) -> Result<Vec<OsString>, Failure> {
    let (name, folder) = (name_of(file), file.parent().unwrap_or(Path::new("")));
    let mut input = open(file)?;
    let before = input.metadata()?;
    let parts = part_names(name, before.len(), size)?;
    let mut names = parts.clone();
    names.push(sum_name(name));
    let taken = |name: &&OsString| folder.join(name).symlink_metadata().is_ok();
    if let Some(taken) = names.iter().find(taken) {
        return Err(Failure::Taken(taken.clone()));
    }
    let mut pump = Pump::new(step);
    let mut left = before.len();
    for part in &parts {
        let whole = size.min(left);
        let mut out = create(&to.join(part))?;
        if pump.carry(&mut input, &mut out, whole)? < whole {
            return Err(Failure::Changed);
        }
        left -= whole;
    }
    let after = input.metadata()?;
    if after.len() != before.len() || after.modified().ok() != before.modified().ok() {
        return Err(Failure::Changed);
    }
    let line = checksum::list_line(&pump.hasher.finish(), name);
    create(&to.join(sum_name(name)))?.write_all(&line)?;
    Ok(names)
}

pub fn first_part(name: &OsStr) -> Option<&OsStr> {
    let path = Path::new(name);
    let digits = path.extension()?.to_str()?;
    let first = digits.len() >= 3
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits.trim_start_matches('0') == "1";
    let stem = path.file_stem()?;
    let mut parts = Path::new(stem).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    (first && plain && path.parent() == Some(Path::new(""))).then_some(stem)
}

fn part_number(name: &OsStr, stem: &OsStr, width: usize) -> Option<u64> {
    let path = Path::new(name);
    let digits = path.extension()?.to_str()?;
    let n: u64 = digits.parse().ok()?;
    (path.file_stem() == Some(stem) && format!("{n:0width$}") == digits).then_some(n)
}

fn parts_of(first: &Path) -> Result<Vec<OsString>, Failure> {
    let file = name_of(first);
    let stem = first_part(file).ok_or(Failure::NotFirst)?;
    let width = Path::new(file).extension().map_or(0, OsStr::len);
    let folder = first.parent().unwrap_or(Path::new(""));
    let mut numbers = HashSet::new();
    for entry in fs::read_dir(folder)? {
        numbers.extend(part_number(&entry?.file_name(), stem, width));
    }
    let last = numbers.iter().copied().max().unwrap_or(1);
    let named = (1..=last).map(|n| {
        let part = part_name(stem, n, width);
        match numbers.contains(&n) {
            true => Ok(part),
            false => Err(Failure::Missing(part)),
        }
    });
    named.collect()
}

pub fn len_of_parts(first: &Path) -> Result<u64, Failure> {
    let parts = parts_of(first)?;
    let len = |part| fs::metadata(first.with_file_name(part)).map(|facts| facts.len());
    Ok(parts.iter().map(len).sum::<io::Result<u64>>()?)
}

fn listed_sum(first: &Path, name: &OsStr) -> Result<Option<String>, Failure> {
    let list = sum_name(name);
    let lines = match checksum::read_list(&first.with_file_name(&list)) {
        Ok((_, lines)) => lines,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Failure::BadList { list, error }),
    };
    let sums: Vec<_> = lines
        .into_iter()
        .filter(|line| line.hex.is_some())
        .collect();
    let named = sums.iter().find(|line| line.name == name);
    match (named, &sums[..]) {
        (Some(line), _) | (None, [line]) => Ok(line.hex.clone()),
        _ => Err(Failure::Unlisted { list }),
    }
}

pub fn join(first: &Path, to: &Path, step: &mut Step<'_>) -> Result<Joined, Failure> {
    let parts = parts_of(first)?;
    let name = first_part(name_of(first)).ok_or(Failure::NotFirst)?;
    let expected = listed_sum(first, name)?;
    let sum = put_together(first, &parts, &mut create(to)?, step)?;
    if expected.as_ref().is_some_and(|expected| *expected != sum) {
        let list = sum_name(name);
        return Err(Failure::Damaged { list });
    }
    Ok(Joined {
        parts: parts.len(),
        checked: expected.is_some(),
    })
}

fn put_together(
    first: &Path,
    parts: &[OsString],
    to: &mut dyn Write,
    step: &mut Step<'_>,
) -> Result<String, Failure> {
    let mut pump = Pump::new(step);
    for part in parts {
        let mut from = open(&first.with_file_name(part))?;
        pump.carry(&mut from, to, u64::MAX)?;
    }
    Ok(pump.hasher.finish())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sha2::{Digest, Sha256};
    use tempfile::TempDir;

    use super::*;

    fn bytes(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 % 251) as u8).collect()
    }

    struct Bench {
        _room: TempDir,
        file: PathBuf,
        parts: PathBuf,
        back: PathBuf,
    }

    impl Bench {
        fn new(len: usize) -> Bench {
            let room = tempfile::tempdir().unwrap();
            let at = |name| room.path().join(name);
            fs::create_dir(at("parts")).unwrap();
            fs::write(at("data.bin"), bytes(len)).unwrap();
            Bench {
                file: at("data.bin"),
                parts: at("parts"),
                back: at("back.bin"),
                _room: room,
            }
        }

        fn split(&self, size: u64) -> Result<Vec<OsString>, Failure> {
            split(&self.file, size, &self.parts, &mut |_| true)
        }

        fn part(&self, name: &str) -> PathBuf {
            self.parts.join(name)
        }

        fn join(&self) -> Result<Joined, Failure> {
            join(&self.part("data.bin.001"), &self.back, &mut |_| true)
        }

        fn cut(len: usize) -> Bench {
            let bench = Bench::new(len);
            bench.split(1000).unwrap();
            bench
        }
    }

    fn sizes(folder: &Path) -> String {
        let entries = fs::read_dir(folder).unwrap().flatten();
        let mut found: Vec<String> = entries
            .map(|entry| {
                let len = entry.metadata().unwrap().len();
                format!("{}={len}", entry.file_name().to_string_lossy())
            })
            .collect();
        found.sort();
        found.join(" ")
    }

    #[test]
    fn a_file_is_cut_into_parts_with_a_checksum_beside_them() {
        let bench = Bench::new(2500);
        let mut seen = 0;
        let mut step = |bytes| {
            seen += bytes;
            true
        };
        let names = split(&bench.file, 1000, &bench.parts, &mut step).unwrap();
        assert_eq!(seen, 2500);
        assert_eq!(
            names,
            [
                "data.bin.001",
                "data.bin.002",
                "data.bin.003",
                "data.bin.sha256"
            ]
        );
        assert_eq!(
            sizes(&bench.parts),
            "data.bin.001=1000 data.bin.002=1000 data.bin.003=500 data.bin.sha256=75"
        );
        let sum = hex::encode(Sha256::digest(bytes(2500)));
        let line = fs::read_to_string(bench.part("data.bin.sha256")).unwrap();
        assert_eq!(line, format!("{sum}  data.bin\n"));
    }

    #[test]
    fn the_same_bytes_come_back() {
        let len = 3 * BUF + 12_345;
        for (len, size, parts) in [(len, 1_500_000, 3), (3000, 1000, 3), (0, 10, 1)] {
            let bench = Bench::new(len);
            bench.split(size).unwrap();
            let checked = true;
            assert_eq!(bench.join().unwrap(), Joined { parts, checked });
            assert_eq!(fs::read(&bench.back).unwrap(), bytes(len));
            let first = bench.part("data.bin.001");
            assert_eq!(len_of_parts(&first).unwrap(), len as u64);
        }
    }

    #[test]
    fn a_part_has_a_size_and_there_are_not_too_many() {
        let bench = Bench::new(10_000);
        assert!(matches!(bench.split(0), Err(Failure::NoSize)));
        assert!(matches!(bench.split(1), Err(Failure::TooMany)));
        assert_eq!(sizes(&bench.parts), "");
        let names = |len, size| part_names(OsStr::new("a"), len, size).unwrap();
        assert_eq!(names(3000, u64::MAX), ["a.001"]);
        let many = names(9_999, 1);
        let ends = [&many[0], &many[9_998]];
        assert_eq!(ends, ["a.0001", "a.9999"]);
    }

    #[test]
    fn a_taken_name_is_told_before_anything_is_written() {
        for taken in ["data.bin.002", "data.bin.sha256"] {
            let bench = Bench::new(3000);
            fs::write(bench.file.with_file_name(taken), "mine").unwrap();
            assert!(matches!(bench.split(1000), Err(Failure::Taken(name)) if name == taken));
            assert_eq!(sizes(&bench.parts), "");
        }
    }

    #[test]
    fn a_file_that_changes_meanwhile_is_not_cut() {
        for len in [1500, 4000] {
            let bench = Bench::new(3000);
            let mut step = |_| {
                let file = OpenOptions::new().write(true).open(&bench.file).unwrap();
                file.set_len(len).unwrap();
                true
            };
            let done = split(&bench.file, 1000, &bench.parts, &mut step);
            assert!(matches!(done, Err(Failure::Changed)), "{len}");
        }
    }

    #[test]
    fn both_stop_when_asked() {
        let bench = Bench::cut(3000);
        let done = join(&bench.part("data.bin.001"), &bench.back, &mut |_| false);
        assert!(matches!(done, Err(Failure::Stopped)));
        let bench = Bench::new(3000);
        let done = split(&bench.file, 1000, &bench.parts, &mut |_| false);
        assert!(matches!(done, Err(Failure::Stopped)));
    }

    #[test]
    fn only_a_first_part_starts() {
        let first = |name: &'static str| first_part(OsStr::new(name)).and_then(OsStr::to_str);
        assert_eq!(first("movie.mkv.001"), Some("movie.mkv"));
        assert_eq!(first("movie.mkv.0001"), Some("movie.mkv"));
        for name in [
            "movie.mkv.002",
            "movie.mkv.01",
            "movie.mkv.1",
            "movie.mkv",
            ".001",
            "..001",
            "...001",
            "dir/a.001",
        ] {
            assert_eq!(first(name), None, "{name}");
        }
        let none = parts_of(Path::new("movie.mkv.002"));
        assert!(matches!(none, Err(Failure::NotFirst)));
    }

    #[test]
    fn parts_are_found_in_order_and_other_names_are_left_out() {
        let room = tempfile::tempdir().unwrap();
        for name in [
            "a.003", "a.001", "a.002", "a.0004", "a.+04", "a.txt", "ab.004",
        ] {
            fs::write(room.path().join(name), "").unwrap();
        }
        let parts = parts_of(&room.path().join("a.001")).unwrap();
        assert_eq!(parts, ["a.001", "a.002", "a.003"]);
        let gone = parts_of(&room.path().join("gone/a.001"));
        assert!(matches!(gone, Err(Failure::Io(_))));
    }

    #[test]
    fn a_missing_part_is_named() {
        let bench = Bench::cut(3000);
        fs::remove_file(bench.part("data.bin.002")).unwrap();
        let missing = |failure| matches!(failure, Failure::Missing(name) if name == "data.bin.002");
        assert!(missing(bench.join().unwrap_err()));
        assert!(missing(
            len_of_parts(&bench.part("data.bin.001")).unwrap_err()
        ));
        assert!(!bench.back.exists());
    }

    #[test]
    fn a_damaged_part_and_a_missing_last_one_are_noticed() {
        let bench = Bench::cut(3000);
        let mut part = fs::read(bench.part("data.bin.002")).unwrap();
        part[10] ^= 0xff;
        fs::write(bench.part("data.bin.002"), part).unwrap();
        let damaged =
            |failure| matches!(failure, Failure::Damaged { list } if list == "data.bin.sha256");
        assert!(damaged(bench.join().unwrap_err()));
        let bench = Bench::cut(3000);
        fs::remove_file(bench.part("data.bin.003")).unwrap();
        assert!(damaged(bench.join().unwrap_err()));
    }

    #[test]
    fn a_checksum_is_read_as_other_programs_write_it() {
        let sum = hex::encode_upper(Sha256::digest(bytes(3000)));
        let other = "0".repeat(64);
        for (list, right) in [
            (format!("{other}  other\n{sum} *data.bin\r\n"), "checked"),
            (format!("{sum}  old name.bin\n"), "checked"),
            (format!("{sum}  a\n{other}  b\n"), "unlisted"),
            (" \n".into(), "unlisted"),
        ] {
            let bench = Bench::cut(3000);
            fs::write(bench.part("data.bin.sha256"), list).unwrap();
            let got = match bench.join() {
                Ok(Joined { checked: true, .. }) => "checked",
                Err(Failure::Unlisted { .. }) => "unlisted",
                other => panic!("{other:?}"),
            };
            assert_eq!(got, right);
        }
        let bench = Bench::cut(3000);
        fs::remove_file(bench.part("data.bin.sha256")).unwrap();
        fs::create_dir(bench.part("data.bin.sha256")).unwrap();
        assert!(matches!(bench.join(), Err(Failure::BadList { .. })));
        fs::remove_dir(bench.part("data.bin.sha256")).unwrap();
        assert!(!bench.join().unwrap().checked);
    }

    #[test]
    fn what_is_no_file_is_not_read() {
        let bench = Bench::cut(3000);
        fs::remove_file(bench.part("data.bin.002")).unwrap();
        fs::create_dir(bench.part("data.bin.002")).unwrap();
        assert!(matches!(bench.join(), Err(Failure::Io(_))));
        let done = split(&bench.parts, 10, &bench.parts, &mut |_| true);
        assert!(matches!(done, Err(Failure::Io(_))));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_told() {
        let bench = Bench::cut(3000);
        let first = bench.part("data.bin.001");
        let mut full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let parts = parts_of(&first).unwrap();
        let done = put_together(&first, &parts, &mut full, &mut |_| true);
        assert!(matches!(done, Err(Failure::Io(error)) if error.kind() == ErrorKind::StorageFull));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_that_is_not_utf8_comes_back_byte_for_byte() {
        use std::os::unix::ffi::OsStrExt;
        let bench = Bench::new(0);
        for name in [&b"odd-\xff.bin"[..], b"two\nlines.txt"] {
            let name = OsStr::from_bytes(name);
            let file = bench.file.with_file_name(name);
            fs::write(&file, bytes(2500)).unwrap();
            let names = split(&file, 1000, &bench.parts, &mut |_| true).unwrap();
            let first = bench.parts.join(&names[0]);
            assert_eq!(first_part(&names[0]), Some(name));
            let back = bench.file.with_file_name("back");
            assert!(join(&first, &back, &mut |_| true).unwrap().checked);
            assert_eq!(fs::read(&back).unwrap(), bytes(2500));
            fs::remove_file(back).unwrap();
        }
    }
}
