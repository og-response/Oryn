use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use anyhow::Result;
use serde::Serialize;

use super::wire::{self, DONE, MOST_ASKED, REFUSED};
use super::{pdf, sound, Job};
use crate::media::{MediaProbe, ProbeRouter};
use crate::office::read_office;
use crate::pdf::HayroEngine;
use crate::plain_error::plain_error;

const STACK: usize = 64 << 20;

pub type Asked = Receiver<Vec<u8>>;

struct Over(Sender<()>);

impl Drop for Over {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

pub fn run<O: Write + Send + 'static>(
    mut input: impl Read + Send + 'static,
    mut out: O,
    work: impl FnOnce(&Asked, &mut O) -> io::Result<()> + Send + 'static,
) {
    let (over, ended) = channel();
    let (ask, asked) = channel();
    let (left, done) = (Over(over.clone()), Over(over));
    thread::spawn(move || {
        let _left = left;
        while let Ok((_, words)) = wire::read(&mut input, MOST_ASKED) {
            if ask.send(words).is_err() {
                break;
            }
        }
    });
    let worker = thread::Builder::new().stack_size(STACK);
    let worker = worker.spawn(move || {
        let _done = done;
        let _ = work(&asked, &mut out);
    });
    if worker.is_ok() {
        let _ = ended.recv();
    }
}

pub fn work(job: Job, file: &Path, asked: &Asked, out: &mut dyn Write) -> io::Result<()> {
    match job {
        Job::Pdf => pdf::serve(&HayroEngine, file, asked, out),
        Job::Office => answer(out, read_office(file)),
        Job::Media => answer(out, ProbeRouter::default().probe(file)),
        Job::Sound => sound::serve(&sound::Speakers, file, asked, out),
    }
}

fn answer(out: &mut dyn Write, found: Result<impl Serialize>) -> io::Result<()> {
    match found.and_then(|found| Ok(serde_json::to_vec(&found)?)) {
        Ok(bytes) => wire::write(out, DONE, &[&bytes]),
        Err(why) => refuse(out, &why),
    }
}

pub fn refuse(out: &mut dyn Write, why: &anyhow::Error) -> io::Result<()> {
    let words = plain_error(&why.to_string());
    wire::write(out, REFUSED, &[words.as_bytes()])
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    struct Open(Receiver<()>);

    impl Read for Open {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            let _ = self.0.recv();
            Ok(0)
        }
    }

    #[test]
    fn it_ends_with_the_work_also_when_that_panics() {
        for panics in [false, true] {
            let (_keep, input) = channel();
            run(Open(input), Vec::new(), move |_, _| {
                assert!(!panics, "as it should");
                Ok(())
            });
        }
    }

    #[test]
    fn it_ends_when_nobody_is_there_to_ask() {
        let mut input = Vec::new();
        wire::write(&mut input, 0, &[b"one"]).unwrap();
        let (heard, hears) = channel();
        run(io::Cursor::new(input), Vec::new(), move |asked, _| {
            let _ = heard.send(asked.recv());
            thread::sleep(Duration::from_secs(60));
            Ok(())
        });
        assert_eq!(hears.recv().unwrap(), Ok(b"one".to_vec()));
    }

    #[test]
    fn what_is_found_and_what_is_wrong_is_told() {
        let (_ask, asked) = channel();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.rtf");
        let told = |job| {
            let mut out = Vec::new();
            work(job, &file, &asked, &mut out).unwrap();
            wire::read(&mut &out[..], 1000).unwrap()
        };
        std::fs::write(&file, r"{\rtf1 Hello}").unwrap();
        let (kind, bytes) = told(Job::Office);
        assert_eq!(kind, DONE);
        assert!(String::from_utf8(bytes).unwrap().contains("Hello"));
        for job in [Job::Media, Job::Pdf, Job::Sound] {
            let (kind, why) = told(job);
            assert_eq!(kind, REFUSED, "{job:?}");
            assert!(!why.is_empty());
        }
    }
}
