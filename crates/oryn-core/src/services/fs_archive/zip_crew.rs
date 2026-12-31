use super::{unreadable, Cancelled, Step, Stoppable, LARGE_FILE};
use crate::services::archive_format::Level;
use crate::services::deflate::Blocks;
use anyhow::{anyhow, Result};
use oryn_words::tr;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, Scope};
use std::time::Duration;
use zip::write::{PreparedZipFile, SimpleFileOptions, ZipFileBuilder};
use zip::ZipWriter;

pub(super) const SMALL_FILE: u64 = 8 * 1024 * 1024;
const MOST_THREADS: usize = 8;
const AHEAD: usize = 4;
const MOST_BYTES: u64 = 64 * 1024 * 1024;
const MOST_GROWTH: u64 = 4;
const PATIENCE: Duration = Duration::from_millis(50);

struct Job {
    name: String,
    path: PathBuf,
    options: SimpleFileOptions,
    done: Sender<Result<PreparedZipFile>>,
}

#[derive(Default)]
struct Signals {
    stop: AtomicBool,
    read: AtomicU64,
}

type Ready = Box<dyn FnOnce(&mut ZipWriter<File>) -> Result<()>>;

enum Next {
    File(u64, Receiver<Result<PreparedZipFile>>),
    Other(Ready),
}

pub(super) struct Crew<'a> {
    zip: ZipWriter<File>,
    out: File,
    step: Step<'a>,
    jobs: Sender<Job>,
    signals: Halt,
    line: VecDeque<Next>,
    files: usize,
    bytes: u64,
    most: usize,
}

