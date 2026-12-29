#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_os = "macos"))]
mod actions;
#[cfg(not(target_os = "macos"))]
mod chrome;
#[cfg(not(target_os = "macos"))]
mod click_keys;
#[cfg(not(target_os = "macos"))]
mod document;
#[cfg(not(target_os = "macos"))]
mod icons;
#[cfg(not(target_os = "macos"))]
mod keys;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
mod media;
#[cfg(not(target_os = "macos"))]
mod media_store;
#[cfg(not(target_os = "macos"))]
mod opener;
#[cfg(not(target_os = "macos"))]
mod pane;
#[cfg(all(feature = "pictures", not(target_os = "macos")))]
mod pictures;
#[cfg(not(target_os = "macos"))]
mod quick_view;
#[cfg(not(target_os = "macos"))]
mod scale;
#[cfg(not(target_os = "macos"))]
mod scrollbar;
#[cfg(not(target_os = "macos"))]
mod size_store;
#[cfg(not(target_os = "macos"))]
mod terminal;
#[cfg(not(target_os = "macos"))]
mod theme;
#[cfg(not(target_os = "macos"))]
mod thumbs;
#[cfg(not(target_os = "macos"))]
mod tools;
#[cfg(not(target_os = "macos"))]
mod tooltip;
#[cfg(all(test, not(target_os = "macos")))]
mod ui_tests;
mod update;
#[cfg(not(target_os = "macos"))]
mod view_store;
#[cfg(not(target_os = "macos"))]
mod window_place;
#[cfg(not(target_os = "macos"))]
mod workspace;

#[cfg(not(target_os = "macos"))]
use std::path::PathBuf;

#[cfg(not(target_os = "macos"))]
use gpui_kit::*;

#[cfg(not(target_os = "macos"))]
use crate::theme::{OrynTheme, TagStyles};
#[cfg(not(target_os = "macos"))]
use crate::workspace::Workspace;

#[cfg(not(target_os = "macos"))]
fn start_dir(arg: Option<String>) -> PathBuf {
    arg.map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(workspace::home_dir)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn install_globals(cx: &mut App, tray: usize) {
    cx.clear_key_bindings();
    gpui_kit::init(cx);
    let system_dark = crate::theme::is_dark_appearance(cx.window_appearance());
    let choice = oryn_core::settings::Settings::load().theme;
    cx.set_global(OrynTheme::new(tray, choice, system_dark));
    cx.set_global(TagStyles(oryn_core::tools::tag_defs::TagDefs::load()));
    keys::install(cx);
}

#[cfg(target_os = "macos")]
fn main() {
    mac::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    let mut args = std::env::args().skip(1);
    let saved = oryn_core::settings::Settings::load();
    let left = start_dir(args.next().or(saved.left));
    let right = start_dir(args.next().or(saved.right));
    let tray = std::env::var("ORYN_TRAY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| oryn_core::settings::Settings::load().tray);
    let bench = std::env::var_os("ORYN_BENCH").is_some();
    let terminal = std::env::var_os("ORYN_OPEN_TERMINAL").is_some();

    gpui_kit::application()
        .with_assets(icons::AppAssets)
        .run(move |cx| {
            install_globals(cx, tray);
            let options = window_place::window_options(&oryn_core::settings::Settings::load(), cx);
            let (handle, ws) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Workspace::new(left.clone(), right.clone(), window, cx))
            })
            .expect("open window");
            let _ = handle.update(cx, |_, window, cx| {
                if bench {
                    let pane = ws.read(cx).left();
                    pane.update(cx, |p, cx| p.start_bench(cx));
                }
                if terminal {
                    window.dispatch_action(Box::new(actions::ToggleTerminal), cx);
                }
            });
            #[cfg(feature = "pictures")]
            pictures::serve(handle, cx);
            cx.activate(true);
        });
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::start_dir;

    #[test]
    fn start_dir_uses_an_existing_folder_or_home() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        assert_eq!(start_dir(Some(dir.display().to_string())), dir);
        let missing = dir.join("missing").display().to_string();
        assert_eq!(start_dir(Some(missing)), crate::workspace::home_dir());
        assert_eq!(start_dir(None), crate::workspace::home_dir());
    }
}
