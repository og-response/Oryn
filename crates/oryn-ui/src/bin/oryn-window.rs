#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: organza_macos::PageAlloc = organza_macos::PageAlloc;

#[cfg(target_os = "macos")]
fn main() {
    use oryn_ui::host::{Start, run};
    use oryn_ui::{Mode, Theme};

    let mut start = Start::default();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--light" => start.theme = Some(Theme::Light),
            "--dark" => start.theme = Some(Theme::Dark),
            "--list" => start.mode = Some(Mode::List),
            "--grid" => start.mode = Some(Mode::Grid),
            _ => start.folder = Some(argument.into()),
        }
    }
    run(start)
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("the window runs on macOS");
    std::process::exit(1);
}
