use std::ffi::{OsStr, OsString};
use std::io;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use oryn_core::duplicates::{self, Progress, Refusal, may_go};
use oryn_core::empty_folders;
use oryn_core::folder_compare::{self, Comparer};
use oryn_core::media::MediaProbe;
use oryn_core::plain_error::plain_error;
use oryn_core::preview::{Kind, kind_of, picture_size};
use oryn_core::replace_text;
use oryn_core::services::fs_room::{self, Meter};
use oryn_core::services::fs_size::DirSizeSummary;
use oryn_core::stamp;
use oryn_core::text_file;
use oryn_core::tools::checksum::{self, Algo, Status};
use oryn_ui::host::Utilities;
use oryn_ui::{
    Checked, Couple, Finding, Half, Job, Match, Measure, Portion, Print, Rewrite, Rule, Seen,
    Shape, Space, Spares, Spot, Spotted, Stamp, Sum, SumKind, Swap, Twin, Verdict, Weight,
};
use oryn_words::tr;

use crate::drives::room_of;
use crate::git;
use crate::read::here;
use crate::{archives, recent, seals, trash};

const PACE: Duration = Duration::from_millis(100);

type Tell<'a> = dyn FnMut(Finding) + 'a;

pub struct DiskUtilities {
    media: Box<dyn MediaProbe>,
}

impl DiskUtilities {
    pub fn new(media: Box<dyn MediaProbe>) -> DiskUtilities {
        DiskUtilities { media }
    }
}

impl Utilities for DiskUtilities {
    fn run(&self, job: &Job, stop: &AtomicBool, tell: &mut Tell) {
        let done = match job {
            Job::Sum { files, kinds } => sum(files, kinds, stop, tell),
            Job::CheckList(list) => check(list, stop, tell),
            Job::FindCopies { folder, hidden } => find_copies(folder, *hidden, stop, tell),
            Job::FindEmpty { folder, hidden } => find_empty(folder, *hidden, stop, tell),
            Job::ListTrash => trash::list(tell),
            Job::ListRecent => recent::list(tell),
            Job::LookFor(files) => {
                let look = |path: &PathBuf| {
                    let there = path.symlink_metadata().is_ok();
                    (path.clone(), there.then(|| path.is_dir()))
                };
                let wanted = |_: &&PathBuf| !stop.load(Ordering::Relaxed);
                let found = files.iter().take_while(wanted).map(look);
                tell(Finding::LookedFor(found.collect()));
                Ok(0)
            }
            Job::Weigh(folder) => weigh(folder, stop, tell),
            Job::WeighEach(folders) => {
                weigh_each(folders, stop, tell);
                Ok(0)
            }
            Job::MeasureEach(files) => {
                measure_each(&*self.media, files, stop, tell);
                Ok(0)
            }
            Job::CompareFolders { folders, contents } => compare(folders, *contents, stop, tell),
            Job::FindText {
                folder,
                hidden,
                rule,
            } => find_text(folder, *hidden, rule, stop, tell),
            Job::Git { folder, act } => git::run(folder, act, stop, tell),
            Job::Past { file, act } => git::look_back(file, act, stop, tell),
            Job::CheckKeys(with) => return tell(seals::check_keys(with)),
            Job::MakeKey(folder) => return tell(seals::make_key(folder)),
            Job::AskKey(file) => return tell(seals::ask_key(file)),
            Job::Unlock { locked, password } => {
                return tell(archives::try_password(locked, password));
            }
            Job::TryKey { file, with } => return tell(seals::try_key(file, with)),
        };
        match done {
            _ if stop.load(Ordering::Relaxed) => {}
            Ok(left_out) => tell(Finding::Done { left_out }),
            Err(error) => tell(Finding::Failed(why(&error))),
        }
    }

    fn may_go(&self, spares: &Spares, index: usize) -> Result<(), String> {
        match spares {
            Spares::Copies { goes, stays } => {
                let stays: Vec<_> = stays.iter().map(known_twin).collect();
                match may_go(&known_twin(&goes[index]), &stays) {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(Refusal::Changed)) => Err(tr!("it changed since").into()),
                    Ok(Err(Refusal::LastOne)) => {
                        Err(tr!("the file that was to stay changed or is gone").into())
                    }
                    Err(error) => Err(why(&error)),
                }
            }
            Spares::Empty(folders) => match empty_folders::is_empty(&folders[index]) {
                Ok(true) => Ok(()),
                Ok(false) => Err(tr!("there is something in it by now").into()),
                Err(error) => Err(why(&error)),
            },
        }
    }

    fn is_as_seen(&self, path: &Path, seen: Option<Seen>) -> Result<(), String> {
        match folder_compare::is_as_seen(path, seen.map(known_seen)) {
            Ok(true) => Ok(()),
            Ok(false) => Err(tr!("it changed since").into()),
            Err(error) => Err(why(&error)),
        }
    }

    fn rewrite(&self, file: &Rewrite) -> Result<Rewrite, String> {
        match known_edit(file).apply() {
            Ok(back) => Ok(shown_edit(back)),
            Err(replace_text::Refusal::Changed) => Err(tr!("it changed since").into()),
            Err(replace_text::Refusal::Failed(why)) => Err(why),
        }
    }

    fn list(&self, sums: &[Sum]) -> Vec<u8> {
        let lines = sums.iter().filter_map(|sum| {
            let value = sum.value.as_ref().ok()?;
            Some(checksum::list_line(value, &sum.name))
        });
        lines.flatten().collect()
    }
}

