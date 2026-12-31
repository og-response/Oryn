use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, bail};
use oryn_core::helper::{AudioOutput, AudioPlayer, Playing};
use oryn_core::media::frames::VideoFrames;
use oryn_core::media::{MediaInfo, MediaProbe};
use oryn_core::office::{OfficeDoc, OfficeReader};
use oryn_core::pdf::{PageImage, PageSize, PdfDocument, PdfEngine};
use oryn_core::thumbs::Pixels;

use super::Reader;

pub type Log = Arc<Mutex<Vec<String>>>;

pub const DAMAGED: &str = "it is damaged";

pub fn reader() -> Reader {
    Reader {
        pdf: Box::new(Pdf(Log::default())),
        office: Box::new(Office(None)),
        media: Box::new(Probe(None)),
        sound: Box::new(Output(Log::default())),
        frames: Box::new(Frames(None)),
    }
}

pub struct Pdf(pub Log);

struct PdfPages(Log);

impl PdfEngine for Pdf {
    fn open(&self, path: &Path) -> Result<Box<dyn PdfDocument>> {
        if path.ends_with("broken.pdf") {
            bail!(DAMAGED);
        }
        Ok(Box::new(PdfPages(self.0.clone())))
    }
}

impl PdfDocument for PdfPages {
    fn pages(&self) -> &[PageSize] {
        &[PageSize {
            width: 20.,
            height: 10.,
        }]
    }

    fn render(&self, index: usize, width: u32) -> Result<PageImage> {
        if index > 0 {
            bail!(DAMAGED);
        }
        Ok(PageImage {
            width,
            height: 1,
            rgba: vec![255; width as usize * 4],
        })
    }

    fn close(&self) {
        self.0.lock().unwrap().push("close".into());
    }
}

pub struct Office(pub Option<fn() -> OfficeDoc>);

impl OfficeReader for Office {
    fn extensions(&self) -> &'static [&'static str] {
        &[]
    }

    fn read(&self, _: &Path) -> Result<OfficeDoc> {
        self.0.map_or_else(|| bail!(DAMAGED), |make| Ok(make()))
    }
}

pub struct Probe(pub Option<MediaInfo>);

impl MediaProbe for Probe {
    fn accepts(&self, _: &str) -> bool {
        true
    }

    fn probe(&self, _: &Path) -> Result<MediaInfo> {
        self.0.clone().map_or_else(|| bail!(DAMAGED), Ok)
    }
}

pub struct Output(pub Log);

struct Speaker(Log, PathBuf);

impl AudioOutput for Output {
    fn player(&self, file: &Path) -> Box<dyn AudioPlayer> {
        Box::new(Speaker(self.0.clone(), file.into()))
    }
}

impl Speaker {
    fn note(&self, words: String) {
        self.0.lock().unwrap().push(words);
    }
}

impl AudioPlayer for Speaker {
    fn play(&self) {
        self.note(format!("play {}", self.1.display()));
    }

    fn pause(&self) {
        self.note("pause".into());
    }

    fn seek(&self, to: Duration) {
        self.note(format!("seek {to:?}"));
    }

    fn playing(&self) -> Playing {
        Playing {
            on: true,
            at: Duration::from_secs(3),
            trouble: Some("no speakers".into()),
        }
    }
}

pub struct Frames(pub Option<(u32, u32)>);

impl VideoFrames for Frames {
    fn frame(&self, _: &Path, _: u32) -> Option<Pixels> {
        let (width, height) = self.0?;
        let rgba = vec![9; (width * height * 4) as usize];
        Some(Pixels {
            width,
            height,
            rgba,
        })
    }
}
