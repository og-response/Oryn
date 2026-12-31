use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8};
use image::metadata::Orientation;
use image::{ImageDecoder, ImageReader};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Markdown,
    Code(Lang),
    Text,
    Office,
    Audio,
    Video,
    Pdf,
    Binary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    CLike,
    Python,
    Shell,
    Data,
    Markup,
    Sql,
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn kind_of(path: &Path) -> Kind {
    let ext = extension(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg" | "tif" | "tiff"
        | "heic" | "heif" => Kind::Image,
        "md" | "markdown" | "mdx" => Kind::Markdown,
        "rs" | "c" | "h" | "cc" | "cpp" | "hpp" | "cs" | "java" | "kt" | "swift" | "go" | "js"
        | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "dart" | "scala" | "php" | "zig" | "css"
        | "scss" | "less" => Kind::Code(Lang::CLike),
        "py" | "rb" | "pl" | "r" | "lua" | "ex" | "exs" => Kind::Code(Lang::Python),
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" | "cmd" => Kind::Code(Lang::Shell),
        "json" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "env" | "lock" => {
            Kind::Code(Lang::Data)
        }
        "html" | "htm" | "xml" | "svelte" | "vue" | "plist" => Kind::Code(Lang::Markup),
        "sql" => Kind::Code(Lang::Sql),
        "txt" | "log" | "csv" | "tsv" | "rst" | "adoc" | "srt" => Kind::Text,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "opus" | "aiff" => Kind::Audio,
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => Kind::Video,
        "pdf" => Kind::Pdf,
        e if crate::office::is_office(e) => Kind::Office,
        _ if matches!(
            name.as_str(),
            "makefile" | "dockerfile" | "license" | "readme" | ".gitignore" | ".editorconfig"
        ) =>
        {
            Kind::Text
        }
        _ => {
            if looks_text(path) {
                Kind::Text
            } else {
                Kind::Binary
            }
        }
    }
}

pub(crate) const HEAD: u64 = 4096;

pub fn looks_text(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = File::open(path).and_then(|file| file.take(HEAD).read_to_end(&mut head));
    read.is_ok() && is_text(&head)
}

pub fn whole_text(path: &Path) -> std::io::Result<Option<String>> {
    let (mut file, mut bytes) = (File::open(path)?, Vec::new());
    file.by_ref().take(HEAD).read_to_end(&mut bytes)?;
    if !is_text(&bytes) {
        return Ok(None);
    }
    file.read_to_end(&mut bytes)?;
    Ok(Some(decode(bytes)))
}

pub(crate) fn is_text(head: &[u8]) -> bool {
    if Encoding::for_bom(head).is_some() {
        return true;
    }
    let odd = |b: &u8| matches!(b, 0..=6 | 14..=26 | 28..=31);
    !head.contains(&0) && (is_utf8(head) || !head.iter().any(odd))
}

fn is_utf8(head: &[u8]) -> bool {
    std::str::from_utf8(head).map_or_else(|e| e.error_len().is_none(), |_| true)
}

pub fn read_text(path: &Path, max: usize) -> std::io::Result<(String, bool)> {
    let mut file = File::open(path)?;
    let mut buf = Vec::with_capacity(max.min(1 << 20));
    file.by_ref().take(max as u64 + 1).read_to_end(&mut buf)?;
    let truncated = buf.len() > max;
    buf.truncate(max);
    let mut text = decode(buf);
    if truncated {
        while text.ends_with('\u{fffd}') {
            text.pop();
        }
    }
    Ok((text.replace("\r\n", "\n"), truncated))
}

pub fn picture_size(path: &Path) -> Option<(u32, u32)> {
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    use Orientation::{Rotate270, Rotate270FlipH, Rotate90, Rotate90FlipH};
    let lies = matches!(
        decoder.orientation(),
        Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
    );
    Some(if lies {
        (height, width)
    } else {
        (width, height)
    })
}