fn find_text(
    folder: &Path,
    hidden: bool,
    rule: &Rule,
    stop: &AtomicBool,
    tell: &mut Tell,
) -> io::Result<usize> {
    let rule = replace_text::Rule {
        find: rule.find.clone(),
        replace: rule.replace.clone(),
        names: rule.names.clone(),
        case_sensitive: rule.case_sensitive,
        regex: rule.regex,
    };
    let progress = Progress::default();
    let finder = replace_text::Finder::new(&rule, hidden, &progress, stop);
    let finder = finder.map_err(io::Error::other)?;
    let found = meanwhile(
        || finder.find(folder),
        || match progress.whole.load(Ordering::Relaxed) {
            0 => tell(Finding::Seen(progress.files.load(Ordering::Relaxed))),
            _ => tell_read(&progress.done, &progress.whole, tell),
        },
    );
    let Some(found) = found? else { return Ok(0) };
    tell(Finding::Spotted {
        files: found.files.into_iter().map(spotted).collect(),
        more: found.more,
    });
    Ok(found.left_out)
}

fn spotted(file: replace_text::Match) -> Spotted {
    let spot = |place: replace_text::Place| Spot {
        swap: shown_swap(place.swap),
        line: place.line,
        before: place.before,
        old: place.old,
        after: place.after,
    };
    let spots = file.places.map(|(print, places)| {
        let spots = places.into_iter().map(spot).collect();
        (shown_print(print), spots)
    });
    Spotted {
        path: file.path,
        spots,
    }
}

fn shown_print(print: text_file::Print) -> Print {
    Print {
        len: print.len,
        hash: print.hash,
    }
}

fn shown_swap(swap: replace_text::Swap) -> Swap {
    Swap {
        at: swap.at,
        len: swap.len,
        text: swap.text,
    }
}

fn shown_edit(edit: replace_text::Edit) -> Rewrite {
    Rewrite {
        path: edit.path,
        print: shown_print(edit.print),
        swaps: edit.swaps.into_iter().map(shown_swap).collect(),
    }
}

fn known_edit(file: &Rewrite) -> replace_text::Edit {
    let swap = |swap: &Swap| replace_text::Swap {
        at: swap.at,
        len: swap.len,
        text: swap.text.clone(),
    };
    replace_text::Edit {
        path: file.path.clone(),
        print: text_file::Print {
            len: file.print.len,
            hash: file.print.hash,
        },
        swaps: file.swaps.iter().map(swap).collect(),
    }
}

pub(crate) fn why(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => tr!("it is not there any more").into(),
        io::ErrorKind::PermissionDenied => tr!("there is no permission for it").into(),
        _ => plain_error(&error.to_string()),
    }
}

fn algo(kind: SumKind) -> Algo {
    match kind {
        SumKind::Sha256 => Algo::Sha256,
        SumKind::Sha512 => Algo::Sha512,
        SumKind::Blake3 => Algo::Blake3,
        SumKind::Sha1 => Algo::Sha1,
        SumKind::Md5 => Algo::Md5,
    }
}

fn known_twin(twin: &Twin) -> duplicates::Twin {
    let Stamp {
        id,
        size,
        modified,
        changed,
    } = twin.stamp;
    duplicates::Twin {
        path: twin.path.clone(),
        stamp: stamp::Stamp {
            id,
            size,
            modified,
            changed,
        },
    }
}

fn shown_twin(twin: duplicates::Twin) -> Twin {
    Twin {
        path: twin.path,
        stamp: shown_stamp(twin.stamp),
    }
}

pub(crate) fn shown_stamp(stamp: stamp::Stamp) -> Stamp {
    let stamp::Stamp {
        id,
        size,
        modified,
        changed,
    } = stamp;
    Stamp {
        id,
        size,
        modified,
        changed,
    }
}

fn meanwhile<R: Send>(work: impl FnOnce() -> R + Send, mut tick: impl FnMut()) -> R {
    thread::scope(|scope| {
        let (busy, ended) = channel::<()>();
        let worker = scope.spawn(move || {
            let _busy = busy;
            work()
        });
        while ended.recv_timeout(PACE) == Err(RecvTimeoutError::Timeout) {
            tick();
        }
        let done = worker.join().unwrap_or_else(|panic| resume_unwind(panic));
        tick();
        done
    })
}

