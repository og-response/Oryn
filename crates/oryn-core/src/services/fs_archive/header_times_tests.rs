use std::io::{BufReader, Cursor, Write};

use zip::write::{ExtendedFileOptions, FileOptions, SimpleFileOptions};
use zip::{ZipArchive, ZipWriter};

use super::*;

fn times(archive: Vec<u8>) -> Vec<Option<u32>> {
    let archive = ZipArchive::new(BufReader::new(Cursor::new(archive))).unwrap();
    let headers: Vec<u64> = (0..archive.len())
        .map(|at| archive.by_index_data(at).unwrap().central_header_start())
        .collect();
    let mut times = HeaderTimes::new(archive.into_inner()).unwrap();
    headers
        .into_iter()
        .rev()
        .map(|header| times.modified(header).unwrap())
        .collect()
}

fn options(fields: &[(u16, &[u8])]) -> FileOptions<'static, 'static, ExtendedFileOptions> {
    let mut options = FileOptions::<ExtendedFileOptions>::default();
    for (id, data) in fields {
        options.add_extra_data(*id, *data, true).unwrap();
    }
    options
}

#[test]
fn it_finds_the_exact_time_among_the_other_fields() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let exact = [1, 0x78, 0x56, 0x34, 0x12];
    zip.start_file("after", options(&[(0xbeef, b"abc"), (0x5455, &exact)]))
        .unwrap();
    zip.write_all(b"text").unwrap();
    zip.start_file("other", options(&[(0xbeef, b"abc")]))
        .unwrap();
    zip.start_file("plain", SimpleFileOptions::default())
        .unwrap();
    zip.start_file("without", options(&[(0x5455, &[0])]))
        .unwrap();
    let archive = zip.finish().unwrap().into_inner();

    assert_eq!(times(archive), [None, None, None, Some(0x1234_5678)]);
}

#[test]
fn a_field_longer_than_the_rest_is_left_alone() {
    let mut header = vec![0; HEADER];
    header[28] = 1;
    header[30] = 6;
    header.extend(b"n");
    header.extend([0x55, 0x54, 9, 0, 1, 1]);

    let mut times = HeaderTimes::new(BufReader::new(Cursor::new(header))).unwrap();

    assert_eq!(times.modified(0).unwrap(), None);
    assert!(times.modified(40).is_err());
}
