use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use oryn_words::tr;
use parking_lot::Mutex;

use super::server::{refuse, Asked};
use super::wire::{self, number, DONE};
use super::{Helper, Helpers, Job, Trouble};
use crate::pdf::{PageImage, PageSize, PdfDocument, PdfEngine};

const TO_OPEN: Duration = Duration::from_secs(20);
const TO_DRAW: Duration = Duration::from_secs(20);

pub fn serve(
    engine: &dyn PdfEngine,
    file: &Path,
    asked: &Asked,
    out: &mut dyn Write,
) -> io::Result<()> {
    let document = match engine.open(file) {
        Ok(document) => document,
        Err(why) => return refuse(out, &why),
    };
    let sides = document.pages().iter().flat_map(|p| [p.width, p.height]);
    let sizes: Vec<u8> = sides.flat_map(f32::to_le_bytes).collect();
    wire::write(out, DONE, &[&sizes])?;
    while let Ok(asked) = asked.recv() {
        let (page, width) = (number(&asked, 0), number(&asked, 4));
        let (page, width) = (page.unwrap_or(u32::MAX), width.unwrap_or(1));
        match document.render(page as usize, width) {
            Ok(image) => {
                let size = [image.width, image.height].map(u32::to_le_bytes);
                wire::write(out, DONE, &[&size[0], &size[1], &image.rgba])?;
            }
            Err(why) => refuse(out, &why)?,
        }
    }
    Ok(())
}

impl PdfEngine for Helpers {
    fn open(&self, file: &Path) -> Result<Box<dyn PdfDocument>> {
        let (helper, sizes) = open(self, file)?;
        Ok(Box::new(Document {
            helpers: self.clone(),
            file: file.into(),
            sizes,
            helper: Mutex::new(Some(Arc::new(helper))),
            turn: Mutex::new(()),
            closed: AtomicBool::new(false),
        }))
    }
}

fn open(helpers: &Helpers, file: &Path) -> Result<(Helper, Vec<PageSize>)> {
    let helper = helpers.start(Job::Pdf, file)?;
    let sizes = helper.wait(Some(TO_OPEN))?;
    let (sides, _) = sizes.as_chunks::<4>();
    let (pairs, _) = sides.as_chunks::<2>();
    let sizes = pairs.iter().map(|&[width, height]| PageSize {
        width: f32::from_le_bytes(width),
        height: f32::from_le_bytes(height),
    });
    Ok((helper, sizes.collect()))
}

struct Document {
    helpers: Helpers,
    file: PathBuf,
    sizes: Vec<PageSize>,
    helper: Mutex<Option<Arc<Helper>>>,
    turn: Mutex<()>,
    closed: AtomicBool,
}

impl Document {
    fn helper(&self) -> Result<Arc<Helper>> {
        if let Some(helper) = &*self.helper.lock() {
            return Ok(helper.clone());
        }
        let helper = Arc::new(open(&self.helpers, &self.file)?.0);
        let mut place = self.helper.lock();
        if self.closed.load(Ordering::SeqCst) {
            return Err(anyhow!(tr!("This file is closed")));
        }
        *place = Some(helper.clone());
        Ok(helper)
    }
}

impl PdfDocument for Document {
    fn pages(&self) -> &[PageSize] {
        &self.sizes
    }

    fn render(&self, index: usize, width: u32) -> Result<PageImage> {
        let _turn = self.turn.lock();
        let helper = self.helper()?;
        let page = u32::try_from(index)?.to_le_bytes();
        helper.ask(&[&page, &width.to_le_bytes()]);
        let answer = helper.wait(Some(TO_DRAW));
        if matches!(answer, Err(Trouble::Gone(_))) {
            self.helper.lock().take();
        }
        image(answer?).context(tr!("This page cannot be shown"))
    }

    fn close(&self) {
        let helper = self.helper.lock();
        self.closed.store(true, Ordering::SeqCst);
        if let Some(helper) = &*helper {
            helper.stop();
        }
    }
}

fn image(mut bytes: Vec<u8>) -> Option<PageImage> {
    let (width, height) = (number(&bytes, 0)?, number(&bytes, 4)?);
    bytes.drain(..8);
    let whole = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    (bytes.len() == whole).then_some(PageImage {
        width,
        height,
        rgba: bytes,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;
    use crate::pdf::tests::sample_pdf;
    use crate::pdf::HayroEngine;

    #[test]
    fn it_tells_the_sizes_and_draws_the_pages_that_are_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.pdf");
        std::fs::write(&file, sample_pdf(&[(200, 100)])).unwrap();
        let (ask, asked) = channel();
        for page in [0_u32, 7] {
            ask.send([page.to_le_bytes(), 50_u32.to_le_bytes()].concat())
                .unwrap();
        }
        ask.send(Vec::new()).unwrap();
        drop(ask);
        let mut out = Vec::new();
        serve(&HayroEngine, &file, &asked, &mut out).unwrap();
        let mut told = &out[..];
        let mut next = || wire::read(&mut told, 1 << 20).unwrap();
        let sizes = [200_f32, 100.].map(f32::to_le_bytes).concat();
        assert_eq!(next(), (DONE, sizes));
        let (kind, page) = next();
        assert_eq!((kind, page.len()), (DONE, 8 + 50 * 25 * 4));
        assert_eq!(image(page).map(|i| (i.width, i.height)), Some((50, 25)));
        assert_eq!(next().0, wire::REFUSED);
        assert_eq!(next().0, wire::REFUSED);
    }

    #[test]
    fn pixels_that_do_not_fit_their_size_are_no_image() {
        assert!(image(vec![1, 0, 0, 0, 1, 0, 0, 0, 9]).is_none());
        assert!(image(vec![255; 8]).is_none());
        assert!(image(vec![1]).is_none());
    }
}
