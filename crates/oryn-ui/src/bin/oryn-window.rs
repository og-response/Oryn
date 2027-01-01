use oryn_ui::host::{Start, run};
use oryn_ui::{Mode, Theme};

#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: oryn_ui::host::PageAlloc = oryn_ui::host::PageAlloc;

fn main() {
    let mut start = Start::default();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--light" => start.theme = Some(Theme::Light),
            "--rolyn" => start.theme = Some(Theme::Rolyn),
            "--rolyn-dark" => start.theme = Some(Theme::RolynDark),
            "--dark" => start.theme = Some(Theme::Dark),
            "--new-look" => start.offers_look = true,
            "--list" => start.mode = Some(Mode::List),
            "--grid" => start.mode = Some(Mode::Grid),
            "--columns" => start.mode = Some(Mode::Columns),
            _ => start.folder = Some(argument.into()),
        }
    }
    run(start)
}
