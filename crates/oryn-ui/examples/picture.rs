//! Draws the window on a folder without a screen, into a BMP file:
//! `picture <folder> <file> [--light] [--list] [--columns]`.

use std::path::Path;
use std::time::Duration;

use organza::WindowOptions;
use organza_desktop::Headless;
use oryn_ui::host::Browser;
use oryn_ui::{FileView, Mode, Theme, View};

const SIZE: (u32, u32) = (1440, 900);
const FRAMES: usize = 120;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (options, files): (Vec<_>, Vec<_>) = args.iter().partition(|a| a.starts_with("--"));
    let [folder, file] = files[..] else {
        eprintln!("usage: picture <folder> <file> [--light] [--list] [--columns]");
        std::process::exit(2);
    };
    let (mut view, mut files_view) = (View::default(), FileView::default());
    for option in options {
        match option.as_str() {
            "--light" => view.theme = Theme::Light,
            "--list" => files_view.mode = Mode::List,
            "--columns" => files_view.mode = Mode::Columns,
            other => eprintln!("{other} is no option"),
        }
    }
    let folder = organza_files::real_path(Path::new(folder))?;
    let options = WindowOptions {
        width: SIZE.0.into(),
        height: SIZE.1.into(),
        ..Default::default()
    };
    let mut app = Headless::new(&options, 1., |ui| {
        Box::new(Browser::new(ui, &folder, None, view, files_view, || {}))
    })?;
    // The folder and its pictures are read on threads.
    for _ in 0..FRAMES {
        app.frame();
        std::thread::sleep(Duration::from_millis(16));
    }
    std::fs::write(file, bitmap(&app.pixels()?))
}

/// A BMP file of BGRA pixels, with the rows from the top.
fn bitmap(pixels: &[u8]) -> Vec<u8> {
    const HEADER: u32 = 54;
    assert_eq!(pixels.len(), (SIZE.0 * SIZE.1 * 4) as usize);
    let size = pixels.len() as u32;
    let mut file = b"BM".to_vec();
    for number in [HEADER + size, 0, HEADER, 40, SIZE.0, SIZE.1.wrapping_neg()] {
        file.extend(number.to_le_bytes());
    }
    // One plane of 32 bits a pixel, not packed.
    for number in [1 | 32 << 16, 0, size, 2835, 2835, 0, 0] {
        file.extend(u32::to_le_bytes(number));
    }
    file.extend(pixels);
    file
}
