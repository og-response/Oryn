//! What differs between macOS, Windows and Linux in the window.

use organza::Key;
use oryn_words::tr;

pub(crate) const MAC: bool = cfg!(target_os = "macos");
pub(crate) const WINDOWS: bool = cfg!(windows);

/// Where the system keeps what is thrown away.
pub(crate) fn trash() -> &'static str {
    if WINDOWS {
        tr!("Recycle Bin")
    } else {
        tr!("Trash")
    }
}

/// A key as the system writes it: `cmd-1` is `⌘1` on macOS and `Ctrl+1` elsewhere.
pub(crate) fn key(name: &str) -> String {
    name.parse::<Key>()
        .map_or_else(|_| name.into(), |key| key.label())
}

/// The name that the user has on this computer, or an empty text when it is not known.
pub(crate) fn user() -> String {
    std::env::var(if WINDOWS { "USERNAME" } else { "USER" }).unwrap_or_default()
}

/// A name as the disks of the system compare it: "a" and "A" are two names on Linux only.
pub(crate) fn folded(name: &str) -> String {
    if cfg!(target_os = "linux") {
        name.into()
    } else {
        name.to_lowercase()
    }
}