fn decode(bytes: Vec<u8>) -> String {
    if let Some((encoding, mark)) = Encoding::for_bom(&bytes) {
        let text = encoding.decode_without_bom_handling(&bytes[mark..]).0;
        return text.into_owned();
    }
    String::from_utf8(bytes).unwrap_or_else(|other| {
        let bytes = other.as_bytes();
        let text = guess(bytes).decode_without_bom_handling(bytes).0;
        text.into_owned()
    })
}

pub(crate) fn encoding(bytes: &[u8]) -> (&'static Encoding, usize) {
    Encoding::for_bom(bytes).unwrap_or_else(|| (guess(bytes), 0))
}

fn guess(bytes: &[u8]) -> &'static Encoding {
    let (mut good, mut bad) = (0, 0);
    for chunk in bytes.utf8_chunks() {
        good += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        bad += usize::from(!chunk.invalid().is_empty());
    }
    if is_utf8(bytes) || good > bad {
        return UTF_8;
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    detector.guess(None, Utf8Detection::Deny)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexLine {
    pub offset: u64,
    pub hex: String,
    pub ascii: String,
}

pub fn hex_dump(path: &Path, offset: u64, len: usize) -> std::io::Result<Vec<HexLine>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len];
    let mut read = 0;
    while read < len {
        let n = file.read(&mut buf[read..])?;
        if n == 0 {
            break;
        }
        read += n;
    }
    buf.truncate(read);
    Ok(buf
        .chunks(16)
        .enumerate()
        .map(|(i, chunk)| {
            let mut hex = String::with_capacity(48);
            for (j, b) in chunk.iter().enumerate() {
                if j == 8 {
                    hex.push(' ');
                }
                hex.push_str(&format!("{b:02x} "));
            }
            let ascii = chunk
                .iter()
                .map(|b| {
                    if b.is_ascii_graphic() || *b == b' ' {
                        *b as char
                    } else {
                        '.'
                    }
                })
                .collect();
            HexLine {
                offset: offset + (i * 16) as u64,
                hex: hex.trim_end().to_string(),
                ascii,
            }
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Plain,
    Keyword,
    String,
    Number,
    Comment,
    Punct,
    Type,
}

const CLIKE: &[&str] = &[
    "fn",
    "let",
    "mut",
    "pub",
    "use",
    "mod",
    "struct",
    "enum",
    "impl",
    "trait",
    "match",
    "if",
    "else",
    "for",
    "while",
    "loop",
    "return",
    "break",
    "continue",
    "const",
    "static",
    "async",
    "await",
    "move",
    "where",
    "self",
    "Self",
    "super",
    "crate",
    "as",
    "in",
    "dyn",
    "ref",
    "type",
    "true",
    "false",
    "null",
    "function",
    "var",
    "class",
    "extends",
    "import",
    "export",
    "from",
    "new",
    "this",
    "void",
    "int",
    "char",
    "float",
    "double",
    "bool",
    "string",
    "package",
    "func",
    "interface",
    "private",
    "public",
    "protected",
    "default",
    "case",
    "switch",
    "try",
    "catch",
    "throw",
    "finally",
    "typeof",
    "instanceof",
    "undefined",
    "unsafe",
    "extern",
    "defer",
    "go",
    "chan",
    "nil",
    "goto",
    "do",
    "of",
];

const PYTHON: &[&str] = &[
    "def", "class", "import", "from", "as", "if", "elif", "else", "for", "while", "return",
    "yield", "with", "try", "except", "finally", "raise", "pass", "break", "continue", "lambda",
    "in", "is", "not", "and", "or", "None", "True", "False", "self", "async", "await", "global",
    "end", "do", "then", "local", "function", "require", "module", "nil",
];

const SHELL: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "case", "esac",
    "function", "return", "export", "local", "echo", "set", "unset", "exit", "cd", "source",
];

const SQL: &[&str] = &[
    "select", "from", "where", "insert", "into", "values", "update", "set", "delete", "create",
    "table", "drop", "alter", "and", "or", "not", "null", "join", "left", "right", "inner",
    "outer", "on", "group", "by", "order", "having", "limit", "as", "primary", "key", "index",
];

const DATA: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];

