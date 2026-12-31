use std::io::{self, Read, Take};

use oryn_words::tr;

pub(crate) struct Exactly<R>(Take<R>);

impl<R: Read> Exactly<R> {
    pub fn new(from: R, size: u64) -> Exactly<R> {
        Exactly(from.take(size))
    }
}

impl<R: Read> Read for Exactly<R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let count = self.0.read(bytes)?;
        if count == 0 && !bytes.is_empty() && self.0.limit() > 0 {
            return Err(io::Error::other(tr!(
                "a file in it was cut while it was read"
            )));
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_grows_gives_what_it_had_and_one_that_was_cut_fails() {
        let read = |size| {
            let mut out = Vec::new();
            let done = Exactly::new(&b"abcd"[..], size).read_to_end(&mut out);
            done.map(|_| out).map_err(|error| error.to_string())
        };
        assert_eq!(read(4), Ok(b"abcd".to_vec()));
        assert_eq!(read(2), Ok(b"ab".to_vec()));
        assert_eq!(read(0), Ok(Vec::new()));
        let cut = "a file in it was cut while it was read";
        assert_eq!(read(5), Err(cut.to_string()));
    }
}
