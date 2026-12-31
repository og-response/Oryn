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
const SOLID: &str = r#"viewBox="0 0 24 24" fill="black""#;
const FOLDER: &str = r#"viewBox="0 0 24 20" fill="black""#;
const SHEET: &str = r#"viewBox="0 0 24 30" fill="black""#;
const SHEET_EDGE: &str = r#"viewBox="0 0 24 30" fill="none" stroke="black" stroke-width="0.8""#;
const HAIR: &str = r#"viewBox="0 0 10 10" fill="none" stroke="black" stroke-width="1""#;
const MARK: &str = r#"viewBox="203 186 617 617" fill="black""#;
const LETTERS: &str = r#"viewBox="0 0 32 20" fill="none" stroke="black" stroke-width="2.5""#;
const TILE: &str = r#"viewBox="0 0 104 62" fill="black""#;

glyphs! {
    Back FIRM r#"<path d="M15 18l-6-6 6-6"/>"#,
    Forward FIRM r#"<path d="M9 18l6-6-6-6"/>"#,
    Search FIRM r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>"#,
    Plus FIRM r#"<path d="M12 5v14M5 12h14"/>"#,
    Close FIRM r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
    Check FIRM r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#,
    Dash FIRM r#"<path d="M6 12h12"/>"#,
    Down FIRM r#"<path d="M6 9l6 6 6-6"/>"#,
    List FIRM r#"<path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/>"#,
    Grid FIRM r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/>"#,
    Columns FIRM r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M15 4v16"/>"#,
    Sidebar THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>"#,
    Details THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#,
    Panes THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M12 4v16"/>"#,
    Terminal THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M7 9l3 3-3 3M12.5 15H17"/>"#,
    Branch THIN r#"<circle cx="7" cy="5.5" r="2.5"/><circle cx="7" cy="18.5" r="2.5"/><circle cx="17" cy="8.5" r="2.5"/><path d="M7 8v8M17 11c0 3-3 3.5-6 3.5-2.5 0-4 .5-4 1.5"/>"#,
    Home THIN r#"<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6h-6v6H5a1 1 0 0 1-1-1z"/>"#,
    Desktop THIN r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>"#,
    Documents THIN r#"<path d="M6 3h8l5 5v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5"/>"#,
    Downloads THIN r#"<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>"#,
    Pictures THIN r#"<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="M4 18l5.5-5 3.5 3 3-2.5 4.5 4"/>"#,
    Folder THIN r#"<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18z"/>"#,
    Disk THIN r#"<path d="M4 13l3-8h10l3 8v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM4 13h16M16 16h.01"/>"#,
    Server THIN r#"<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01M7 16.5h.01"/>"#,
    Look THIN r#"<path d="M12 3a9 9 0 1 0 0 18c1.500 0 2-1 1.500-2.300-.6-1.600.4-2.700 2-2.700H18a3 3 0 0 0 3-3c0-5.500-4-10-9-10z"/><path d="M7.500 11.500h.01M10 7.500h.01M14.500 7.500h.01M17 11h.01"/>"#,
    Settings THIN r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#,
    Open THIN r#"<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>"#,
    Eye THIN r#"<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>"#,
    Copy THIN r#"<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>"#,
    Cut THIN r#"<circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M20 4L8.5 15.8M8.5 8.2L20 20"/>"#,
    Paste THIN r#"<path d="M9 5H6a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-3"/><rect x="9" y="3" width="6" height="4" rx="1"/>"#,
    Pencil THIN r#"<path d="M4 20l1-4.5L16.5 4a1.5 1.5 0 0 1 2.1 0L20 5.4a1.5 1.5 0 0 1 0 2.1L8.5 19zM14 6.5l3.5 3.5"/>"#,
    Trash THIN r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>"#,
    Archive THIN r#"<rect x="3" y="4" width="18" height="5" rx="1"/><path d="M5 9v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M10 13h4"/>"#,
    Lock THIN r#"<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3M12 14.5v2"/>"#,
    Clock THIN r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>"#,
    Pin THIN r#"<path d="M9 3h6l-1 6 4 4H6l4-4zM12 13v8"/>"#,
    Tag THIN r#"<path d="M4 4h8l8.5 8.5-8 8L4 12zM8 8h.01"/>"#,
    Info THIN r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>"#,
    Undo THIN r#"<path d="M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3"/>"#,
    Redo THIN r#"<path d="M15 14l5-5-5-5M20 9H10a6 6 0 0 0 0 12h3"/>"#,
    Sort THIN r#"<path d="M7 4v16M3.5 16.5L7 20l3.5-3.5M17 20V4M13.5 7.5L17 4l3.5 3.5"/>"#,
    Star THIN r#"<path d="M12 3.5l2.6 5.300 5.9.9-4.200 4.1 1 5.800L12 16.9l-5.300 2.700 1-5.800L3.5 9.700l5.9-.9z"/>"#,
    Keyboard THIN r#"<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/>"#,
    Command THIN r#"<path d="M5 6l6 6-6 6M13 18h6"/>"#,
    Run THIN r#"<path d="M7 4.5l12 7.5-12 7.5z"/>"#,
    Stop THIN r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#,
    Minimize HAIR r#"<path d="M0 5.5h10"/>"#,
    Maximize HAIR r#"<rect x="0.5" y="0.5" width="9" height="9" rx="1"/>"#,
    Restore HAIR r#"<rect x="0.5" y="2.5" width="7" height="7" rx="1"/><path d="M2.5 0.5h5a2 2 0 0 1 2 2v5"/>"#,
    CloseWindow HAIR r#"<path d="M0.5 0.5l9 9M9.5 0.5l-9 9"/>"#,
    Play SOLID r#"<path d="M7 4.5v15a1 1 0 0 0 1.5.87l12.5-7.5a1 1 0 0 0 0-1.74L8.5 3.63A1 1 0 0 0 7 4.5z"/>"#,
    Pause SOLID r#"<path d="M7 4h3a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM14 4h3a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z"/>"#,
    Music THIN r#"<path d="M9 18V6l11-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="17.5" cy="16" r="2.5"/>"#,
    Mark MARK r#"<path d="M648 186H530C360 186 222 324 222 494C222 615 300 745 385 745H395L424 665Q428 656 419 651C367 616 336 558 336 494C336 391 414 308 510 308C523 308 535 310 546 312Q554 314 558 305L576 257Q580 246 592 246H623ZM375 803H493C663 803 801 665 801 495C801 374 723 244 638 244H628L599 324Q595 333 604 338C656 373 687 431 687 495C687 598 609 681 513 681C500 681 488 679 477 677Q469 675 465 684L447 732Q443 743 431 743H400Z"/>"#,
    Letters LETTERS r#"<path d="M2.25 4V15M2.25 9.6C2.25 6.6 4.2 5.1 7.2 5.3M9.6 4L14.3 14.4M18.9 4L13.9 15.6C13.1 17.6 12 18.5 9.9 18.4M22.75 4V15M22.75 9.4C22.75 6.6 24.4 5.2 26.7 5.2C29 5.2 30.45 6.6 30.45 9.2V15"/>"#,
    FolderBack FOLDER r#"<path d="M2 4a2 2 0 0 1 2-2h5l2 2.5h9a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/>"#,
    FolderFront FOLDER r#"<path d="M2 8.5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/>"#,
    Sheet SHEET r#"<path d="M4 1h11l8 8v18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V3a2 2 0 0 1 2-2z"/>"#,
    SheetEdge SHEET_EDGE r#"<path d="M4 1h11l8 8v18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V3a2 2 0 0 1 2-2z"/>"#,
    SheetFold SHEET r#"<path d="M15 1v6a2 2 0 0 0 2 2h6z"/>"#,
    ListDim TILE r#"<path d="M10 12h8v5h-8zM10 23h8v5h-8zM10 34h8v5h-8zM10 45h8v5h-8z"/>"#,
    ListTone TILE r#"<path d="M24 13h40v3H24zM24 24h54v3H24zM24 35h34v3H24zM24 46h46v3H24z"/>"#,
    GridDim TILE r#"<path d="M12 29h16v2H12zM44 29h16v2H44zM76 29h16v2H76zM12 53h16v2H12zM44 53h16v2H44zM76 53h16v2H76z"/>"#,
    GridTone TILE r#"<path d="M10 9h20v17H10zM42 9h20v17H42zM74 9h20v17H74zM10 35h20v15H10zM42 35h20v15H42zM74 35h20v15H74z"/>"#,
    ColumnsDim TILE r#"<path d="M35 6h1.5v50H35zM67.5 6h1.5v50h-1.5zM8 13h19v3H8zM8 35h15v3H8zM8 46h18v3H8zM41 13h17v3H41zM41 35h20v3H41zM74 13h20v3H74zM74 24h14v3H74z"/>"#,
    ColumnsTone TILE r#"<path d="M8 24h21v3H8zM41 24h21v3H41z"/>"#,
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
