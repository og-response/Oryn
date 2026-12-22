//! Oryn's window, on Organza.
//!
//! The crate knows nothing about disks. A host makes a [`Window`], runs it as an
//! [`organza::App`], and after each frame takes what it asks for:
//! [`Window::next_list`] names a folder to list and [`Window::next_picture`] a
//! picture to make. The host does the work on other threads and brings the
//! answers with [`Window::listed`] and [`Window::pictured`].
//!
//! Inside, everything goes one way. Handlers send a `Message`, the window
//! changes its state at the start of the next frame, and tells the parts that
//! show what changed. No part changes the state or knows another part.
#![forbid(unsafe_code)]

mod details;
mod entries;
mod files;
mod folder;
mod format;
mod icons;
mod kind;
mod kit;
mod message;
mod order;
mod panels;
mod pictures;
mod selection;
mod sidebar;
mod status;
mod strip;
mod symbol;
mod theme;
mod tiles;
mod toolbar;
mod view;
mod window;

pub use entries::{Entries, Entry, Found};
pub use folder::{Crumb, Folder, Place};
pub use order::{Sort, SortKey};
pub use pictures::{Picture, PictureRequest, PictureTicket};
pub use sidebar::{PlaceGroup, PlaceKind, SidebarPlace};
pub use theme::Theme;
pub use view::{Mode, RowHeight, View};
pub use window::{ListRequest, Window};