fn keywords(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::CLike => CLIKE,
        Lang::Python => PYTHON,
        Lang::Shell => SHELL,
        Lang::Sql => SQL,
        Lang::Data => DATA,
        Lang::Markup => &[],
    }
}

fn line_comment(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::CLike => &["//"],
        Lang::Python | Lang::Shell | Lang::Data => &["#"],
        Lang::Sql => &["--"],
        Lang::Markup => &[],
    }
}

pub fn highlight(line: &str, lang: Lang, in_block: &mut bool) -> Vec<(Tok, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<(Tok, String)> = Vec::new();
    let mut push = |t: Tok, s: String| match out.last_mut() {
        Some((lt, ls)) if *lt == t => ls.push_str(&s),
        _ => out.push((t, s)),
    };
    let block = match lang {
        Lang::CLike => Some(("/*", "*/")),
        Lang::Markup => Some(("<!--", "-->")),
        _ => None,
    };
    let starts = |i: usize, pat: &str| -> bool {
        let p: Vec<char> = pat.chars().collect();
        chars.len() >= i + p.len() && chars[i..i + p.len()] == p[..]
    };
    let kws = keywords(lang);
    let sql = lang == Lang::Sql;
    let mut first_word = true;
    let mut i = 0;
    while i < chars.len() {
        if *in_block {
            let (_, close) = block.unwrap_or(("", ""));
            let mut j = i;
            while j < chars.len() && !starts(j, close) {
                j += 1;
            }
            if j < chars.len() {
                j += close.chars().count();
                *in_block = false;
            }
            push(Tok::Comment, chars[i..j].iter().collect());
            i = j;
            continue;
        }
        if let Some((open, _)) = block {
            if starts(i, open) {
                *in_block = true;
                let n = open.chars().count();
                push(Tok::Comment, chars[i..i + n].iter().collect());
                i += n;
                continue;
            }
        }
        if line_comment(lang).iter().any(|c| starts(i, c)) {
            push(Tok::Comment, chars[i..].iter().collect());
            break;
        }
        let c = chars[i];
        if c == '"' || c == '\'' || c == '`' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != c {
                if chars[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            push(Tok::String, chars[i..end].iter().collect());
            i = end;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while j < chars.len()
                && (chars[j].is_ascii_alphanumeric() || chars[j] == '.' || chars[j] == '_')
            {
                j += 1;
            }
            push(Tok::Number, chars[i..j].iter().collect());
            i = j;
            continue;
        }
        if c.is_alphabetic() || c == '_' || (lang == Lang::Markup && c == '-') {
            let mut j = i;
            while j < chars.len()
                && (chars[j].is_alphanumeric()
                    || chars[j] == '_'
                    || (lang == Lang::Markup && chars[j] == '-'))
            {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            let probe = if sql {
                word.to_ascii_lowercase()
            } else {
                word.clone()
            };
            let tag = lang == Lang::Markup && i > 0 && (chars[i - 1] == '<' || chars[i - 1] == '/');
            let capital = word.chars().next().is_some_and(char::is_uppercase) && lang != Lang::Data;
            let tok = if kws.contains(&probe.as_str()) || tag {
                Tok::Keyword
            } else if capital
                || lang == Lang::Data
                    && chars.get(j..).is_some_and(|r| {
                        r.iter()
                            .find(|c| !c.is_whitespace())
                            .is_some_and(|c| *c == ':' || *c == '=')
                    })
                    && first_word
            {
                Tok::Type
            } else {
                Tok::Plain
            };
            push(tok, word);
            first_word = false;
            i = j;
            continue;
        }
        let tok = if c.is_ascii_punctuation() {
            Tok::Punct
        } else {
            Tok::Plain
        };
        push(tok, c.to_string());
        i += 1;
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(u8, String),
    Paragraph(String),
    Bullet(usize, String),
    Numbered(usize, String),
    Quote(String),
    Code(String),
    Rule,
}

fn strip_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

pub fn markdown(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut code: Option<Vec<String>> = None;
    let flush = |para: &mut Vec<String>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Paragraph(para.join(" ")));
            para.clear();
        }
    };
    for raw in text.lines() {
        if let Some(lines) = &mut code {
            if raw.trim_start().starts_with("```") || raw.trim_start().starts_with("~~~") {
                out.push(Block::Code(lines.join("\n")));
                code = None;
            } else {
                lines.push(raw.to_string());
            }
            continue;
        }
        let line = raw.trim_end();
        let stripped;
        let line = if line.trim_start().starts_with('<') {
            stripped = strip_tags(line);
            if stripped.is_empty() {
                continue;
            }
            stripped.as_str()
        } else {
            line
        };
        let trimmed = line.trim_start();
        let indent = (line.len() - trimmed.len()) / 2;
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush(&mut para, &mut out);
            code = Some(Vec::new());
        } else if trimmed.is_empty() {
            flush(&mut para, &mut out);
        } else if let Some(level) =
            (1..=6).find(|n| trimmed.starts_with(&"#".repeat(*n)) && trimmed[*n..].starts_with(' '))
        {
            flush(&mut para, &mut out);
            out.push(Block::Heading(
                level as u8,
                trimmed[level + 1..]
                    .trim()
                    .trim_end_matches('#')
                    .trim()
                    .to_string(),
            ));
        } else if matches!(trimmed, "---" | "***" | "___") {
            flush(&mut para, &mut out);
            out.push(Block::Rule);
        } else if let Some(rest) = ["- ", "* ", "+ "]
            .iter()
            .find_map(|m| trimmed.strip_prefix(m))
        {
            flush(&mut para, &mut out);
            let rest = rest
                .strip_prefix("[ ] ")
                .map(|r| format!("\u{2610} {r}"))
                .or_else(|| rest.strip_prefix("[x] ").map(|r| format!("\u{2611} {r}")))
                .unwrap_or_else(|| rest.to_string());
            out.push(Block::Bullet(indent, rest));
        } else if let Some((num, rest)) = trimmed
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            flush(&mut para, &mut out);
            out.push(Block::Numbered(num.parse().unwrap_or(1), rest.to_string()));
        } else if let Some(rest) = trimmed.strip_prefix('>') {
            flush(&mut para, &mut out);
            out.push(Block::Quote(rest.trim().to_string()));
        } else {
            para.push(trimmed.to_string());
        }
    }
    if let Some(lines) = code {
        out.push(Block::Code(lines.join("\n")));
    }
    flush(&mut para, &mut out);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Plain,
    Bold,
    Italic,
    Code,
    Link,
}

