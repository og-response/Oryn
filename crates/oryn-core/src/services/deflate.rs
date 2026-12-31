use flate2::{Compress, Compression, Crc, FlushCompress};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

const BLOCK: usize = 1024 * 1024;
const MOST_THREADS: usize = 8;
const AHEAD: usize = 2;
const LAST_BLOCK: [u8; 2] = [3, 0];
const GZIP_HEADER: [u8; 10] = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];

struct Packed {
    data: Vec<u8>,
    crc: Crc,
}

struct Job {
    data: Vec<u8>,
    done: Sender<io::Result<Packed>>,
}

pub(crate) struct Blocks<W> {
    out: W,
    block: Vec<u8>,
    line: VecDeque<Receiver<io::Result<Packed>>>,
    most: usize,
    crc: Crc,
    size: u64,
    jobs: Option<Sender<Job>>,
    threads: Vec<JoinHandle<()>>,
}

impl<W: Write> Blocks<W> {
    pub(crate) fn new(out: W, level: u32) -> Blocks<W> {
        let count = thread::available_parallelism().map_or(1, |n| n.get().min(MOST_THREADS));
        let (jobs, next) = channel::<Job>();
        let next = Arc::new(Mutex::new(next));
        let threads = (0..count).map(|_| {
            let next = next.clone();
            thread::spawn(move || loop {
                let job = next.lock().unwrap_or_else(PoisonError::into_inner).recv();
                let Ok(Job { data, done }) = job else {
                    return;
                };
                let _ = done.send(pack(&data, level));
            })
        });
        Blocks {
            out,
            block: Vec::with_capacity(BLOCK),
            line: VecDeque::new(),
            most: count * AHEAD,
            crc: Crc::new(),
            size: 0,
            threads: threads.collect(),
            jobs: Some(jobs),
        }
    }

    pub(crate) fn finish(mut self) -> io::Result<(u64, u32)> {
        self.finish_blocks()?;
        Ok((self.size, self.crc.sum()))
    }

    fn finish_blocks(&mut self) -> io::Result<()> {
        if !self.block.is_empty() {
            self.send()?;
        }
        while !self.line.is_empty() {
            self.write_next()?;
        }
        Ok(())
    }

    fn send(&mut self) -> io::Result<()> {
        while self.line.len() >= self.most {
            self.write_next()?;
        }
        let data = std::mem::replace(&mut self.block, Vec::with_capacity(BLOCK));
        let (done, packed) = channel();
        if let Some(jobs) = &self.jobs {
            jobs.send(Job { data, done }).map_err(io::Error::other)?;
        }
        self.line.push_back(packed);
        Ok(())
    }

    fn write_next(&mut self) -> io::Result<()> {
        if let Some(packed) = self.line.pop_front() {
            let packed = packed.recv().map_err(io::Error::other)??;
            self.out.write_all(&packed.data)?;
            self.size += u64::from(packed.crc.amount());
            self.crc.combine(&packed.crc);
        }
        Ok(())
    }
}

impl<W: Write> Write for Blocks<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let count = data.len().min(BLOCK - self.block.len());
        self.block.extend_from_slice(&data[..count]);
        if self.block.len() == BLOCK {
            self.send()?;
        }
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<W> Drop for Blocks<W> {
    fn drop(&mut self) {
        self.line.clear();
        self.jobs = None;
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

pub(crate) struct Gzip<W: Write>(Blocks<W>);

impl<W: Write> Gzip<W> {
    pub(crate) fn new(mut out: W, level: u32) -> io::Result<Gzip<W>> {
        out.write_all(&GZIP_HEADER)?;
        Ok(Gzip(Blocks::new(out, level)))
    }

    pub(crate) fn finish(mut self) -> io::Result<()> {
        let blocks = &mut self.0;
        blocks.finish_blocks()?;
        blocks.out.write_all(&LAST_BLOCK)?;
        blocks.out.write_all(&blocks.crc.sum().to_le_bytes())?;
        blocks.out.write_all(&blocks.crc.amount().to_le_bytes())?;
        blocks.out.flush()
    }
}

impl<W: Write> Write for Gzip<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn pack(data: &[u8], level: u32) -> io::Result<Packed> {
    let mut crc = Crc::new();
    crc.update(data);
    let mut deflate = Compress::new(Compression::new(level), false);
    let mut packed = Vec::with_capacity(data.len() / 2 + 64);
    loop {
        let read = deflate.total_in() as usize;
        deflate
            .compress_vec(&data[read..], &mut packed, FlushCompress::Sync)
            .map_err(io::Error::other)?;
        if deflate.total_in() as usize == data.len() && packed.len() < packed.capacity() {
            return Ok(Packed { data: packed, crc });
        }
        packed.reserve(data.len() / 4 + 64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn sample(size: usize) -> Vec<u8> {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        (0..size)
            .map(|n| {
                if n / 5000 % 2 == 0 {
                    next()
                } else {
                    n as u8 / 9
                }
            })
            .collect()
    }

    #[test]
    fn any_size_comes_back_from_gzip() {
        for size in [0, 1, BLOCK - 1, BLOCK, BLOCK + 1, BLOCK * 20 + 77] {
            let data = sample(size);
            let mut out = Vec::new();
            let mut gzip = Gzip::new(&mut out, 6).unwrap();
            gzip.write_all(&data).unwrap();
            gzip.flush().unwrap();
            gzip.finish().unwrap();
            let mut back = Vec::new();
            let read = flate2::read::GzDecoder::new(&out[..]).read_to_end(&mut back);
            read.unwrap();
            assert!(back == data, "{size}");
        }
    }

    #[test]
    fn blocks_tell_the_size_and_the_checksum_of_what_went_in() {
        let data = sample(BLOCK * 3 + 5);
        let mut whole = Crc::new();
        whole.update(&data);
        let mut blocks = Blocks::new(io::sink(), 1);
        blocks.write_all(&data).unwrap();
        let told = blocks.finish().unwrap();
        assert_eq!(told, (data.len() as u64, whole.sum()));
    }

    #[test]
    fn a_full_disk_is_told() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut blocks = Blocks::new(Full, 1);
        let error = blocks.write_all(&sample(BLOCK * 40)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    }
}