struct Batch<T>(Mutex<Vec<T>>);

impl<T> Batch<T> {
    fn new() -> Batch<T> {
        Batch(Mutex::new(Vec::new()))
    }

    fn add(&self, items: impl IntoIterator<Item = T>) {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.extend(items);
    }

    fn pass_on(&self, tell: &mut Tell, finding: fn(Vec<T>) -> Finding) {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let items = std::mem::take(&mut *waiting);
        drop(waiting);
        if !items.is_empty() {
            tell(finding(items));
        }
    }
}

fn tell_read(done: &AtomicU64, whole: &AtomicU64, tell: &mut Tell) {
    let (done, whole) = (done.load(Ordering::Relaxed), whole.load(Ordering::Relaxed));
    if whole > 0 {
        tell(Finding::Read { done, whole });
    }
}

struct Named {
    path: PathBuf,
    name: OsString,
    size: u64,
}

fn all_files(files: &[PathBuf], stop: &AtomicBool) -> io::Result<Vec<Named>> {
    let (mut all, base) = (Vec::new(), common(files));
    for file in files {
        let facts = file.metadata()?;
        if facts.is_file() {
            all.push(named(file.clone(), &base, facts.len()));
            continue;
        }
        let mut open = vec![file.clone()];
        while let Some(folder) = open.pop().filter(|_| !stop.load(Ordering::Relaxed)) {
            for entry in folder.read_dir()? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    open.push(entry.path());
                } else if kind.is_file() {
                    all.push(named(entry.path(), &base, entry.metadata()?.len()));
                }
            }
        }
    }
    all.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    Ok(all)
}

fn common(files: &[PathBuf]) -> PathBuf {
    let mut folders = files.iter().filter_map(|file| file.parent());
    let first = folders.next().unwrap_or(Path::new(""));
    folders.fold(first.into(), |base, folder| {
        let same = base.components().zip(folder.components());
        same.take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
    })
}

fn named(path: PathBuf, base: &Path, size: u64) -> Named {
    let name = match path.strip_prefix(base) {
        Ok(below) if !base.as_os_str().is_empty() => {
            let parts: Vec<_> = below.components().map(|part| part.as_os_str()).collect();
            parts.join(OsStr::new("/"))
        }
        _ => path.clone().into_os_string(),
    };
    Named { path, name, size }
}

fn sum(
    files: &[PathBuf],
    kinds: &[SumKind],
    stop: &AtomicBool,
    tell: &mut Tell,
) -> io::Result<usize> {
    let algos: Vec<Algo> = kinds.iter().map(|&kind| algo(kind)).collect();
    let (done, whole, sums) = (AtomicU64::new(0), AtomicU64::new(0), Batch::new());
    let work = || {
        let files = all_files(files, stop)?;
        whole.store(files.iter().map(|file| file.size).sum(), Ordering::Relaxed);
        for Named { path, name, .. } in files {
            let values = match read_sums(&path, &algos, &done, stop) {
                Ok(None) => break,
                Ok(Some(values)) => values.into_iter().map(|(_, value)| Ok(value)).collect(),
                Err(error) => vec![Err(why(&error)); kinds.len()],
            };
            sums.add(kinds.iter().zip(values).map(|(&kind, value)| Sum {
                name: name.clone(),
                kind,
                value,
            }));
        }
        Ok(0)
    };
    meanwhile(work, || {
        tell_read(&done, &whole, tell);
        sums.pass_on(tell, Finding::Sums);
    })
}

fn read_sums(
    path: &Path,
    algos: &[Algo],
    done: &AtomicU64,
    stop: &AtomicBool,
) -> io::Result<Option<checksum::Sums>> {
    if checksum::not_downloaded(path) {
        let words = tr!("it is only in the cloud. Open it to download it");
        return Err(io::Error::other(words));
    }
    let before = stamp::Stamp::of_what_is_read(path)?;
    let sums = checksum::hash_file(path, algos, done, stop)?;
    if stamp::Stamp::of_what_is_read(path)? != before {
        return Err(io::Error::other(tr!("it changed while it was read")));
    }
    Ok(sums)
}

fn check(list: &Path, stop: &AtomicBool, tell: &mut Tell) -> io::Result<usize> {
    let (algos, lines) = checksum::read_list(list)?;
    let base = list.parent().unwrap_or(Path::new(""));
    let (done, whole, checked) = (AtomicU64::new(0), AtomicU64::new(0), Batch::new());
    let work = || {
        let mut names = lines.iter().map(|line| line.name.to_string_lossy());
        checksum::check_list(base, &algos, &lines, &done, &whole, stop, |_, status| {
            checked.add(names.next().map(|name| Checked {
                name: name.into(),
                verdict: verdict(status),
            }));
        });
    };
    meanwhile(work, || {
        tell_read(&done, &whole, tell);
        checked.pass_on(tell, Finding::Checked);
    });
    Ok(0)
}

