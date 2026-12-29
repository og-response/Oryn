//! The icons of the window, as outlines that take the colour of the text around them.

use organza::{Icon, IconId, Ui};

macro_rules! glyphs {
    ($($name:ident $attributes:ident $body:literal,)*) => {
        /// An icon by its use.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Glyph { $($name,)* }

        const OUTLINES: &[(&str, &str)] = &[$(($attributes, $body),)*];
    };
}

const THIN: &str = r#"viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7""#;
const FIRM: &str = r#"viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2""#;
const FOLDER: &str = r#"viewBox="0 0 24 20" fill="black""#;
const SHEET: &str = r#"viewBox="0 0 24 30" fill="black""#;
const SHEET_EDGE: &str = r#"viewBox="0 0 24 30" fill="none" stroke="black" stroke-width="0.8""#;
const TILE: &str = r#"viewBox="0 0 104 62" fill="black""#;

glyphs! {
    Back FIRM r#"<path d="M15 18l-6-6 6-6"/>"#,
    Forward FIRM r#"<path d="M9 18l6-6-6-6"/>"#,
    Search FIRM r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>"#,
    Plus FIRM r#"<path d="M12 5v14M5 12h14"/>"#,
    Close FIRM r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
    Down FIRM r#"<path d="M6 9l6 6 6-6"/>"#,
    Terminal FIRM r#"<path d="M4 17l6-6-6-6M12 19h8"/>"#,
    Commands FIRM r#"<path d="M5 7h14M5 12h9M5 17h5M17 14l3 3-3 3"/>"#,
    List FIRM r#"<path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/>"#,
    Grid FIRM r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/>"#,
    Sidebar THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>"#,
    Details THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#,
    Panes THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M12 4v16"/>"#,
    Home THIN r#"<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6h-6v6H5a1 1 0 0 1-1-1z"/>"#,
    Desktop THIN r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>"#,
    Documents THIN r#"<path d="M6 3h8l5 5v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5"/>"#,
    Downloads THIN r#"<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>"#,
    Pictures THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="M4 18l5.5-5 3.5 3 3-2.5 4.5 4"/>"#,
    Folder THIN r#"<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18z"/>"#,
    Disk THIN r#"<path d="M4 13l3-8h10l3 8v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM4 13h16M16 16h.01"/>"#,
    Server THIN r#"<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01M7 16.5h.01"/>"#,
    Trash THIN r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#,
    Settings THIN r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#,
    FolderBack FOLDER r#"<path d="M2 4a2 2 0 0 1 2-2h5l2 2.5h9a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/>"#,
    FolderFront FOLDER r#"<path d="M2 8.5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/>"#,
    Sheet SHEET r#"<path d="M4 1h11l8 8v18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V3a2 2 0 0 1 2-2z"/>"#,
    SheetEdge SHEET_EDGE r#"<path d="M4 1h11l8 8v18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V3a2 2 0 0 1 2-2z"/>"#,
    SheetFold SHEET r#"<path d="M15 1v6a2 2 0 0 0 2 2h6z"/>"#,
    ListDim TILE r#"<path d="M10 12h8v5h-8zM10 23h8v5h-8zM10 34h8v5h-8zM10 45h8v5h-8z"/>"#,
    ListTone TILE r#"<path d="M24 13h40v3H24zM24 24h54v3H24zM24 35h34v3H24zM24 46h46v3H24z"/>"#,
    GridDim TILE r#"<path d="M12 29h16v2H12zM44 29h16v2H44zM76 29h16v2H76zM12 53h16v2H12zM44 53h16v2H44zM76 53h16v2H76z"/>"#,
    GridTone TILE r#"<path d="M10 9h20v17H10zM42 9h20v17H42zM74 9h20v17H74zM10 35h20v15H10zM42 35h20v15H42zM74 35h20v15H74z"/>"#,
    ColumnsDim TILE r#"<path d="M9 12h18v3H9zM9 20h18v3H9zM9 28h18v3H9zM34 1h1v60h-1zM42 12h20v3H42zM42 20h20v3H42zM42 36h20v3H42zM69 1h1v60h-1z"/>"#,
    ColumnsTone TILE r#"<path d="M42 28h20v3H42zM76 12h20v22H76z"/>"#,
    GalleryDim TILE r#"<path d="M10 47h11v8H10zM24 47h11v8H24zM52 47h11v8H52zM66 47h11v8H66zM80 47h11v8H80z"/>"#,
    GalleryTone TILE r#"<path d="M22 7h60v34H22zM38 47h11v8H38z"/>"#,
    DaysDim TILE r#"<path d="M9 10h14v3H9zM9 35h14v3H9zM1 29h102v1H1z"/>"#,
    DaysTone TILE r#"<path d="M32 9h17v14H32zM52 9h17v14H52zM72 9h17v14H72zM32 35h17v14H32zM52 35h17v14H52z"/>"#,
    SpaceDim TILE r#"<path d="M58 7h37v26H58zM58 36h16v19H58zM77 36h18v8H77zM77 47h18v8H77z"/>"#,
    SpaceTone TILE r#"<path d="M9 7h46v48H9z"/>"#,
}

/// The icons in the [`Ui`], by [`Glyph`]. Each is drawn into the atlas when it is first shown.
#[derive(Clone)]
pub(crate) struct Icons(std::rc::Rc<[Option<IconId>]>);

impl Icons {
    pub fn new(ui: &mut Ui) -> Icons {
        Icons(
            OUTLINES
                .iter()
                .map(|&outline| Some(ui.add_icon(read(outline)?)))
                .collect(),
        )
    }

    pub fn get(&self, glyph: Glyph) -> Option<IconId> {
        self.0.get(glyph as usize).copied().flatten()
    }
}

fn read((attributes, body): (&str, &str)) -> Option<Icon> {
    Icon::from_svg(&format!("<svg {attributes}>{body}</svg>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_outline_can_be_read() {
        for outline in OUTLINES {
            assert!(read(*outline).is_some(), "{}", outline.1);
        }
    }
}