impl<'a> Crew<'a> {
    pub(super) fn start<'s>(
        scope: &'s Scope<'s, '_>,
        file: File,
        step: Step<'a>,
    ) -> Result<Crew<'a>> {
        let threads = thread::available_parallelism().map_or(1, |n| n.get().min(MOST_THREADS));
        let (jobs, next) = channel::<Job>();
        let (next, signals) = (Arc::new(Mutex::new(next)), Arc::<Signals>::default());
        for _ in 0..threads {
            let (next, signals) = (next.clone(), signals.clone());
            scope.spawn(move || loop {
                let job = next.lock().unwrap_or_else(PoisonError::into_inner).recv();
                let Ok(job) = job else {
                    return;
                };
                let _ = job
                    .done
                    .send(pack(&job.name, &job.path, job.options, &signals));
            });
        }
        Ok(Crew {
            out: file.try_clone()?,
            zip: ZipWriter::new(file),
            step,
            jobs,
            signals: Halt(signals),
            line: VecDeque::new(),
            files: 0,
            bytes: 0,
            most: threads * AHEAD,
        })
    }

    pub(super) fn add_large(
        &mut self,
        name: &str,
        path: &Path,
        options: SimpleFileOptions,
        level: Level,
    ) -> Result<()> {
        let mut file = File::open(path).map_err(|e| unreadable(path, e))?;
        let zip64 = file.metadata()?.len() >= LARGE_FILE;
        self.caught_up()?
            .start_file(name, options.large_file(zip64))?;
        let mut blocks = Blocks::new(&self.out, level.preset());
        let mut buffer = vec![0; 256 * 1024];
        loop {
            let count = file.read(&mut buffer).map_err(|e| unreadable(path, e))?;
            if !(self.step)(count as u64) {
                return Err(anyhow!(Cancelled));
            }
            if count == 0 {
                break;
            }
            blocks.write_all(&buffer[..count])?;
        }
        let (size, crc) = blocks.finish()?;
        if !zip64 && size > u64::from(u32::MAX) {
            return Err(anyhow!(tr!(
                "{file} grew while it was read",
                file = path.display()
            )));
        }
        unsafe { self.zip.set_file_metadata(size, crc)? };
        Ok(())
    }

    pub(super) fn add_file(
        &mut self,
        name: &str,
        path: &Path,
        size: u64,
        options: SimpleFileOptions,
    ) -> Result<()> {
        while !self.has_room(size) {
            self.write_next()?;
        }
        let (done, result) = channel();
        let job = Job {
            name: name.into(),
            path: path.into(),
            options,
            done,
        };
        self.jobs.send(job)?;
        self.files += 1;
        self.bytes += size;
        self.line.push_back(Next::File(size, result));
        Ok(())
    }

    fn has_room(&self, size: u64) -> bool {
        self.files == 0 || (self.files < self.most && self.bytes + size <= MOST_BYTES)
    }

    pub(super) fn add(
        &mut self,
        write: impl FnOnce(&mut ZipWriter<File>) -> Result<()> + 'static,
    ) -> Result<()> {
        self.line.push_back(Next::Other(Box::new(write)));
        while matches!(self.line.front(), Some(Next::Other(_))) {
            self.write_next()?;
        }
        Ok(())
    }

    pub(super) fn caught_up(&mut self) -> Result<&mut ZipWriter<File>> {
        while !self.line.is_empty() {
            self.write_next()?;
        }
        Ok(&mut self.zip)
    }

    pub(super) fn finish(mut self) -> Result<()> {
        self.caught_up()?;
        self.zip.finish()?;
        Ok(())
    }

    fn write_next(&mut self) -> Result<()> {
        match self.line.pop_front() {
            Some(Next::File(size, result)) => {
                self.files -= 1;
                self.bytes -= size;
                let file = self.wait_for(&result)?;
                self.zip.add_prepared_file(file)?;
            }
            Some(Next::Other(write)) => write(&mut self.zip)?,
            None => {}
        }
        Ok(())
    }

    fn wait_for(&self, result: &Receiver<Result<PreparedZipFile>>) -> Result<PreparedZipFile> {
        loop {
            let got = result.recv_timeout(PATIENCE);
            if !(self.step)(self.signals.0.read.swap(0, Ordering::Relaxed)) {
                return Err(anyhow!(Cancelled));
            }
            match got {
                Ok(done) => return done,
                Err(RecvTimeoutError::Timeout) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

struct Halt(Arc<Signals>);

impl Drop for Halt {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

fn pack(
    name: &str,
    path: &Path,
    options: SimpleFileOptions,
    signals: &Signals,
) -> Result<PreparedZipFile> {
    let step = |bytes| {
        signals.read.fetch_add(bytes, Ordering::Relaxed);
        !signals.stop.load(Ordering::Relaxed)
    };
    let most = SMALL_FILE * MOST_GROWTH;
    let file = File::open(path).map_err(|e| unreadable(path, e))?;
    let mut file = Stoppable::new(file.take(most), &step);
    let mut builder = ZipFileBuilder::new(name, options)?;
    let read = std::io::copy(&mut file, &mut builder).map_err(|e| unreadable(path, e))?;
    if read == most {
        return Err(anyhow!(tr!(
            "{file} grew while it was read",
            file = path.display()
        )));
    }
    Ok(builder.finish()?)
}

#[cfg(test)]
mod tests {
    use super::super::{compress_stepwise, extract_archive};
    use super::*;
    use crate::services::archive_format::Packing;
    use std::cell::Cell;
    use std::fs;

    fn filled() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("Set");
        for folder in 0..4 {
            let folder = src.join(format!("in {folder}"));
            fs::create_dir_all(&folder).unwrap();
            for n in 0..40 {
                fs::write(
                    folder.join(format!("{n}.txt")),
                    n.to_string().repeat(n * 99),
                )
                .unwrap();
            }
        }
        let large = fs::File::create(src.join("in 1/large.bin")).unwrap();
        large.set_len(SMALL_FILE + 1).unwrap();
        (tmp, src)
    }

    #[test]
    fn many_files_come_back_whole_and_in_their_order() {
        let (tmp, src) = filled();
        let (zip, read) = (tmp.path().join("a.zip"), Cell::new(0));
        let count = |bytes| {
            read.set(read.get() + bytes);
            true
        };
        compress_stepwise(std::slice::from_ref(&src), &zip, Packing::default(), &count).unwrap();
        let files = walkdir::WalkDir::new(&src).into_iter().flatten();
        let files: Vec<_> = files.filter(|file| file.file_type().is_file()).collect();
        let whole: u64 = files.iter().map(|f| f.metadata().unwrap().len()).sum();
        assert_eq!(read.get(), whole);
        let mut archive = zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        let mut stored = Vec::new();
        for n in 0..archive.len() {
            let name = archive.by_index(n).unwrap().name().unwrap().into_owned();
            stored.extend((!name.ends_with('/')).then_some(name));
        }
        let name = |path: &Path| path.strip_prefix(tmp.path()).unwrap().to_path_buf();
        let names: Vec<_> = files.iter().map(|file| name(file.path())).collect();
        let stored: Vec<_> = stored.iter().map(PathBuf::from).collect();
        assert_eq!(stored, names);
        let out = tmp.path().join("out");
        extract_archive(&zip, &out).unwrap();
        for (file, name) in files.iter().zip(names) {
            assert!(fs::read(file.path()).unwrap() == fs::read(out.join(name)).unwrap());
        }
    }

    #[test]
    fn what_waits_in_memory_is_limited_by_files_and_by_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = File::create(tmp.path().join("a.zip")).unwrap();
        thread::scope(|scope| {
            let mut crew = Crew::start(scope, zip, &|_| true).unwrap();
            assert!(crew.has_room(u64::MAX), "one file always goes");
            (crew.files, crew.bytes) = (1, MOST_BYTES - 1);
            assert!(crew.has_room(1) && !crew.has_room(2));
            (crew.files, crew.bytes) = (crew.most, 0);
            assert!(!crew.has_room(0));
        });
    }

    #[test]
    fn a_file_that_grows_without_end_is_given_up() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.log");
        let file = File::create(&path).unwrap();
        file.set_len(SMALL_FILE * MOST_GROWTH + 1).unwrap();
        let options = SimpleFileOptions::default().compression_level(Some(1));
        let error = pack("a.log", &path, options, &Signals::default()).err();
        assert!(error
            .unwrap()
            .to_string()
            .ends_with("grew while it was read"));
    }

    #[test]
    fn a_stop_ends_all_threads_and_leaves_no_archive() {
        let (tmp, src) = filled();
        let (zip, read) = (tmp.path().join("a.zip"), Cell::new(0));
        let stop = |bytes| {
            read.set(read.get() + bytes);
            read.get() < 10_000
        };
        let error = compress_stepwise(&[src], &zip, Packing::default(), &stop).unwrap_err();
        assert!(error.is::<Cancelled>());
        assert!(!zip.exists());
    }

    #[test]
    fn a_large_file_can_be_stopped_and_needs_to_be_readable() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("large.bin");
        let large = File::create(&path).unwrap();
        large.set_len(SMALL_FILE * 3).unwrap();
        let zip = tmp.path().join("a.zip");
        let read = Cell::new(0);
        let stop = |bytes| {
            read.set(read.get() + bytes);
            read.get() <= SMALL_FILE
        };
        let files = std::slice::from_ref(&path);
        let error = compress_stepwise(files, &zip, Packing::default(), &stop).unwrap_err();
        assert!(error.is::<Cancelled>());
        assert!(!zip.exists() && read.get() < SMALL_FILE * 2);
        thread::scope(|scope| {
            let mut crew = Crew::start(scope, File::create(&zip).unwrap(), &|_| true).unwrap();
            let options = SimpleFileOptions::default();
            let gone = crew.add_large("a", &tmp.path().join("gone"), options, Level::Fast);
            assert!(gone.unwrap_err().to_string().starts_with("Cannot read"));
        });
    }
}
