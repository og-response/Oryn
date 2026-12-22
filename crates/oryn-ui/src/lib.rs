//! Oryn's window, on Organza.
//!
//! The crate reads no disk. A host makes a [`Window`], runs it as an
//! [`organza::App`], and after each frame takes what it asks for:
//! [`Window::next_list`] names a folder to list and [`Window::next_picture`] a
//! picture to make. The host does the work on other threads and brings the
//! answers with [`Window::listed`] and [`Window::pictured`]. It watches
//! [`Window::folders`] and says what changed with [`Window::changed`]. What the
//! user wants done with files comes from [`Window::next_work`]. The two share
//! the model of a folder and its order, which are those of `organza_files`.
//!
//! Inside, everything goes one way. Handlers send a `Message`. The window
//! changes its state at the start of the next frame, or when a key or a folder
//! comes before it, and tells the parts that show what changed. No part changes
//! the state or knows another part.
#![forbid(unsafe_code)]

mod clash;
mod details;
mod dialog;
mod files;
mod folder;
mod format;
mod icons;
mod kind;
mod kit;
mod menus;
mod message;
mod names;
mod panels;
mod pictures;
mod rename;
mod selection;
mod sidebar;
mod status;
mod strip;
mod symbol;
mod theme;
mod toolbar;
mod view;
mod window;
mod work;

pub use folder::{Crumb, Folder, Place};
pub use format::items;
pub use pictures::{PictureRequest, PictureTicket};
pub use sidebar::{PlaceGroup, PlaceKind, SidebarPlace};
pub use theme::Theme;
pub use view::{Mode, RowHeight, View};
pub use window::{ListRequest, Window};
pub use work::{Choice, Clash, Clashes, Facts, Outcome, Selected, Work};
