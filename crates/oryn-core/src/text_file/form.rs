use std::borrow::Cow;

use encoding_rs::{EncoderResult, Encoding, UTF_16BE, UTF_16LE, UTF_8};

use crate::preview;

const NATIVE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

pub(super) struct Form {
    encoding: &'static Encoding,
    mark: Vec<u8>,
    end: &'static str,
}

impl Form {
    pub fn of(bytes: &[u8]) -> Option<(Form, String)> {
        let (encoding, mark) = preview::encoding(bytes);
        let mut form = Form {
            encoding,
            mark: bytes[..mark].to_vec(),
            end: NATIVE,
        };
        let whole = form.read(bytes)?;
        form.end = usual_end(&whole);
        let text = with_line_feeds(&whole).into_owned();
        let same = form.write(&text, Some(bytes)).is_ok_and(|b| b == bytes);
        same.then_some((form, text))
    }

    pub fn encoding(&self) -> &'static str {
        self.encoding.name()
    }

    pub fn write(&self, text: &str, before: Option<&[u8]>) -> Result<Vec<u8>, char> {
        let text = with_line_feeds(text);
        let before = before
            .and_then(|bytes| self.read(bytes))
            .unwrap_or_default();
        self.encode(&with_ends(&text, &before, self.end))
    }

    pub fn read<'a>(&self, bytes: &'a [u8]) -> Option<Cow<'a, str>> {
        let bytes = bytes.strip_prefix(self.mark.as_slice())?;
        self.encoding
            .decode_without_bom_handling_and_without_replacement(bytes)
    }

    pub fn encode(&self, text: &str) -> Result<Vec<u8>, char> {
        let mut bytes = Vec::with_capacity(self.mark.len() + text.len());
        bytes.extend(&self.mark);
        if self.encoding == UTF_8 {
            bytes.extend(text.as_bytes());
        } else if self.encoding == UTF_16LE {
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        } else if self.encoding == UTF_16BE {
            bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        } else {
            self.encode_old(text, &mut bytes)?;
        }
        Ok(bytes)
    }

    fn encode_old(&self, mut text: &str, bytes: &mut Vec<u8>) -> Result<(), char> {
        let mut encoder = self.encoding.new_encoder();
        loop {
            let room = encoder.max_buffer_length_from_utf8_without_replacement(text.len());
            bytes.reserve(room.unwrap_or(text.len()));
            let (result, read) =
                encoder.encode_from_utf8_to_vec_without_replacement(text, bytes, true);
            text = &text[read..];
            match result {
                EncoderResult::InputEmpty => return Ok(()),
                EncoderResult::OutputFull => {}
                EncoderResult::Unmappable(letter) => return Err(letter),
            }
        }
    }
}

fn with_line_feeds(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n").into()
    } else {
        text.into()
    }
}

fn lines(text: &str) -> impl Iterator<Item = (&str, &'static str)> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest.take()?;
        let Some(at) = text.find(['\r', '\n']) else {
            return Some((text, ""));
        };
        let (line, after) = text.split_at(at);
        let end = ["\r\n", "\r", "\n"]
            .into_iter()
            .find(|end| after.starts_with(end))?;
        rest = Some(&after[end.len()..]);
        Some((line, end))
    })
}

fn usual_end(text: &str) -> &'static str {
    let count = |end| lines(text).filter(|line| line.1 == end).count();
    let ends = ["\r", "\r\n", "\n"].map(|end| (count(end), end));
    match ends.into_iter().max_by_key(|&(count, _)| count) {
        Some((1.., end)) => end,
        _ => NATIVE,
    }
}

fn with_ends(text: &str, before: &str, usual: &'static str) -> String {
    let before: Vec<_> = lines(before).collect();
    let mut now: Vec<_> = lines(text).collect();
    let most = now.len().min(before.len());
    let same = |(a, b): &(&(&str, &str), &(&str, &str))| a.0 == b.0;
    let first = now.iter().zip(&before).take_while(same).count();
    let last = now.iter().rev().zip(before.iter().rev());
    let last = last.take(most - first).take_while(same).count();
    let (count, shift) = (now.len(), before.len() as isize - now.len() as isize);
    let mut out = String::with_capacity(text.len() + count);
    for (at, line) in now.iter_mut().enumerate() {
        let twin = match at {
            _ if at < first => before.get(at),
            _ if at >= count - last => before.get(at.wrapping_add_signed(shift)),
            _ => None,
        };
        out.push_str(line.0);
        if at + 1 < count {
            let end = twin.map(|twin| twin.1).filter(|end| !end.is_empty());
            out.push_str(end.unwrap_or(usual));
        }
    }
    out
}
