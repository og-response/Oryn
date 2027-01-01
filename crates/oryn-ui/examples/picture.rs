use std::path::Path;
use std::time::Duration;

use organza::{Event, Role, WindowOptions, point};
use organza_desktop::Headless;
use oryn_ui::host::Browser;
use oryn_ui::{Backdrop, FileView, Layout, Mode, Settings, Theme, View};

const SIZE: (u32, u32) = (1280, 800);
const SCALE: u32 = 2;
const FRAMES: usize = 60;
const USAGE: &str = "usage: picture <folder> <file> [--list] [--columns] [--whole] [--select=NAME] \
    [--glow] [--picture=FILE] [--light] [--space] [--currant] [--sand] [--mint] [--rolyn] \
    [--rolyn-dark] [--new-look] [--russian]";

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (options, files): (Vec<_>, Vec<_>) = args.iter().partition(|a| a.starts_with("--"));
    let [folder, file] = files[..] else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let (mut view, mut files_view) = (View::default(), FileView::default());
    let (mut select, mut picture, mut new_look) = (None, None, false);
    for option in options {
        match option.as_str() {
            "--light" => view.theme = Theme::Light,
            "--space" => view.theme = Theme::Space,
            "--currant" => view.theme = Theme::Currant,
            "--sand" => view.theme = Theme::Sand,
            "--mint" => view.theme = Theme::Mint,
            "--rolyn" => view.theme = Theme::Rolyn,
            "--rolyn-dark" => view.theme = Theme::RolynDark,
            "--new-look" => new_look = true,
            "--whole" => view.layout = Layout::Whole,
            "--glow" => view.backdrop = Backdrop::Glow,
            "--glass" => view.backdrop = Backdrop::Glass,
            "--list" => files_view.mode = Mode::List,
            "--columns" => files_view.mode = Mode::Columns,
            "--russian" => oryn_words::Language::RUSSIAN.speak(),
            other => match other.split_once('=') {
                Some(("--select", name)) => select = Some(name),
                Some(("--picture", file)) => picture = Some(file.to_string()),
                _ => eprintln!("{other} is no option"),
            },
        }
    }
    let folder = organza_files::real_path(Path::new(folder))?;
    let options = WindowOptions {
        width: SIZE.0.into(),
        height: SIZE.1.into(),
        ..Default::default()
    };
    let mut app = Headless::new(&options, SCALE.into(), |ui| {
        let mut settings = Settings::default();
        let mut browser = Browser::new(ui, &folder, None, view, files_view, || {});
        if let Some(picture) = picture {
            view.backdrop = Backdrop::Picture;
            settings.picture = picture;
        }
        let settings = Settings {
            theme: Some(view.theme),
            layout: view.layout,
            backdrop: view.backdrop,
            language: Some(oryn_words::Language::spoken()),
            ..settings
        };
        browser.window.set_settings(ui, settings, None);
        if new_look {
            browser.window.offer_new_look(ui);
        }
        Box::new(browser)
    })?;
    settle(&mut app);
    if let Some(name) = select {
        let mut tree = app.ui().access_tree().into_iter();
        let file = tree.find(|n| n.role == Role::ListItem && n.label == name);
        let pos = file.expect("a file of this name").bounds.center();
        app.ui().dispatch(Event::MouseMove { pos });
        app.ui().dispatch(Event::MouseDown { pos });
        app.ui().dispatch(Event::MouseUp { pos });
        let pos = point(700., 5.);
        app.ui().dispatch(Event::MouseMove { pos });
        settle(&mut app);
    }
    std::fs::write(file, bitmap(&app.pixels()?))
}

fn settle(app: &mut Headless) {
    for _ in 0..FRAMES {
        app.frame();
        std::thread::sleep(Duration::from_millis(16));
    }
}

fn bitmap(pixels: &[u8]) -> Vec<u8> {
    const HEADER: u32 = 54;
    let (width, height) = (SIZE.0 * SCALE, SIZE.1 * SCALE);
    assert_eq!(pixels.len(), (width * height * 4) as usize);
    let size = pixels.len() as u32;
    let mut file = b"BM".to_vec();
    for number in [HEADER + size, 0, HEADER, 40, width, height.wrapping_neg()] {
        file.extend(number.to_le_bytes());
    }
    for number in [1 | 32 << 16, 0, size, 2835, 2835, 0, 0] {
        file.extend(u32::to_le_bytes(number));
    }
    file.extend(pixels);
    file
}