fn verdict(status: Status) -> Verdict {
    match status {
        Status::Ok => Verdict::Right,
        Status::Failed => Verdict::Changed,
        Status::Missing => Verdict::Missing,
        Status::Unreadable(why) => Verdict::Unread(plain_error(&why)),
        Status::Invalid => Verdict::Invalid,
    }
}

fn find_copies(
    folder: &Path,
    hidden: bool,
    stop: &AtomicBool,
    tell: &mut Tell,
) -> io::Result<usize> {
    let progress = Progress::default();
    let finder = duplicates::Finder {
        hidden,
        progress: &progress,
        stop,
    };
    let found = meanwhile(
        || finder.find(folder),
        || match progress.whole.load(Ordering::Relaxed) {
            0 => tell(Finding::Seen(progress.files.load(Ordering::Relaxed))),
            _ => tell_read(&progress.done, &progress.whole, tell),
        },
    )?;
    let found = found.unwrap_or_default();
    let twins = |group: duplicates::Group| group.files.into_iter().map(shown_twin).collect();
    tell(Finding::Copies(
        found.groups.into_iter().map(twins).collect(),
    ));
    Ok(found.left_out)
}

fn find_empty(
    folder: &Path,
    hidden: bool,
    stop: &AtomicBool,
    tell: &mut Tell,
) -> io::Result<usize> {
    let count = AtomicUsize::new(0);
    let finder = empty_folders::Finder {
        hidden,
        stop,
        count: &count,
    };
    let seen = || Finding::Seen(count.load(Ordering::Relaxed));
    let found = meanwhile(|| finder.find(folder), || tell(seen()))?;
    let found = found.unwrap_or_default();
    tell(Finding::Empty(found.empty));
    Ok(found.left_out)
}

fn weight(size: DirSizeSummary) -> Weight {
    Weight {
        bytes: size.bytes,
        files: size.files,
        folders: size.dirs,
        partial: size.incomplete,
        elsewhere: size.elsewhere,
    }
}

fn weigh(folder: &Path, stop: &AtomicBool, tell: &mut Tell) -> io::Result<usize> {
    let seen = &AtomicU64::new(0);
    let count = || Finding::Seen(seen.load(Ordering::Relaxed) as usize);
    let room = meanwhile(|| Meter { stop, seen }.room(folder), || tell(count()))?;
    let room = room.unwrap_or_default();
    let portion = |item: fs_room::Item| Portion {
        name: item.name,
        folder: item.folder,
        weight: weight(item.size),
    };
    tell(Finding::Space(Space {
        portions: room.items.into_iter().map(portion).collect(),
        whole: weight(room.whole),
        disk: room_of(folder),
    }));
    Ok(0)
}

fn weigh_each(folders: &[PathBuf], stop: &AtomicBool, tell: &mut Tell) {
    let (seen, weighed) = (&AtomicU64::new(0), Batch::new());
    let meter = Meter { stop, seen };
    let done = |i, size: Option<_>| weighed.add([(i, size.map(weight))]);
    meanwhile(
        || meter.folders(folders, &done),
        || weighed.pass_on(tell, Finding::Weighed),
    );
}

fn measure_each(media: &dyn MediaProbe, files: &[PathBuf], stop: &AtomicBool, tell: &mut Tell) {
    let measured = Batch::new();
    let work = || {
        let wanted = |_: &(usize, &PathBuf)| !stop.load(Ordering::Relaxed);
        for (i, file) in files.iter().enumerate().take_while(wanted) {
            measured.add([(i, measure(media, file).unwrap_or_default())]);
        }
    };
    meanwhile(work, || measured.pass_on(tell, Finding::Measured));
}

fn measure(media: &dyn MediaProbe, file: &Path) -> Option<Measure> {
    let facts = here(file, file.metadata()).ok()?;
    if !facts.is_file() {
        return None;
    }
    if kind_of(file) == Kind::Image {
        let pixels = picture_size(file);
        return Some(Measure {
            pixels,
            length: None,
        });
    }
    let info = media.probe(file).ok()?;
    let sides = info.video.map(|video| (video.width, video.height));
    Some(Measure {
        pixels: sides.filter(|&(width, height)| width > 0 && height > 0),
        length: info.duration,
    })
}

fn compare(
    [left, right]: &[PathBuf; 2],
    contents: bool,
    stop: &AtomicBool,
    tell: &mut Tell,
) -> io::Result<usize> {
    let progress = &Progress::default();
    let comparer = Comparer {
        contents,
        progress,
        stop,
    };
    let found = meanwhile(
        || comparer.compare(left, right),
        || match progress.whole.load(Ordering::Relaxed) {
            0 => tell(Finding::Seen(progress.files.load(Ordering::Relaxed))),
            _ => tell_read(&progress.done, &progress.whole, tell),
        },
    )?;
    let found = found.unwrap_or_default();
    tell(Finding::Compared(
        found.rows.into_iter().map(couple).collect(),
    ));
    Ok(found.left_out)
}

