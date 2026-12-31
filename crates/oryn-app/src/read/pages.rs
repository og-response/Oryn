use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use oryn_core::pdf::{PdfDocument, PdfEngine};
use oryn_ui::host::Image;
use oryn_ui::{Contents, Pages};

struct Document {
    document: Box<dyn PdfDocument>,
    sizes: Vec<(f32, f32)>,
}

pub fn pages(engine: &dyn PdfEngine, path: &Path) -> Result<Contents> {
    let document = engine.open(path)?;
    let pages = document.pages().iter();
    let sizes = pages.map(|page| (page.width, page.height)).collect();
    Ok(Contents::Pages(Arc::new(Document { document, sizes })))
}

impl Pages for Document {
    fn sizes(&self) -> &[(f32, f32)] {
        &self.sizes
    }

    fn draw(&self, page: usize, width: u32) -> Result<Image, String> {
        let drawn = self.document.render(page, width);
        let drawn = drawn.map_err(|why| why.to_string())?;
        Ok(Image {
            width: drawn.width,
            height: drawn.height,
            pixels: drawn.rgba.into(),
        })
    }

    fn close(&self) {
        self.document.close();
    }
}

#[cfg(test)]
mod tests {
    use super::super::shed::{DAMAGED, Log, Pdf};
    use super::*;

    #[test]
    fn a_pdf_gives_its_pages_and_draws_them() {
        let log = Log::default();
        let found = pages(&Pdf(log.clone()), Path::new("a.pdf")).unwrap();
        let Contents::Pages(pages) = found else {
            panic!("no pages");
        };
        assert_eq!(pages.sizes(), [(20., 10.)]);
        let image = pages.draw(0, 3).unwrap();
        assert_eq!((image.width, image.height, image.pixels.len()), (3, 1, 12));
        assert_eq!(pages.draw(1, 3).unwrap_err(), DAMAGED);
        pages.close();
        assert_eq!(*log.lock().unwrap(), ["close"]);
    }

    #[test]
    fn a_broken_pdf_says_why() {
        let found = pages(&Pdf(Log::default()), Path::new("broken.pdf"));
        assert_eq!(found.err().unwrap().to_string(), DAMAGED);
    }
}
