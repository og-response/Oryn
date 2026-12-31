use anyhow::{anyhow, Result};
use oryn_words::tr;
use std::cell::{Cell, RefCell};
use std::io::{self, Read, Seek, SeekFrom};

pub(crate) const MAX_EXTRACT_ENTRIES: usize = 50_000;
const MOST_ENTRIES: u64 = 1_000_000;
const BYTES_FOR_AN_ENTRY: u64 = 256;
pub(crate) const MAX_TOTAL_EXTRACT_BYTES: u64 = 5 * 1024 * 1024 * 1024;
const LARGE_RATIO: u64 = 20;
pub(crate) const MAX_LINK_BYTES: u64 = 4096;
const MAX_RATIO: u64 = 1_000;
const RATIO_FLOOR: u64 = 256 * 1024 * 1024;
const MAX_HEADER_BYTES: u64 = 1024 * 1024;

#[cfg(test)]
thread_local! {
    static FLOOR: Cell<u64> = const { Cell::new(RATIO_FLOOR) };
}

#[cfg(test)]
pub(crate) fn set_floor(bytes: u64) {
    FLOOR.set(bytes);
}

fn ratio_floor() -> u64 {
    #[cfg(test)]
    return FLOOR.get();
    #[cfg(not(test))]
    RATIO_FLOOR
}

#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cancelled")
    }
}

impl std::error::Error for Cancelled {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Cancelled,
    TooBig,
    TooMany,
    Damaged,
}

pub(crate) struct Guard<'a> {
    limit: u64,
    most_entries: usize,
    written: Cell<u64>,
    header_end: Cell<u64>,
    entries: Cell<usize>,
    stop: Cell<Option<Stop>>,
    damage: RefCell<String>,
    cancelled: &'a dyn Fn() -> bool,
}

impl<'a> Guard<'a> {
    pub(crate) fn new(archive_len: u64, cancelled: &'a dyn Fn() -> bool) -> Self {
        let by_ratio = archive_len.saturating_mul(MAX_RATIO).max(ratio_floor());
        let cap = archive_len
            .saturating_mul(LARGE_RATIO)
            .max(MAX_TOTAL_EXTRACT_BYTES);
        let most_entries = (archive_len / BYTES_FOR_AN_ENTRY).min(MOST_ENTRIES) as usize;
        Self {
            limit: by_ratio.min(cap),
            most_entries: most_entries.max(MAX_EXTRACT_ENTRIES),
            written: Cell::new(0),
            header_end: Cell::new(u64::MAX),
            entries: Cell::new(0),
            stop: Cell::new(None),
            damage: RefCell::new(String::new()),
            cancelled,
        }
    }

    pub(crate) fn limit(&self) -> u64 {
        self.limit
    }

    pub(crate) fn headers_only(&self, stored: u64) {
        self.header_end.set(
            self.written
                .get()
                .saturating_add(stored)
                .saturating_add(MAX_HEADER_BYTES),
        );
    }

    pub(crate) fn expect(&self, entries: usize) -> Result<()> {
        if entries > self.most_entries {
            self.stop.set(Some(Stop::TooMany));
        }
        self.check()
    }

    pub(crate) fn any_size(&self) {
        self.header_end.set(u64::MAX);
    }

    pub(crate) fn entry(&self) -> Result<()> {
        self.entries.set(self.entries.get() + 1);
        if self.entries.get() > self.most_entries {
            self.stop.set(Some(Stop::TooMany));
        }
        self.check()
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.stop.get().is_none() && (self.cancelled)() {
            self.stop.set(Some(Stop::Cancelled));
        }
        match self.stop.get() {
            None => Ok(()),
            Some(Stop::Cancelled) => Err(anyhow!(Cancelled)),
            Some(Stop::TooMany) => Err(anyhow!(tr!(
                "Stopped: the archive holds more than {count} item",
                "Stopped: the archive holds more than {count} items",
                count = self.most_entries
            ))),
            Some(Stop::Damaged) => Err(anyhow!(tr!(
                "Stopped: the archive is damaged ({why})",
                why = self.damage.borrow()
            ))),
            Some(Stop::TooBig) => Err(anyhow!(tr!(
                "Stopped: the archive unpacks to more than {size}, too much for its size",
                size = crate::format::fmt_size(Some(self.limit))
            ))),
        }
    }

    pub(crate) fn read<R: Read>(&self, inner: R) -> Metered<'_, 'a, R> {
        Metered {
            guard: self,
            inner,
            stream: false,
        }
    }

    pub(crate) fn stream<R: Read>(&self, inner: R) -> Metered<'_, 'a, R> {
        Metered {
            guard: self,
            inner,
            stream: true,
        }
    }
}

pub(crate) struct Metered<'g, 'a, R> {
    guard: &'g Guard<'a>,
    inner: R,
    stream: bool,
}

