use std::io::{BufReader, Read, Seek, SeekFrom};

use anyhow::Result;
use zip::extra_fields::{ExtendedTimestamp, ExtraFieldId};

const HEADER: usize = 46;

pub(super) struct HeaderTimes<R> {
    reader: BufReader<R>,
    at: u64,
}

impl<R: Read + Seek> HeaderTimes<R> {
    pub(super) fn new(mut reader: BufReader<R>) -> Result<Self> {
        let at = reader.seek(SeekFrom::Start(0))?;
        Ok(HeaderTimes { reader, at })
    }

    pub(super) fn modified(&mut self, header_start: u64) -> Result<Option<u32>> {
        self.go_to(header_start)?;
        let header: [u8; HEADER] = self.take()?;
        let length = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
        let mut left = u64::from(length(30));
        self.go_to(self.at + u64::from(length(28)))?;
        while left >= 4 {
            let [id, id_high, len, len_high] = self.take()?;
            let id = u16::from_le_bytes([id, id_high]);
            let len = u16::from_le_bytes([len, len_high]);
            let Some(rest) = (left - 4).checked_sub(u64::from(len)) else {
                break;
            };
            left = rest;
            if id == ExtraFieldId::ExtendedTimestamp.as_u16() && len > 0 {
                self.at += u64::from(len);
                let times = ExtendedTimestamp::try_from_reader(&mut self.reader, len, false)?;
                return Ok(times.mod_time());
            }
            self.go_to(self.at + u64::from(len))?;
        }
        Ok(None)
    }

    fn go_to(&mut self, to: u64) -> Result<()> {
        self.reader.seek_relative(to.wrapping_sub(self.at) as i64)?;
        self.at = to;
        Ok(())
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.reader.read_exact(&mut bytes)?;
        self.at += N as u64;
        Ok(bytes)
    }
}

#[cfg(test)]
#[path = "header_times_tests.rs"]
mod tests;
