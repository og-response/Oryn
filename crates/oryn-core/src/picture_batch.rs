use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufWriter, Cursor, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageError, ImageFormat, ImageReader, Limits,
};
use parking_lot::{Condvar, Mutex};

pub const LONGEST_SIDE: u32 = 32_768;
const MOST_PIXEL_BYTES: u64 = 512 * 1024 * 1024;
const MOST_WORKERS: usize = 8;
const MEMORY: u64 = 2 * 1024 * 1024 * 1024;
const WORKING_COPIES: u64 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    WebP,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub fit: Option<(u32, u32)>,
    pub quality: u8,
    pub strip: bool,
}

#[derive(Debug)]
pub enum Failure {
    Stopped,
    TooLarge,
    Unreadable(ImageError),
    Unwritten(ImageError),
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Failure {
        Failure::Io(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub from: PathBuf,
    pub to: PathBuf,
    pub format: Format,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Png {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub fn read_as_png(from: &Path) -> Result<Png, Failure> {
    let facts = fs::metadata(from)?;
    if !facts.is_file() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    if facts.len() > MOST_PIXEL_BYTES {
        return Err(Failure::TooLarge);
    }
    as_png(fs::read(from)?)
}

pub fn as_png(picture: Vec<u8>) -> Result<Png, Failure> {
    let reader = ImageReader::new(Cursor::new(&picture)).with_guessed_format()?;
    if reader.format() == Some(ImageFormat::Png) {
        let (width, height) = reader.into_dimensions().map_err(unreadable)?;
        return Ok(Png {
            bytes: picture,
            width,
            height,
        });
    }
    let budget = Budget::new(MEMORY);
    let decoded = decode(reader, true, &budget)?;
    drop(picture);
    let pixels = &decoded.pixels;
    let mut bytes = Vec::new();
    encode(&mut bytes, pixels, Format::Png, 100, decoded.icc, None)?;
    Ok(Png {
        width: pixels.width(),
        height: pixels.height(),
        bytes,
    })
}

pub fn run(
    orders: &[Order],
    options: Options,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(usize, Result<(), Failure>),
) {
    let next = AtomicUsize::new(0);
    let budget = Budget::new(MEMORY);
    let hands = thread::available_parallelism().map_or(1, |n| n.get());
    let hands = hands.min(MOST_WORKERS).min(orders.len());
    let (done, told) = channel();
    thread::scope(|scope| {
        for _ in 0..hands {
            let (done, next, budget) = (done.clone(), &next, &budget);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(order) = orders.get(index) else {
                        break;
                    };
                    let made = remake(order, options, budget, stop);
                    if done.send((index, made)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(done);
        for (index, made) in told {
            tell(index, made);
        }
    });
}

fn remake(
    order: &Order,
    options: Options,
    budget: &Budget,
    stop: &AtomicBool,
) -> Result<(), Failure> {
    let goes_on = || match stop.load(Ordering::Relaxed) {
        true => Err(Failure::Stopped),
        false => Ok(()),
    };
    let picture = decode(open(&order.from)?, options.strip, budget)?;
    goes_on()?;
    let pixels = fitted(picture.pixels, options.fit);
    goes_on()?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&order.to)?;
    let written = encode(
        file,
        &pixels,
        order.format,
        options.quality,
        picture.icc,
        picture.exif,
    );
    written.inspect_err(|_| {
        let _ = fs::remove_file(&order.to);
    })
}

struct Budget {
    left: Mutex<u64>,
    freed: Condvar,
    total: u64,
}

struct Lease<'a> {
    budget: &'a Budget,
    bytes: u64,
}

impl Budget {
    fn new(total: u64) -> Self {
        Budget {
            left: Mutex::new(total),
            freed: Condvar::new(),
            total,
        }
    }

    fn lease(&self, want: u64) -> Lease<'_> {
        let bytes = want.min(self.total);
        let mut left = self.left.lock();
        while *left < bytes {
            self.freed.wait(&mut left);
        }
        *left -= bytes;
        Lease {
            budget: self,
            bytes,
        }
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        *self.budget.left.lock() += self.bytes;
        self.budget.freed.notify_all();
    }
}

struct Decoded<'a> {
    _lease: Lease<'a>,
    pixels: DynamicImage,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits.max_alloc = Some(MOST_PIXEL_BYTES);
    limits
}

fn open(from: &Path) -> io::Result<ImageReader<io::BufReader<File>>> {
    if !fs::metadata(from)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    ImageReader::open(from)?.with_guessed_format()
}

fn decode<R: BufRead + Seek>(
    mut reader: ImageReader<R>,
    strip: bool,
    budget: &Budget,
) -> Result<Decoded<'_>, Failure> {
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    if decoder.total_bytes() > MOST_PIXEL_BYTES {
        return Err(Failure::TooLarge);
    }
    let lease = budget.lease(decoder.total_bytes() * WORKING_COPIES);
    let icc = decoder.icc_profile().ok().flatten();
    let mut exif = decoder.exif_metadata().ok().flatten();
    let orientation = exif
        .as_mut()
        .and_then(|chunk| Orientation::remove_from_exif_chunk(chunk))
        .unwrap_or(Orientation::NoTransforms);
    let mut pixels = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    pixels.apply_orientation(orientation);
    Ok(Decoded {
        _lease: lease,
        pixels,
        icc,
        exif: exif.filter(|_| !strip),
    })
}

fn unreadable(error: ImageError) -> Failure {
    match error {
        ImageError::Limits(_) => Failure::TooLarge,
        ImageError::IoError(error) if error.kind() != io::ErrorKind::UnexpectedEof => {
            Failure::Io(error)
        }
        error => Failure::Unreadable(error),
    }
}

fn fitted(pixels: DynamicImage, fit: Option<(u32, u32)>) -> DynamicImage {
    match fit {
        Some((w, h)) if pixels.width() > w || pixels.height() > h => {
            let near = (w.saturating_mul(2), h.saturating_mul(2));
            let pixels = if pixels.width() > near.0 || pixels.height() > near.1 {
                pixels.thumbnail(near.0, near.1)
            } else {
                pixels
            };
            pixels.resize(w, h, FilterType::Lanczos3)
        }
        _ => pixels,
    }
}

fn encode(
    out: impl Write,
    pixels: &DynamicImage,
    format: Format,
    quality: u8,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
) -> Result<(), Failure> {
    let mut out = BufWriter::new(out);
    let written = match format {
        Format::Png => with_metadata(PngEncoder::new(&mut out), pixels, icc, exif),
        Format::Jpeg => with_metadata(
            JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100)),
            &on_white(pixels),
            icc,
            exif,
        ),
        Format::WebP => with_metadata(
            WebPEncoder::new_lossless(&mut out),
            &in_bytes(pixels),
            icc,
            exif,
        ),
    };
    written.map_err(|error| match error {
        ImageError::IoError(error) => Failure::Io(error),
        error => Failure::Unwritten(error),
    })?;
    out.into_inner().map_err(|error| error.into_error())?;
    Ok(())
}

