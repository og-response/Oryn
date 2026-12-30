#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(clippy::print_stderr)]

mod archives;
mod properties;
mod read;
mod start;
mod tags;
mod update;

#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: oryn_ui::host::PageAlloc = oryn_ui::host::PageAlloc;

fn main() {
    start::run()
}
