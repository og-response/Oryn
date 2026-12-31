use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use organza::Image;

pub trait KeepPictures: Send + Sync {
    fn find(&self, file: &Path, size: (u32, u32)) -> Result<Image, Keep>;
}

pub type Keep = Box<dyn FnOnce(&Image, Duration)>;

const FEWEST: usize = 2;
const MOST: usize = 4;
const LARGE_PIXELS: u64 = 4_000_000;
const LARGE_BYTES: u64 = 1_000_000;

static LARGE: Room = Room::new(2);

pub(super) fn at_once() -> usize {
    let cores = thread::available_parallelism().map_or(FEWEST, usize::from);
    for_cores(cores)
}

fn for_cores(cores: usize) -> usize {
    (cores - 1).clamp(FEWEST, MOST)
}

struct Room {
    left: Mutex<usize>,
    freed: Condvar,
}

impl Room {
    const fn new(places: usize) -> Room {
        Room {
            left: Mutex::new(places),
            freed: Condvar::new(),
        }
    }

    fn enter(&self) -> Place<'_> {
        let left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        let left = self.freed.wait_while(left, |left| *left == 0);
        *left.unwrap_or_else(PoisonError::into_inner) -= 1;
        Place(self)
    }
}

struct Place<'a>(&'a Room);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.left.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}

fn is_large(file: &Path) -> io::Result<bool> {
    let mut start = Vec::new();
    let file = File::open(file)?;
    (&file).take(24).read_to_end(&mut start)?;
    if start.starts_with(&[0xff, 0xd8]) {
        return Ok(false);
    }
    if start.starts_with(b"\x89PNG")
        && let Some((_, &[a, b, c, d, e, f, g, h])) = start.split_last_chunk::<8>()
    {
        let (width, height) = ([a, b, c, d], [e, f, g, h]);
        let [width, height] = [width, height].map(|side| u64::from(u32::from_be_bytes(side)));
        return Ok(width * height > LARGE_PIXELS);
    }
    if let Some(&[a, b, c, d]) = start.get(6..10).and_then(|sides| sides.first_chunk())
        && start.starts_with(b"GIF")
    {
        let [width, height] = [[a, b], [c, d]].map(|side| u64::from(u16::from_le_bytes(side)));
        return Ok(width * height > LARGE_PIXELS);
    }
    Ok(!start.starts_with(b"BM") || file.metadata()?.len() > LARGE_BYTES)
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
    let place = is_large(file).unwrap_or(false).then(|| LARGE.enter());
    let start = Instant::now();
    let image = organza_desktop::load_image_covering(file, size.0, size.1).ok();
    let took = start.elapsed();
    drop(place);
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
    fn a_few_pictures_are_made_at_once_and_a_core_is_left() {
        assert!((FEWEST..=MOST).contains(&at_once()));
        assert_eq!([1, 2, 4, 5, 64].map(for_cores), [2, 2, 3, 4, 4]);
    }

    #[test]
    fn only_what_is_decoded_whole_can_be_large() {
        let path = std::env::temp_dir().join(format!("oryn-large-{}", std::process::id()));
        let is_large_as = |start: &[u8], len: u64| {
            std::fs::write(&path, start).unwrap();
            let file = File::options().write(true).open(&path).unwrap();
            file.set_len(len).unwrap();
            is_large(&path).unwrap()
        };
        let png = |width: u32, height: u32| {
            let start = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".iter().copied();
            let sides = [width, height].map(u32::to_be_bytes);
            start.chain(sides.concat()).collect::<Vec<u8>>()
        };
        assert!(!is_large_as(&[0xff, 0xd8], LARGE_BYTES * 2));
        assert!(is_large_as(&png(3000, 2000), 100));
        assert!(!is_large_as(&png(300, 200), LARGE_BYTES * 2));
        assert!(is_large_as(&png(u32::MAX, u32::MAX), 100));
        assert!(is_large_as(b"BM", LARGE_BYTES * 2));
        assert!(!is_large_as(b"BM", 100));
        assert!(is_large_as(b"GIF89a\xb8\x0b\xd0\x07", 100));
        assert!(!is_large_as(b"GIF89a\x10\0\x10\0", LARGE_BYTES * 2));
        assert!(is_large_as(b"RIFF....WEBP", 100));
        std::fs::remove_file(&path).unwrap();
        assert!(is_large(&path).is_err());
    }

    #[test]
    fn no_more_than_fit_are_in_a_room() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (room, inside, most) = (Room::new(2), AtomicUsize::new(0), AtomicUsize::new(0));
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let _place = room.enter();
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(1));
                    inside.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        assert!(most.into_inner() <= 2);
        assert_eq!(room.left.into_inner().unwrap(), 2);
    }
}