impl<R: Read> Read for Metered<'_, '_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let guard = self.guard;
        if let Err(e) = guard.check() {
            return Err(io::Error::other(e.to_string()));
        }
        let n = self.inner.read(buf).inspect_err(|e| {
            if self.stream && guard.stop.get().is_none() {
                *guard.damage.borrow_mut() = e.to_string();
                guard.stop.set(Some(Stop::Damaged));
            }
        })?;
        let total = guard.written.get().saturating_add(n as u64);
        guard.written.set(total);
        if total > guard.header_end.get() && guard.stop.get().is_none() {
            *guard.damage.borrow_mut() = tr!("an item header is too large").into();
            guard.stop.set(Some(Stop::Damaged));
            return Err(io::Error::other(tr!("an item header is too large")));
        }
        if total > guard.limit {
            guard.stop.set(Some(Stop::TooBig));
            return Err(io::Error::other(tr!("the archive unpacks to too much")));
        }
        Ok(n)
    }
}

pub(crate) type Step<'a> = &'a dyn Fn(u64) -> bool;

pub(crate) struct Stoppable<'a, R> {
    inner: R,
    step: Step<'a>,
}

impl<'a, R> Stoppable<'a, R> {
    pub(crate) fn new(inner: R, step: Step<'a>) -> Self {
        Self { inner, step }
    }
}

impl<R: Read> Read for Stoppable<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if !(self.step)(n as u64) {
            return Err(io::Error::other(Cancelled));
        }
        Ok(n)
    }
}

impl<R: Seek> Seek for Stoppable<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

pub(crate) struct Exact<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Exact<R> {
    pub(crate) fn new(inner: R, size: u64) -> Self {
        Self { inner, left: size }
    }
}

impl<R: Read> Read for Exact<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 && self.left > 0 && !buf.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                tr!("the archive ends inside this item"),
            ));
        }
        self.left = self.left.saturating_sub(n as u64);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_follows_the_archive_size_between_a_floor_and_a_cap() {
        let never = || false;
        assert_eq!(Guard::new(1, &never).limit, RATIO_FLOOR);
        assert_eq!(Guard::new(1 << 20, &never).limit, 1000 << 20);
        assert_eq!(Guard::new(200 << 20, &never).limit, MAX_TOTAL_EXTRACT_BYTES);
        assert_eq!(Guard::new(1 << 30, &never).limit, 20 << 30);
        assert_eq!(Guard::new(u64::MAX, &never).limit, u64::MAX);
    }

    #[test]
    fn a_large_archive_may_hold_more_items() {
        let never = || false;
        let most = |len| Guard::new(len, &never).most_entries;
        assert_eq!(most(1 << 20), MAX_EXTRACT_ENTRIES);
        assert_eq!(most(25_600_000), 100_000);
        assert_eq!(most(u64::MAX), 1_000_000);
        assert!(Guard::new(25_600_000, &never).expect(100_000).is_ok());
        assert!(Guard::new(25_600_000, &never).expect(100_001).is_err());
    }

    #[test]
    fn a_reader_tells_what_it_read_and_ends_when_it_is_told() {
        let told = Cell::new(0);
        let step = |bytes| {
            told.set(told.get() + bytes);
            told.get() < 5
        };
        let mut reader = Stoppable::new(io::Cursor::new(b"abcdef"), &step);
        assert_eq!(reader.read(&mut [0; 3]).unwrap(), 3);
        reader.seek(SeekFrom::Start(0)).unwrap();
        let error = reader.read(&mut [0; 3]).unwrap_err();
        assert!(error.get_ref().is_some_and(|inner| inner.is::<Cancelled>()));
        assert_eq!(told.get(), 6);
    }

    #[test]
    fn reading_past_the_limit_stops_with_a_plain_reason() {
        let never = || false;
        let guard = Guard::new(0, &never);
        let mut sink = Vec::new();
        let err = io::copy(&mut guard.read(io::repeat(0)), &mut sink).unwrap_err();
        assert!(err.to_string().contains("too much"), "{err}");
        let err = guard.check().unwrap_err().to_string();
        assert_eq!(
            err,
            "Stopped: the archive unpacks to more than 256.0 MB, too much for its size"
        );
    }

    #[test]
    fn a_cancel_stops_the_next_read_and_the_next_check() {
        let yes = || true;
        let guard = Guard::new(0, &yes);
        let err = guard.read(&b"abc"[..]).read(&mut [0; 3]).unwrap_err();
        assert_eq!(err.to_string(), "Cancelled");
        assert!(guard.check().unwrap_err().is::<Cancelled>());
    }

    #[test]
    fn a_read_error_inside_a_stream_marks_the_archive_damaged() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("bad block"))
            }
        }
        let never = || false;
        let guard = Guard::new(0, &never);
        assert!(guard.read(Broken).read(&mut [0; 4]).is_err());
        guard.check().unwrap();
        assert!(guard.stream(Broken).read(&mut [0; 4]).is_err());
        let err = guard.check().unwrap_err().to_string();
        assert_eq!(err, "Stopped: the archive is damaged (bad block)");
    }

    #[test]
    fn too_many_entries_stop_the_extraction() {
        let never = || false;
        let guard = Guard::new(0, &never);
        for _ in 0..MAX_EXTRACT_ENTRIES {
            guard.entry().unwrap();
        }
        let err = guard.entry().unwrap_err().to_string();
        assert_eq!(err, "Stopped: the archive holds more than 50,000 items");
    }
}