fn with_metadata(
    mut encoder: impl ImageEncoder,
    pixels: &DynamicImage,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
) -> image::ImageResult<()> {
    if let Some(icc) = icc {
        encoder
            .set_icc_profile(icc)
            .map_err(ImageError::Unsupported)?;
    }
    if let Some(exif) = exif {
        encoder
            .set_exif_metadata(exif)
            .map_err(ImageError::Unsupported)?;
    }
    pixels.write_with_encoder(encoder)
}

fn in_bytes(pixels: &DynamicImage) -> Cow<'_, DynamicImage> {
    use DynamicImage::{ImageLuma8, ImageLumaA8, ImageRgb8, ImageRgba8};
    match pixels {
        ImageLuma8(_) | ImageLumaA8(_) | ImageRgb8(_) | ImageRgba8(_) => Cow::Borrowed(pixels),
        _ if pixels.color().has_alpha() => Cow::Owned(pixels.to_rgba8().into()),
        _ => Cow::Owned(pixels.to_rgb8().into()),
    }
}

fn on_white(pixels: &DynamicImage) -> Cow<'_, DynamicImage> {
    if !pixels.color().has_alpha() {
        return in_bytes(pixels);
    }
    let mut rgb = image::RgbImage::new(pixels.width(), pixels.height());
    for (out, px) in rgb.pixels_mut().zip(pixels.to_rgba8().pixels()) {
        let alpha = u16::from(px[3]);
        for c in 0..3 {
            out[c] = ((u16::from(px[c]) * alpha + 255 * (255 - alpha)) / 255) as u8;
        }
    }
    Cow::Owned(rgb.into())
}

#[cfg(any(test, feature = "test-support"))]
pub mod samples {
    use std::io::Cursor;

    use image::codecs::jpeg::JpegEncoder;
    use image::{ImageEncoder, ImageReader, Rgb, RgbImage};

