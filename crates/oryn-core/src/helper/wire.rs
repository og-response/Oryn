use std::io::{self, ErrorKind, Read, Write};

pub const DONE: u8 = 0;
pub const REFUSED: u8 = 1;
pub const MOST_ASKED: u32 = 64;
pub const MOST_ANSWERED: u32 = 160 << 20;

pub type Frame = (u8, Vec<u8>);

pub fn write(out: &mut dyn Write, kind: u8, parts: &[&[u8]]) -> io::Result<()> {
    let len: usize = parts.iter().map(|part| part.len()).sum();
    let len = u32::try_from(len).map_err(|_| ErrorKind::FileTooLarge)?;
    let mut head = [kind, 0, 0, 0, 0];
    head[1..].copy_from_slice(&len.to_le_bytes());
    out.write_all(&head)?;
    for part in parts {
        out.write_all(part)?;
    }
    out.flush()
}

pub fn read(input: &mut dyn Read, most: u32) -> io::Result<Frame> {
    let mut head = [0; 5];
    input.read_exact(&mut head)?;
    let [kind, a, b, c, d] = head;
    let len = u32::from_le_bytes([a, b, c, d]);
    if len > most {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::with_capacity(len as usize);
    input.take(len.into()).read_to_end(&mut bytes)?;
    if bytes.len() < len as usize {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok((kind, bytes))
}

pub fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(four.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_comes_as_it_was_sent() {
        let mut sent = Vec::new();
        write(&mut sent, REFUSED, &[b"no", b" way"]).unwrap();
        write(&mut sent, DONE, &[]).unwrap();
        let mut input = &sent[..];
        assert_eq!(read(&mut input, 6).unwrap(), (REFUSED, b"no way".to_vec()));
        assert_eq!(read(&mut input, 6).unwrap(), (DONE, Vec::new()));
        assert!(read(&mut input, 6).is_err());
    }

    #[test]
    fn a_frame_that_is_cut_or_too_long_is_refused() {
        let mut sent = Vec::new();
        write(&mut sent, DONE, &[b"seven"]).unwrap();
        let kind = |input: &[u8], most| read(&mut &input[..], most).unwrap_err().kind();
        assert_eq!(kind(&sent, 4), ErrorKind::InvalidData);
        assert_eq!(kind(&sent[..7], 99), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn numbers_are_read_only_where_they_are() {
        assert_eq!(number(&[9, 1, 0, 0, 0], 1), Some(1));
        assert_eq!(number(&[9, 1, 0, 0, 0], 2), None);
        assert_eq!(number(&[], usize::MAX), None);
    }
}
