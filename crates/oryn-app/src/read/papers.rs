use std::path::Path;

use anyhow::Result;
use oryn_core::office::{OfficeDoc, OfficeReader, OfficeSheet, slide_of};
use oryn_ui::{Contents, Paragraph, Sheet};
use oryn_words::tr;

const LONG: usize = 4096;
const CELL: usize = 200;

pub fn paper(reader: &dyn OfficeReader, path: &Path) -> Result<Contents> {
    let OfficeDoc {
        paragraphs,
        sheets,
        truncated,
        ..
    } = reader.read(path)?;
    if !sheets.is_empty() {
        return Ok(Contents::Sheets(sheets.into_iter().map(sheet).collect()));
    }
    let paragraphs = paragraphs.iter().flat_map(|words| paragraph(words));
    Ok(Contents::Paper {
        paragraphs: paragraphs.collect(),
        cut: truncated,
    })
}

fn paragraph(words: &str) -> Vec<Paragraph> {
    if let Some(number) = slide_of(words) {
        let title = tr!("Slide {number}", number = number);
        return vec![Paragraph::Title(title)];
    }
    let words: Vec<char> = words.chars().filter_map(shown).collect();
    let pieces = words.chunks(LONG).map(|piece| piece.iter().collect());
    pieces.map(Paragraph::Text).collect()
}

fn shown(c: char) -> Option<char> {
    match c {
        '\n' => Some(c),
        '\t' => Some(' '),
        c => (!c.is_control()).then_some(c),
    }
}

fn sheet(sheet: OfficeSheet) -> Sheet {
    let row = |row: Vec<String>| row.iter().map(|cell| line(cell, CELL)).collect();
    Sheet {
        name: line(&sheet.name, CELL),
        rows: sheet.rows.into_iter().map(row).collect(),
        cut: sheet.truncated,
    }
}

pub fn line(words: &str, most: usize) -> String {
    let mut shown = words.chars().filter_map(shown);
    let one = |c| if c == '\n' { ' ' } else { c };
    let mut line: String = shown.by_ref().take(most).map(one).collect();
    if shown.next().is_some() {
        line.push('…');
    }
    line
}

#[cfg(test)]
mod tests {
    use super::super::shed::Office;
    use super::*;

    fn read(make: fn() -> OfficeDoc) -> Contents {
        paper(&Office(Some(make)), Path::new("a.docx")).unwrap()
    }

    #[test]
    fn slides_have_titles_and_odd_signs_are_left_out() {
        let found = read(|| {
            let words = ["--- Slide 2 ---", "a\tb\u{7}\nc", "\u{1}", ""];
            OfficeDoc {
                truncated: true,
                ..OfficeDoc::text("pptx", words.map(String::from).to_vec())
            }
        });
        let Contents::Paper { paragraphs, cut } = found else {
            panic!("no paper");
        };
        let right = [
            Paragraph::Title("Slide 2".into()),
            Paragraph::Text("a b\nc".into()),
        ];
        assert_eq!((&paragraphs[..], cut), (&right[..], true));
    }

    #[test]
    fn a_very_long_paragraph_comes_in_pieces() {
        let found = read(|| OfficeDoc::text("docx", vec!["я".repeat(LONG + 1)]));
        let Contents::Paper { paragraphs, cut } = found else {
            panic!("no paper");
        };
        let right = [LONG, 1].map(|count| Paragraph::Text("я".repeat(count)));
        assert_eq!((&paragraphs[..], cut), (&right[..], false));
    }

    #[test]
    fn the_cells_of_a_sheet_are_short_and_on_one_line() {
        let found = read(|| OfficeDoc {
            sheets: vec![OfficeSheet {
                name: "One\n".into(),
                rows: vec![vec!["a\nb".into(), "x".repeat(CELL + 1)]],
                truncated: true,
            }],
            ..OfficeDoc::default()
        });
        let Contents::Sheets(sheets) = found else {
            panic!("no sheets");
        };
        let long = format!("{}…", "x".repeat(CELL));
        let right = Sheet {
            name: "One ".into(),
            rows: vec![vec!["a b".into(), long]],
            cut: true,
        };
        assert_eq!(sheets, [right]);
    }
}
