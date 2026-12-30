use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use organza::Image;

pub trait KeepPictures: Send + Sync {
    fn find(&self, file: &Path, size: (u32, u32)) -> Result<Image, Keep>;
}

pub type Keep = Box<dyn FnOnce(&Image, Duration)>;

const FEWEST: usize = 2;
const MOST: usize = 4;

pub(super) fn at_once() -> usize {
    let cores = thread::available_parallelism().map_or(FEWEST, usize::from);
    cores.clamp(FEWEST, MOST)
}

pub(super) fn bring(
    kept: Option<Arc<dyn KeepPictures>>,
    file: &Path,
    size: (u32, u32),
    show: impl FnOnce(Option<Image>),
) {
    let keep = match kept.map(|kept| kept.find(file, size)) {
        Some(Ok(image)) => return show(Some(image)),
        Some(Err(keep)) => Some(keep),
        None => None,
    };
    let start = Instant::now();
    let image = organza_desktop::load_image_covering(file, size.0, size.1).ok();
    let took = start.elapsed();
    show(image.clone());
    if let (Some(keep), Some(image)) = (keep, image) {
        keep(&image, took);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;

    type Asked = (PathBuf, (u32, u32));

    #[derive(Default)]
    struct Shelf {
        image: Option<Image>,
        asked: Mutex<Vec<Asked>>,
        kept: Arc<Mutex<Vec<Image>>>,
    }

    impl KeepPictures for Shelf {
        fn find(&self, file: &Path, size: (u32, u32)) -> Result<Image, Keep> {
            self.asked.lock().unwrap().push((file.into(), size));
            let kept = self.kept.clone();
            self.image.clone().ok_or_else(|| -> Keep {
                Box::new(move |image, _| kept.lock().unwrap().push(image.clone()))
            })
        }
    }

    fn image() -> Image {
        Image {
            width: 1,
            height: 1,
            pixels: [1, 2, 3, 255].into(),
        }
    }

    fn shown(shelf: &Arc<Shelf>, file: &Path) -> Option<Image> {
        let mut shown = None;
        bring(Some(shelf.clone()), file, (4, 3), |image| shown = image);
        shown
    }

    #[test]
    fn a_kept_picture_is_shown_without_the_file() {
        let shelf = Arc::new(Shelf {
            image: Some(image()),
            ..Shelf::default()
        });
        let file = Path::new("gone.png");
        assert_eq!(shown(&shelf, file).unwrap().pixels, image().pixels);
        assert_eq!(*shelf.asked.lock().unwrap(), [(file.into(), (4, 3))]);
        assert!(shelf.kept.lock().unwrap().is_empty());
    }

    #[test]
    fn a_picture_that_cannot_be_made_is_not_kept() {
        let shelf = Arc::new(Shelf::default());
        assert!(shown(&shelf, Path::new("gone.png")).is_none());
        assert!(shelf.kept.lock().unwrap().is_empty());
    }

    #[test]
    fn a_new_picture_is_shown_and_then_kept() {
        let name = format!("oryn-picture-{}.bmp", std::process::id());
        let file = std::env::temp_dir().join(name);
        let head = [58, 0, 54, 40, 1, 1, 0x0018_0001, 0, 0, 0, 0, 0, 0];
        let head = head.iter().flat_map(|n: &u32| n.to_le_bytes());
        let bitmap = b"BM".iter().copied().chain(head).chain([0, 0, 255, 0]);
        std::fs::write(&file, bitmap.collect::<Vec<u8>>()).unwrap();
        let shelf = Arc::new(Shelf::default());
        let shown = shown(&shelf, &file);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(shown.unwrap().pixels[..], [255, 0, 0, 255]);
        let kept = shelf.kept.lock().unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].pixels[..], [255, 0, 0, 255]);
    }

    #[test]
    fn a_few_pictures_are_made_at_once() {
        assert!((FEWEST..=MOST).contains(&at_once()));
    }
}