    const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta><rdf:Description exif:GPSLatitude=\"52,31.5N\"/></x:xmpmeta>";

    fn exif(orientation: u16) -> Vec<u8> {
        let mut t = b"II*\0\x08\0\0\0".to_vec();
        let entry = |t: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: [u8; 4]| {
            t.extend(tag.to_le_bytes());
            t.extend(kind.to_le_bytes());
            t.extend(count.to_le_bytes());
            t.extend(value);
        };
        t.extend(3u16.to_le_bytes());
        entry(&mut t, 0x010f, 2, 4, *b"Cam\0");
        let o = orientation.to_le_bytes();
        entry(&mut t, 0x0112, 3, 1, [o[0], o[1], 0, 0]);
        entry(&mut t, 0x8825, 4, 1, 50u32.to_le_bytes());
        t.extend(0u32.to_le_bytes());
        t.extend(1u16.to_le_bytes());
        entry(&mut t, 0x0001, 2, 2, *b"N\0\0\0");
        t.extend(0u32.to_le_bytes());
        t
    }

    pub fn photo(width: u32, height: u32, orientation: u16) -> Vec<u8> {
        let pixels = RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                Rgb([250, 20, 20])
            } else {
                Rgb([20, 20, 250])
            }
        });
        let mut out = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut out, 90);
        encoder.set_exif_metadata(exif(orientation)).unwrap();
        encoder.set_icc_profile(b"color".to_vec()).unwrap();
        encoder
            .write_image(&pixels, width, height, image::ExtendedColorType::Rgb8)
            .unwrap();
        let mut segment = vec![0xff, 0xe1];
        segment.extend(((XMP.len() + 2) as u16).to_be_bytes());
        segment.extend(XMP);
        out.splice(2..2, segment);
        out
    }

    pub fn has_location_or_camera(bytes: &[u8]) -> bool {
        let found = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        found(b"Exif\0\0") || found(b"eXIf") || found(b"EXIF") || found(b"GPS") || found(b"Cam\0")
    }

    pub fn exif_of(bytes: &[u8]) -> Option<Vec<u8>> {
        let reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .unwrap();
        let mut decoder = reader.into_decoder().unwrap();
        image::ImageDecoder::exif_metadata(&mut decoder).unwrap()
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for b in bytes {
            crc ^= u32::from(*b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }

    pub fn bomb(width: u32, height: u32) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8], data: &[u8]| {
            out.extend((data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend(data);
            out.extend(&body);
            out.extend(crc32(&body).to_be_bytes());
        };
        let mut header = width.to_be_bytes().to_vec();
        header.extend(height.to_be_bytes());
        header.extend([8, 6, 0, 0, 0]);
        chunk(b"IHDR", &header);
        chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
        chunk(b"IEND", &[]);
        out
    }
}

#[cfg(test)]
mod tests {
    use image::ImageFormat;

    use super::samples::{bomb, exif_of, has_location_or_camera, photo};
    use super::*;

    const ALL: [(Format, ImageFormat); 3] = [
        (Format::Png, ImageFormat::Png),
        (Format::Jpeg, ImageFormat::Jpeg),
        (Format::WebP, ImageFormat::WebP),
    ];
    const AS_IT_IS: Options = Options {
        fit: None,
        quality: 85,
        strip: true,
    };
    static GO: AtomicBool = AtomicBool::new(false);

    struct Bench {
        room: tempfile::TempDir,
        orders: Vec<Order>,
    }

    impl Bench {
        fn new(files: &[Vec<u8>], format: Format) -> Bench {
            let room = tempfile::tempdir().unwrap();
            let order = |(index, bytes): (usize, &Vec<u8>)| {
                let from = room.path().join(format!("from {index}"));
                fs::write(&from, bytes).unwrap();
                let to = room.path().join(format!("to {index}"));
                Order { from, to, format }
            };
            let orders = files.iter().enumerate().map(order).collect();
            Bench { room, orders }
        }

        fn run(&self, options: Options, stop: &AtomicBool) -> Vec<Option<Result<(), Failure>>> {
            let mut all: Vec<_> = self.orders.iter().map(|_| None).collect();
            run(&self.orders, options, stop, &mut |index, made| {
                all[index] = Some(made)
            });
            all
        }

        fn one(bytes: Vec<u8>, format: Format, options: Options) -> Vec<u8> {
            let bench = Bench::new(&[bytes], format);
            let made = bench.run(options, &GO);
            assert!(matches!(made[..], [Some(Ok(()))]), "{made:?}");
            fs::read(&bench.orders[0].to).unwrap()
        }
    }

    fn opened(bytes: &[u8]) -> DynamicImage {
        image::load_from_memory(bytes).unwrap()
    }

    fn saved(pixels: impl Into<DynamicImage>) -> Vec<u8> {
        let mut out = io::Cursor::new(Vec::new());
        pixels.into().write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_picture_of_any_format_becomes_a_png() {
        let dir = tempfile::tempdir().unwrap();
        let pixels =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(3, 2, image::Rgb([9, 8, 7])));
        for format in [ImageFormat::Bmp, ImageFormat::Tiff, ImageFormat::Gif] {
            let mut bytes = Cursor::new(Vec::new());
            pixels.write_to(&mut bytes, format).unwrap();
            let png = as_png(bytes.into_inner()).unwrap();
            assert_eq!((png.width, png.height), (3, 2));
            assert!(png.bytes.starts_with(b"\x89PNG"));
            assert_eq!(as_png(png.bytes.clone()).unwrap(), png);
            let seen = image::load_from_memory(&png.bytes).unwrap().to_rgb8();
            assert_eq!(&seen, pixels.as_rgb8().unwrap());
        }
        let path = dir.path().join("a.jpg");
        fs::write(&path, photo(40, 20, 6)).unwrap();
        let png = read_as_png(&path).unwrap();
        assert_eq!((png.width, png.height), (20, 40));
        assert!(!has_location_or_camera(&png.bytes));
    }

    #[test]
    fn what_is_no_picture_becomes_no_png() {
        let dir = tempfile::tempdir().unwrap();
        for bytes in [&b"words"[..], b"\x89PNG\r\n\x1a\n", b""] {
            let made = as_png(bytes.into());
            assert!(matches!(made, Err(Failure::Unreadable(_))), "{made:?}");
        }
        assert!(matches!(read_as_png(dir.path()), Err(Failure::Io(_))));
        let large = dir.path().join("large.png");
        let file = File::create(&large).unwrap();
        file.set_len(MOST_PIXEL_BYTES + 1).unwrap();
        assert!(matches!(read_as_png(&large), Err(Failure::TooLarge)));
    }

    #[test]
    fn a_picture_keeps_its_shape_and_never_grows() {
        for (fit, right) in [
            (None, (400, 200)),
            (Some((100, 100)), (100, 50)),
            (Some((1000, 60)), (120, 60)),
            (Some((300, 300)), (300, 150)),
            (Some((900, 900)), (400, 200)),
        ] {
            let options = Options { fit, ..AS_IT_IS };
            let made = opened(&Bench::one(photo(400, 200, 1), Format::Jpeg, options));
            assert_eq!((made.width(), made.height()), right, "{fit:?}");
        }
    }

    #[test]
    fn a_photo_that_was_turned_stands_upright() {
        let options = Options {
            strip: false,
            ..AS_IT_IS
        };
        let bytes = Bench::one(photo(40, 20, 6), Format::Png, options);
        let made = opened(&bytes).to_rgb8();
        assert_eq!(made.dimensions(), (20, 40));
        assert!(made.get_pixel(10, 2)[0] > 200, "red half is on top");
        assert!(made.get_pixel(10, 37)[2] > 200, "blue half is below");
        let turn = Orientation::from_exif_chunk(&exif_of(&bytes).unwrap());
        assert_eq!(turn, Some(Orientation::NoTransforms));
    }

    #[test]
    fn the_place_and_the_camera_go_or_stay_as_asked() {
        let original = photo(64, 48, 6);
        assert!(has_location_or_camera(&original));
        for (format, kind) in ALL {
            for strip in [true, false] {
                let options = Options { strip, ..AS_IT_IS };
                let made = Bench::one(original.clone(), format, options);
                assert_eq!(image::guess_format(&made).unwrap(), kind);
                assert_eq!(has_location_or_camera(&made), !strip, "{format:?}");
                assert_eq!(exif_of(&made).is_none(), strip, "{format:?}");
                assert!(!made.windows(8).any(|w| w == b"xap/1.0/"), "{format:?}");
                assert_eq!(opened(&made).width(), 48, "{format:?}");
            }
        }
    }

    #[test]
    fn what_can_be_seen_through_turns_white_in_a_jpeg_only() {
        let mut clear = image::RgbaImage::new(6, 4);
        clear.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        let clear = saved(clear);
        for (format, _) in ALL {
            let made = opened(&Bench::one(clear.clone(), format, AS_IT_IS)).to_rgba8();
            let corner = made.get_pixel(5, 3);
            match format {
                Format::Jpeg => assert!(corner[0] > 240 && corner[2] > 240, "{corner:?}"),
                _ => assert_eq!(corner[3], 0),
            }
        }
    }

    #[test]
    fn a_picture_of_sixteen_bits_goes_into_each_format() {
        let grey = image::ImageBuffer::from_pixel(5, 3, image::Luma([40_000u16]));
        let clear = image::ImageBuffer::from_pixel(5, 3, image::Rgba([40_000u16; 4]));
        for bytes in [
            saved(DynamicImage::ImageLuma16(grey)),
            saved(DynamicImage::ImageRgba16(clear)),
        ] {
            for (format, _) in ALL {
                let made = opened(&Bench::one(bytes.clone(), format, AS_IT_IS));
                assert_eq!(made.width(), 5, "{format:?}");
            }
        }
    }

    #[test]
    fn what_cannot_be_read_is_told_and_the_rest_go_on() {
        let half = photo(300, 200, 1);
        let files = [
            bomb(100_000, 10),
            bomb(30_000, 30_000),
            b"not a picture".to_vec(),
            half[..half.len() / 40].to_vec(),
            photo(8, 8, 1),
        ];
        let mut bench = Bench::new(&files, Format::Png);
        let to = bench.room.path().join("to gone");
        let gone = bench.room.path().join("gone");
        for from in [gone, bench.room.path().into()] {
            let (to, format) = (to.clone(), Format::Png);
            bench.orders.push(Order { from, to, format });
        }
        let made = bench.run(AS_IT_IS, &GO);
        let made: Vec<_> = made.into_iter().map(Option::unwrap).collect();
        assert!(
            matches!(
                made[..],
                [
                    Err(Failure::TooLarge),
                    Err(Failure::TooLarge),
                    Err(Failure::Unreadable(_)),
                    Err(_),
                    Ok(()),
                    Err(Failure::Io(_)),
                    Err(Failure::Io(_)),
                ]
            ),
            "{made:?}"
        );
        let there = |order: &&Order| order.to.exists();
        assert_eq!(bench.orders.iter().filter(there).count(), 1);
    }

    #[test]
    fn what_is_there_already_is_not_written_over() {
        let bench = Bench::new(&[photo(8, 8, 1)], Format::Png);
        fs::write(&bench.orders[0].to, "mine").unwrap();
        let made = bench.run(AS_IT_IS, &GO);
        assert!(matches!(made[..], [Some(Err(Failure::Io(_)))]), "{made:?}");
        assert_eq!(fs::read(&bench.orders[0].to).unwrap(), b"mine");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_told() {
        for (format, _) in ALL {
            let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
            let pixels = opened(&photo(300, 200, 1));
            let written = encode(full, &pixels, format, 85, None, None);
            assert!(matches!(written, Err(Failure::Io(_))), "{written:?}");
        }
    }

    #[test]
    fn a_stop_ends_it_and_leaves_nothing_half_made() {
        let bench = Bench::new(&vec![photo(300, 200, 1); 24], Format::Jpeg);
        let (stop, mut made) = (AtomicBool::new(false), 0);
        run(&bench.orders, AS_IT_IS, &stop, &mut |_, done| {
            stop.store(true, Ordering::Relaxed);
            made += usize::from(done.is_ok());
        });
        assert!(made < 24);
        let there = bench.orders.iter().filter(|order| order.to.exists());
        assert_eq!(there.count(), made);
        let bench = Bench::new(&[photo(8, 8, 1)], Format::Png);
        assert!(bench.run(AS_IT_IS, &stop)[0].is_none());
        let budget = Budget::new(MEMORY);
        let done = remake(&bench.orders[0], AS_IT_IS, &budget, &stop);
        assert!(matches!(done, Err(Failure::Stopped)));
    }

    #[test]
    fn a_lease_waits_until_enough_memory_is_given_back() {
        let budget = Budget::new(100);
        let first = budget.lease(70);
        let order = Mutex::new(Vec::new());
        thread::scope(|s| {
            s.spawn(|| {
                let _second = budget.lease(500);
                order.lock().push("second");
            });
            thread::sleep(std::time::Duration::from_millis(50));
            order.lock().push("first done");
            drop(first);
        });
        assert_eq!(*order.lock(), ["first done", "second"]);
        assert_eq!(*budget.left.lock(), 100);
    }
}
