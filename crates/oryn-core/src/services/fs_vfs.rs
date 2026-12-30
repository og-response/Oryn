use serde::Serialize;

use crate::vfs::FileItem;

#[derive(Serialize)]
pub struct DirListing {
    pub ok: bool,
    pub items: Vec<FileItem>,
    /// Names that the folder has but `items` does not, for a window to tell.
    pub left_out: Vec<String>,
}