fn couple(row: folder_compare::Row) -> Couple {
    use folder_compare::State;
    let half = |side: folder_compare::Side| Half {
        path: side.path,
        seen: shown_seen(side.seen),
    };
    Couple {
        left: row.left.map(half),
        right: row.right.map(half),
        beside: row.beside,
        is: match row.state {
            State::Same => Match::Same,
            State::LeftNewer => Match::LeftNewer,
            State::RightNewer => Match::RightNewer,
            State::Differs => Match::Differs,
            State::LeftOnly => Match::LeftOnly,
            State::RightOnly => Match::RightOnly,
        },
    }
}

fn shown_seen(seen: folder_compare::Seen) -> Seen {
    Seen {
        shape: match seen.kind {
            folder_compare::Kind::File => Shape::File,
            folder_compare::Kind::Folder => Shape::Folder,
            folder_compare::Kind::Link => Shape::Link,
        },
        size: seen.size,
        modified: seen.modified,
        inside: seen.inside,
    }
}

fn known_seen(seen: Seen) -> folder_compare::Seen {
    folder_compare::Seen {
        kind: match seen.shape {
            Shape::File => folder_compare::Kind::File,
            Shape::Folder => folder_compare::Kind::Folder,
            Shape::Link => folder_compare::Kind::Link,
        },
        size: seen.size,
        modified: seen.modified,
        inside: seen.inside,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use oryn_core::cloud::{CloudState, simulate};
    use oryn_core::media::{MediaInfo, VideoStream};

    use super::*;
    use crate::read::shed::Probe;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    struct Room(tempfile::TempDir);

    impl Room {
        fn new(files: &[(&str, &str)]) -> Room {
            let room = Room(tempfile::tempdir().expect("a folder"));
            for (name, text) in files {
                room.write(name, text);
            }
            room
        }

        fn at(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.at(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, text).expect("a file");
        }
    }

    fn disk() -> DiskUtilities {
        let probe = Probe(Some(MediaInfo {
            duration: Some(Duration::from_secs(65)),
            video: Some(VideoStream {
                width: 640,
                height: 360,
                ..VideoStream::default()
            }),
            ..MediaInfo::default()
        }));
        DiskUtilities::new(Box::new(probe))
    }

    #[test]
    fn pictures_and_films_are_measured_and_the_rest_told_as_nothing() {
        let room = Room::new(&[("film.mp4", "film"), ("broken.png", "no picture")]);
        let picture =
            b"GIF89a\x1e\0\x14\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";
        fs::write(room.at("a.gif"), picture).expect("a picture");
        let cloud = room.at("cloud.mp4");
        fs::write(&cloud, "film").expect("a file");
        simulate(&cloud, Some(CloudState::Placeholder));
        let names = ["a.gif", "film.mp4", "broken.png", "gone.png", "cloud.mp4"];
        let paths: Vec<PathBuf> = names.iter().map(|name| room.at(name)).collect();
        let told = run(Job::MeasureEach(paths.clone()));
        simulate(&cloud, None);
        let found = told.iter().filter_map(|finding| match finding {
            Finding::Measured(found) => Some(found.clone()),
            _ => None,
        });
        let mut found = found.collect::<Vec<_>>().concat();
        found.sort_by_key(|(i, _)| *i);
        let picture = Measure {
            pixels: Some((30, 20)),
            length: None,
        };
        let film = Measure {
            pixels: Some((640, 360)),
            length: Some(Duration::from_secs(65)),
        };
        let nothing = Measure::default();
        let right = [picture, film, nothing, nothing, nothing];
        assert_eq!(found, right.into_iter().enumerate().collect::<Vec<_>>());
        assert_eq!(told.last(), Some(&Finding::Done { left_out: 0 }));
    }

    fn run(job: Job) -> Vec<Finding> {
        let mut told = Vec::new();
        disk().run(&job, &AtomicBool::new(false), &mut |finding| {
            told.push(finding);
        });
        told
    }

    #[test]
    fn files_on_the_shelf_are_looked_for() {
        let room = Room::new(&[("a.txt", "a"), ("folder/b.txt", "b")]);
        let paths = ["a.txt", "folder", "gone"].map(|name| room.at(name));
        let there = [Some(false), Some(true), None];
        let right = paths.iter().cloned().zip(there).collect();
        assert_eq!(
            run(Job::LookFor(paths.to_vec())),
            [Finding::LookedFor(right), Finding::Done { left_out: 0 }]
        );
    }

    #[test]
    fn a_new_key_is_told_with_the_places_of_its_halves() {
        let room = Room::new(&[("age-key.pub", "mine")]);
        let made = Finding::Key {
            private: room.at("age-key 2.txt"),
            public: room.at("age-key 2.pub"),
        };
        assert_eq!(run(Job::MakeKey(room.at(""))), [made]);
        assert!(room.at("age-key 2.txt").is_file());
    }

    fn sums(told: &[Finding]) -> Vec<Sum> {
        let sums = told.iter().filter_map(|finding| match finding {
            Finding::Sums(sums) => Some(sums.clone()),
            _ => None,
        });
        sums.flatten().collect()
    }

    fn sum_all(files: Vec<PathBuf>, kinds: &[SumKind]) -> Vec<Finding> {
        run(Job::Sum {
            files,
            kinds: kinds.to_vec(),
        })
    }

    #[test]
    fn a_file_has_a_sum_of_every_kind() {
        let room = Room::new(&[("abc", "abc")]);
        let kinds = [&SumKind::SAFE[..], &SumKind::WEAK].concat();
        let told = sum_all(vec![room.at("abc")], &kinds);
        let found = sums(&told);
        assert_eq!(found.iter().map(|sum| sum.kind).collect::<Vec<_>>(), kinds);
        assert_eq!(found[0].value.as_deref(), Ok(ABC));
        let md5 = "900150983cd24fb0d6963f7d28e17f72";
        assert_eq!(found[4].value.as_deref(), Ok(md5));
        assert_eq!(told.last(), Some(&Finding::Done { left_out: 0 }));
        assert!(told.contains(&Finding::Read { done: 3, whole: 3 }));
    }

    #[test]
    fn a_list_of_a_folder_and_a_file_is_written_and_checked_again() {
        let room = Room::new(&[("in/deep/b", "b"), ("in/a", "a"), ("c", "abc")]);
        let found = sums(&sum_all(
            vec![room.at("in"), room.at("c")],
            &[SumKind::Sha256],
        ));
        let names: Vec<_> = found.iter().map(|sum| sum.name.to_string_lossy()).collect();
        assert_eq!(names, ["c", "in/a", "in/deep/b"]);
        let text = String::from_utf8(disk().list(&found)).expect("a text");
        assert!(text.starts_with(&format!("{ABC}  c\n")));
        let text = format!("{text}{ABC}  gone\n{ABC}  ../c\n");
        room.write("all.sha256", &text);
        room.write("in/a", "other");
        let told = run(Job::CheckList(room.at("all.sha256")));
        let lines = told.iter().filter_map(|finding| match finding {
            Finding::Checked(lines) => Some(lines.clone()),
            _ => None,
        });
        let verdicts: Vec<_> = lines.flatten().map(|line| line.verdict).collect();
        let right = [
            Verdict::Right,
            Verdict::Changed,
            Verdict::Right,
            Verdict::Missing,
            Verdict::Invalid,
        ];
        assert_eq!(verdicts, right);
    }

    #[test]
    fn files_of_the_same_name_from_two_folders_are_told_apart() {
        let room = Room::new(&[("left/a", "a"), ("right/in/a", "b")]);
        let files = vec![room.at("left/a"), room.at("right/in/a")];
        let found = sums(&sum_all(files, &[SumKind::Sha256]));
        let names: Vec<_> = found.iter().map(|sum| sum.name.to_string_lossy()).collect();
        assert_eq!(names, ["left/a", "right/in/a"]);
        let apart = named("/a/b".into(), Path::new(""), 0);
        assert_eq!(apart.name, "/a/b");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_that_is_no_text_is_listed_as_it_is() {
        use std::os::unix::ffi::OsStrExt;
        let room = Room::new(&[("in/a", "abc")]);
        let odd = room.at("in").join(OsStr::from_bytes(b"\xff"));
        fs::rename(room.at("in/a"), odd).expect("a file");
        let found = sums(&sum_all(vec![room.at("in")], &[SumKind::Sha256]));
        let line = [ABC.as_bytes(), b"  in/\xff\n"].concat();
        assert_eq!(disk().list(&found), line);
    }

    #[test]
    fn what_cannot_be_read_is_told_and_leaves_the_rest() {
        let room = Room::new(&[("a", "abc"), ("b", "abc"), ("bad.sha256", "words")]);
        let cloud = oryn_core::cloud::CloudState::Placeholder;
        oryn_core::cloud::simulate(&room.at("a"), Some(cloud));
        let found = sums(&sum_all(
            vec![room.at("a"), room.at("b")],
            &[SumKind::Sha256],
        ));
        oryn_core::cloud::simulate(&room.at("a"), None);
        assert!(found[0].value.is_err());
        assert_eq!(found[1].value.as_deref(), Ok(ABC));
        assert_eq!(disk().list(&found[..1]), b"");
        let gone = "it is not there any more";
        for job in [
            Job::Sum {
                files: vec![room.at("gone")],
                kinds: vec![SumKind::Sha256],
            },
            Job::CheckList(room.at("gone")),
            Job::FindCopies {
                folder: room.at("gone"),
                hidden: false,
            },
            Job::FindEmpty {
                folder: room.at("gone"),
                hidden: false,
            },
            Job::Weigh(room.at("gone")),
        ] {
            assert_eq!(run(job).last(), Some(&Finding::Failed(gone.into())));
        }
        assert_eq!(
            verdict(Status::Unreadable("Denied (os error 5)".into())),
            Verdict::Unread("Denied".into())
        );
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(why(&denied), "there is no permission for it");
    }

    #[test]
    fn nothing_is_told_of_what_was_stopped() {
        let room = Room::new(&[("in/a", "abc"), ("in/b", "abc"), ("l.sha256", ABC)]);
        let hidden = false;
        for job in [
            Job::Sum {
                files: vec![room.at("in"), room.at("in/a")],
                kinds: vec![SumKind::Sha256],
            },
            Job::FindCopies {
                folder: room.at("in"),
                hidden,
            },
            Job::Weigh(room.at("in")),
            Job::WeighEach(vec![room.at("in")]),
        ] {
            let mut told = Vec::new();
            disk().run(&job, &AtomicBool::new(true), &mut |finding| {
                told.push(finding);
            });
            let ends =
                |finding: &Finding| matches!(finding, Finding::Done { .. } | Finding::Failed(_));
            assert!(!told.iter().any(ends) && sums(&told).is_empty());
        }
    }

    #[test]
    fn a_duplicate_goes_only_while_what_stays_is_as_it_was() {
        let room = Room::new(&[("a", "abc"), ("in/b", "abc"), ("c", "abcd")]);
        let told = run(Job::FindCopies {
            folder: room.0.path().into(),
            hidden: false,
        });
        assert!(told.contains(&Finding::Seen(3)));
        let groups = told.iter().find_map(|finding| match finding {
            Finding::Copies(groups) => Some(groups.clone()),
            _ => None,
        });
        let mut twins = groups.expect("they are found").remove(0);
        let stays = vec![twins.remove(0)];
        let spares = Spares::Copies { goes: twins, stays };
        assert_eq!(disk().may_go(&spares, 0), Ok(()));
        room.write("a", "other");
        let why = "the file that was to stay changed or is gone";
        assert_eq!(disk().may_go(&spares, 0), Err(why.into()));
        room.write("in/b", "other");
        assert_eq!(disk().may_go(&spares, 0), Err("it changed since".into()));
        fs::remove_file(room.at("in/b")).expect("it goes");
        let gone = "it is not there any more";
        assert_eq!(disk().may_go(&spares, 0), Err(gone.into()));
    }

    #[test]
    fn an_empty_folder_goes_only_while_it_is_empty() {
        let room = Room::new(&[("full/a", "abc")]);
        fs::create_dir_all(room.at("bare/deep")).expect("a folder");
        let told = run(Job::FindEmpty {
            folder: room.0.path().into(),
            hidden: false,
        });
        let folders = vec![room.at("bare")];
        assert!(told.contains(&Finding::Empty(folders.clone())));
        let spares = Spares::Empty(folders);
        assert_eq!(disk().may_go(&spares, 0), Ok(()));
        room.write("bare/deep/new", "abc");
        let why = "there is something in it by now";
        assert_eq!(disk().may_go(&spares, 0), Err(why.into()));
        fs::remove_dir_all(room.at("bare")).expect("it goes");
        assert!(disk().may_go(&spares, 0).is_err());
    }

    #[test]
    fn a_folder_is_weighed_with_the_disk_it_is_on() {
        let room = Room::new(&[("in/a", "abc"), ("in/deep/b", "abcd"), ("c", "abcde")]);
        let told = run(Job::Weigh(room.0.path().into()));
        let space = told.iter().find_map(|finding| match finding {
            Finding::Space(space) => Some(space.clone()),
            _ => None,
        });
        let space = space.expect("it is weighed");
        let portions: Vec<_> = (space.portions.iter())
            .map(|p| (p.name.to_str().unwrap(), p.folder, p.weight.bytes))
            .collect();
        assert_eq!(portions, [("in", true, 7), ("c", false, 5)]);
        let whole = Weight {
            bytes: 12,
            files: 3,
            folders: 2,
            ..Weight::default()
        };
        assert_eq!(space.whole, whole);
        let disk = space.disk.expect("a disk");
        assert!(disk.total > 0 && disk.free <= disk.total);
        assert!(told.contains(&Finding::Seen(3)));
        assert_eq!(told.last(), Some(&Finding::Done { left_out: 0 }));
    }

    #[test]
    fn each_folder_is_weighed_and_one_that_is_gone_has_nothing() {
        let room = Room::new(&[("in/a", "abc"), ("on/b", "abcd")]);
        let folders = ["in", "gone", "on"].map(|name| room.at(name));
        let told = run(Job::WeighEach(folders.into()));
        let weights = told.iter().filter_map(|finding| match finding {
            Finding::Weighed(weights) => Some(weights.clone()),
            _ => None,
        });
        let mut weights: Vec<_> = weights.flatten().collect();
        weights.sort_by_key(|(i, _)| *i);
        let bytes: Vec<_> = (weights.into_iter())
            .map(|(_, weight)| weight.map(|weight| weight.bytes))
            .collect();
        assert_eq!(bytes, [Some(3), None, Some(4)]);
        assert_eq!(told.last(), Some(&Finding::Done { left_out: 0 }));
    }

    #[test]
    fn a_text_is_found_replaced_and_put_back() {
        let room = Room::new(&[("a.txt", "one\nthe cat"), ("b.txt", "dog")]);
        let rule = |find: &str, regex| Rule {
            find: find.into(),
            replace: "cow".into(),
            regex,
            ..Rule::default()
        };
        let find = |rule| {
            run(Job::FindText {
                folder: room.0.path().into(),
                hidden: false,
                rule,
            })
        };
        let told = find(rule("cat", false));
        assert_eq!(told.last(), Some(&Finding::Done { left_out: 0 }));
        let files = told.iter().find_map(|finding| match finding {
            Finding::Spotted { files, more: false } => Some(files.clone()),
            _ => None,
        });
        let [file] = &files.expect("the files")[..] else {
            panic!("one file");
        };
        let (print, spots) = file.spots.clone().expect("a text");
        assert_eq!((spots.len(), spots[0].line), (1, 2));
        let edit = Rewrite {
            path: file.path.clone(),
            print,
            swaps: vec![spots[0].swap.clone()],
        };
        let text = || fs::read_to_string(room.at("a.txt")).expect("a text");
        let back = disk().rewrite(&edit).expect("it is written");
        assert_eq!(text(), "one\nthe cow");
        assert_eq!(disk().rewrite(&edit), Err("it changed since".to_string()));
        disk().rewrite(&back).expect("it goes back");
        assert_eq!(text(), "one\nthe cat");
        fs::remove_file(room.at("a.txt")).expect("it goes");
        assert!(disk().rewrite(&edit).is_err());
        let why = find(rule("(", true));
        assert_eq!(why, [Finding::Failed("unclosed group".into())]);
    }

    #[test]
    fn two_folders_are_compared_and_what_was_seen_is_looked_at_again() {
        let room = Room::new(&[("l/a", "one"), ("r/a", "two!"), ("l/in/b", ""), ("r/c", "")]);
        let folders = ["l", "r"].map(|side| room.at(side));
        let told = run(Job::CompareFolders {
            folders: folders.clone(),
            contents: true,
        });
        assert_eq!(told.last(), Some(&Finding::Done { left_out: 0 }));
        let rows = told.iter().find_map(|finding| match finding {
            Finding::Compared(rows) => Some(rows.clone()),
            _ => None,
        });
        let rows = rows.expect("the rows");
        let is: Vec<_> = rows.iter().map(|row| row.is).collect();
        assert_eq!(is.len(), 3);
        assert_eq!(is[1..], [Match::RightOnly, Match::LeftOnly]);
        let utilities = disk();
        let half = rows[0].left.as_ref().expect("a file");
        let (path, seen) = (folders[0].join(&half.path), Some(half.seen));
        assert_eq!(utilities.is_as_seen(&path, seen), Ok(()));
        assert_eq!(utilities.is_as_seen(&room.at("none"), None), Ok(()));
        room.write("l/a", "longer");
        let changed = Err("it changed since".to_string());
        assert_eq!(utilities.is_as_seen(&path, seen), changed);
        let folder = rows[2].left.as_ref().map(|half| half.seen);
        assert_eq!(utilities.is_as_seen(&room.at("l/in"), folder), Ok(()));
        let same = [folders[0].clone(), folders[0].clone()];
        let told = run(Job::CompareFolders {
            folders: same,
            contents: false,
        });
        assert!(matches!(told.last(), Some(Finding::Failed(_))));
    }

    #[test]
    fn a_list_is_told_by_its_name_as_the_core_does() {
        for name in [
            "SHA256SUMS",
            "sha256sums.txt",
            "a.iso.sha256",
            "a.b3",
            "b3sum",
            "checksums.txt",
            "CHECKSUMS",
            "a.md5sum",
            "sha256",
            "a.txt",
            "a.sha256.gz",
            "sums",
            "a.checksums",
            "blake3sums",
        ] {
            assert_eq!(
                oryn_ui::is_sum_list(name),
                checksum::is_list(name),
                "{name}"
            );
        }
    }
}
