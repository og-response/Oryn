//! Browses a real folder, read-only:
//! `cargo run --release --example browse -- <folder> [--light] [--list]`

#[cfg(target_os = "macos")]
mod disk;

/// Gives large blocks back to the system as soon as they are free.
#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: organza_macos::PageAlloc = organza_macos::PageAlloc;

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;
    use std::time::Instant;

    use organza::WindowOptions;
    use oryn_ui::{Mode, Theme, View};

    let mut view = View::default();
    let mut folder = None;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--light" => view.theme = Theme::Light,
            "--list" => view.mode = Mode::List,
            _ => folder = Some(PathBuf::from(argument)),
        }
    }
    let Some(folder) = folder
        .and_then(|f| f.canonicalize().ok())
        .filter(|f| f.is_dir())
    else {
        eprintln!("usage: browse <folder> [--light] [--list]");
        std::process::exit(2);
    };
    let options = WindowOptions {
        title: "Oryn".into(),
        width: 1440.,
        height: 900.,
        clear: view.theme.window_color(),
        min_size: Some((640., 420.)),
        ..Default::default()
    };
    organza_macos::run(options, move |ui| {
        // The frame is drawn only if the news changes what is shown.
        let wake = || organza_macos::on_main(|ui| ui.wake_at(Instant::now()));
        Box::new(disk::Browser::new(ui, &folder, view, wake))
    })
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("this example runs on macOS");
}