pub fn inline(text: &str) -> Vec<(Span, String)> {
    let mut out: Vec<(Span, String)> = Vec::new();
    let mut rest = text;
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut Vec<(Span, String)>| {
        if !plain.is_empty() {
            out.push((Span::Plain, std::mem::take(plain)));
        }
    };
    while let Some(c) = rest.chars().next() {
        let try_wrap = |rest: &str, marker: &str| -> Option<(String, usize)> {
            let inner = rest.strip_prefix(marker)?;
            let end = inner.find(marker)?;
            (end > 0).then(|| (inner[..end].to_string(), marker.len() * 2 + end))
        };
        if let Some((s, n)) = try_wrap(rest, "**").or_else(|| try_wrap(rest, "__")) {
            flush(&mut plain, &mut out);
            out.push((Span::Bold, s));
            rest = &rest[n..];
        } else if let Some((s, n)) = try_wrap(rest, "`") {
            flush(&mut plain, &mut out);
            out.push((Span::Code, s));
            rest = &rest[n..];
        } else if let Some((s, n)) = try_wrap(rest, "*")
            .or_else(|| try_wrap(rest, "_"))
            .filter(|(s, _)| !s.starts_with(' '))
        {
            flush(&mut plain, &mut out);
            out.push((Span::Italic, s));
            rest = &rest[n..];
        } else if c == '[' || rest.starts_with("![") {
            let skip = if c == '!' { 2 } else { 1 };
            let parsed = rest.find("](").and_then(|mid| {
                let close = rest[mid..].find(')')? + mid;
                let label = rest[skip..mid].to_string();
                let label = if skip == 2 {
                    format!("\u{1f5bc} {label}")
                } else {
                    label
                };
                Some((label, close + 1))
            });
            match parsed {
                Some((label, n)) => {
                    flush(&mut plain, &mut out);
                    out.push((Span::Link, label));
                    rest = &rest[n..];
                }
                None => {
                    plain.push(c);
                    rest = &rest[1..];
                }
            }
        } else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    flush(&mut plain, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture_batch::samples::photo;

    #[test]
    fn a_text_is_decoded_from_what_its_bytes_are() {
        assert_eq!(decode("щит".into()), "щит");
        assert_eq!(decode(b"\xef\xbb\xbfab".to_vec()), "ab");
        assert_eq!(decode(b"\xff\xfea\0b\0".to_vec()), "ab");
        assert_eq!(decode(b"ab\xd1".to_vec()), "ab\u{fffd}");
        let old = b"\xcf\xf0\xe8\xe2\xe5\xf2, \xec\xe8\xf0".to_vec();
        assert_eq!(decode(old), "Привет, мир");
    }

    #[test]
    fn detects_kinds() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        assert_eq!(kind_of(&t.join("a.PNG")), Kind::Image);
        assert_eq!(kind_of(&t.join("a.rs")), Kind::Code(Lang::CLike));
        assert_eq!(kind_of(&t.join("README.md")), Kind::Markdown);
        assert_eq!(kind_of(&t.join("a.mp3")), Kind::Audio);
        assert_eq!(kind_of(&t.join("Makefile")), Kind::Text);
        std::fs::write(t.join("plain"), "hello\n").unwrap();
        std::fs::write(t.join("blob"), [0u8, 159, 146, 150]).unwrap();
        assert_eq!(kind_of(&t.join("plain")), Kind::Text);
        assert_eq!(kind_of(&t.join("blob")), Kind::Binary);
    }

    #[test]
    fn reads_truncated_text_and_hex() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("t");
        std::fs::write(&p, "a\r\nb\u{e9}cdefghijklmnopqrstuvwxyz").unwrap();
        let (text, cut) = read_text(&p, 5).unwrap();
        assert!(cut);
        assert_eq!(text, "a\nb");
        assert_eq!(read_text(&p, 6).unwrap().0, "a\nb\u{e9}");
        let (all, cut) = read_text(&p, 1000).unwrap();
        assert!(!cut && all.ends_with("xyz"));
        let lines = hex_dump(&p, 0, 20).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].hex.starts_with("61 0d 0a 62"));
        assert_eq!(lines[0].ascii.chars().next(), Some('a'));
        assert_eq!(lines[0].ascii.chars().nth(1), Some('.'));
        assert_eq!(lines[1].offset, 16);
        assert_eq!(hex_dump(&p, 1000, 16).unwrap().len(), 0);
    }

    #[test]
    fn reads_text_in_other_encodings() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("notes");
        let read = |bytes: &[u8], max| {
            std::fs::write(&p, bytes).unwrap();
            assert_eq!(kind_of(&p), Kind::Text, "{bytes:?}");
            read_text(&p, max).unwrap().0
        };
        let russian = "Съешь ещё этих мягких булок, да выпей чаю.\r\nВот и всё";
        let right = russian.replace("\r\n", "\n");
        let (old, _, lost) = encoding_rs::WINDOWS_1251.encode(russian);
        assert!(!lost);
        assert_eq!(read(&old, 1000), right);
        assert_eq!(read(&encoding_rs::KOI8_R.encode(russian).0, 1000), right);
        assert_eq!(
            read(b"caf\xe9 cr\xe8me br\xfbl\xe9e", 1000),
            "café crème brûlée"
        );
        let units = russian.encode_utf16();
        let little: Vec<u8> = [0xfeff]
            .into_iter()
            .chain(units.clone())
            .flat_map(u16::to_le_bytes)
            .collect();
        let big: Vec<u8> = [0xfeff]
            .into_iter()
            .chain(units)
            .flat_map(u16::to_be_bytes)
            .collect();
        assert_eq!(read(&little, 1000), right);
        assert_eq!(read(&big, 1000), right);
        assert_eq!(read(&little, 13), "Съешь", "cut in a character");
        assert_eq!(read(b"\xef\xbb\xbfmarked", 1000), "marked");
        let mut broken = russian.as_bytes().to_vec();
        broken.push(0xff);
        assert_eq!(read(&broken, 1000), format!("{right}\u{fffd}"));
        assert_eq!(read(b"", 1000), "");
    }

    #[test]
    fn a_photo_has_the_size_that_it_has_the_right_way_up() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("a.jpg");
        for orientation in 1..=8 {
            std::fs::write(&p, photo(30, 20, orientation)).unwrap();
            let right = if orientation < 5 { (30, 20) } else { (20, 30) };
            assert_eq!(picture_size(&p), Some(right), "{orientation}");
        }
        std::fs::write(&p, "no picture").unwrap();
        assert_eq!(picture_size(&p), None);
    }

    #[test]
    fn highlights_code() {
        let mut block = false;
        let toks = highlight("let x = \"hi\"; // note", Lang::CLike, &mut block);
        assert_eq!(toks[0], (Tok::Keyword, "let".into()));
        assert!(toks.contains(&(Tok::String, "\"hi\"".into())));
        assert_eq!(toks.last().unwrap(), &(Tok::Comment, "// note".into()));
        let toks = highlight("a /* open", Lang::CLike, &mut block);
        assert!(block);
        assert_eq!(toks.last().unwrap().0, Tok::Comment);
        let toks = highlight("still */ 42", Lang::CLike, &mut block);
        assert!(!block);
        assert_eq!(toks.last().unwrap(), &(Tok::Number, "42".into()));
        let toks = highlight("name = \"oryn\"", Lang::Data, &mut false);
        assert_eq!(toks[0], (Tok::Type, "name".into()));
        let toks = highlight("SELECT id FROM t", Lang::Sql, &mut false);
        assert_eq!(toks[0].0, Tok::Keyword);
    }

    #[test]
    fn parses_markdown() {
        assert_eq!(
            markdown("<p align=\"center\">Hi <b>there</b></p>\n<br/>"),
            vec![Block::Paragraph("Hi there".into())]
        );
        assert_eq!(
            inline("![logo](a.png)"),
            vec![(Span::Link, "\u{1f5bc} logo".into())]
        );
        let md = "# Title\n\nSome **bold** and `code`.\nMore text.\n\n- one\n  - nested\n- [x] done\n1. first\n> quote\n\n```rust\nfn x() {}\n```\n---\n";
        let b = markdown(md);
        assert_eq!(b[0], Block::Heading(1, "Title".into()));
        assert_eq!(
            b[1],
            Block::Paragraph("Some **bold** and `code`. More text.".into())
        );
        assert_eq!(b[2], Block::Bullet(0, "one".into()));
        assert_eq!(b[3], Block::Bullet(1, "nested".into()));
        assert_eq!(b[4], Block::Bullet(0, "\u{2611} done".into()));
        assert_eq!(b[5], Block::Numbered(1, "first".into()));
        assert_eq!(b[6], Block::Quote("quote".into()));
        assert_eq!(b[7], Block::Code("fn x() {}".into()));
        assert_eq!(b[8], Block::Rule);
        let spans = inline("a **b** `c` *d* [e](http://x) f");
        assert_eq!(
            spans,
            vec![
                (Span::Plain, "a ".into()),
                (Span::Bold, "b".into()),
                (Span::Plain, " ".into()),
                (Span::Code, "c".into()),
                (Span::Plain, " ".into()),
                (Span::Italic, "d".into()),
                (Span::Plain, " ".into()),
                (Span::Link, "e".into()),
                (Span::Plain, " f".into()),
            ]
        );
    }
}
