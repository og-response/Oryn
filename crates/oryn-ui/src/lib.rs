//! Oryn's window, on Organza.
//!
//! The crate reads no disk. A host makes a [`Window`], runs it as an
//! [`organza::App`], and after each frame takes what it asks for:
//! [`Window::next_list`] names a folder to list and [`Window::next_picture`] a
//! picture to make. The host does the work on other threads and brings the
//! answers with [`Window::listed`] and [`Window::pictured`]. It watches
//! [`Window::folders`] and says what changed with [`Window::changed`]. Only the
//! model of a folder, [`organza_files::Listing`], is shared by the two.
//!
//! Inside, everything goes one way. Handlers send a `Message`, the window
//! changes its state at the start of the next frame, and tells the parts that
//! show what changed. No part changes the state or knows another part.
#![forbid(unsafe_code)]

mod details;
mod files;
mod folder;
mod format;
mod icons;
mod kind;
mod kit;
mod menus;
mod message;
mod panels;
mod pictures;
mod selection;
mod sidebar;
mod status;
mod strip;
mod symbol;
mod theme;
mod toolbar;
mod view;
mod window;

pub use folder::{Crumb, Folder, Place};
pub use pictures::{PictureRequest, PictureTicket};
pub use sidebar::{PlaceGroup, PlaceKind, SidebarPlace};
pub use theme::Theme;
pub use view::{Mode, RowHeight, View};
pub use window::{ListRequest, Window};
