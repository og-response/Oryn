use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use oryn_core::helper::{AudioOutput, Helpers, Job, Trouble};
use oryn_core::media::MediaProbe;
use oryn_core::office::OfficeReader;
use oryn_core::pdf::{PageSize, PdfEngine};

const MEMORY: u64 = 1 << 30;

fn helpers() -> Helpers {
    Helpers::new(env!("CARGO_BIN_EXE_oryn-helper"), MEMORY)
}

fn pdf(dir: &Path, contents: &[(&str, &[u8])]) -> PathBuf {
    let count = contents.len();
    let kids: String = (0..count).map(|i| format!("{} 0 R ", 3 + 2 * i)).collect();
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Kids[{kids}]/Count {count}>>").into_bytes(),
    ];
    for (i, (filter, stream)) in contents.iter().enumerate() {
        let own = 4 + 2 * i;
        objects.push(
            format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents {own} 0 R>>")
                .into_bytes(),
        );
        let head = format!("<<{filter}/Length {}>>\nstream\n", stream.len());
        objects.push([head.as_bytes(), stream, b"\nendstream"].concat());
    }
    let (mut out, mut places) = (b"%PDF-1.4\n".to_vec(), String::new());
    for (i, object) in objects.iter().enumerate() {
        places += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let (start, size) = (out.len(), objects.len() + 1);
    out.extend(format!("xref\n0 {size}\n0000000000 65535 f \n{places}").bytes());
    out.extend(format!("trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF").bytes());
    let path = dir.join("a.pdf");
    std::fs::write(&path, out).unwrap();
    path
}

fn bomb() -> Vec<u8> {
    let (mut packed, zeros) = (
        ZlibEncoder::new(Vec::new(), Compression::fast()),
        vec![b' '; 1 << 20],
    );
    for _ in 0..1536 {
        packed.write_all(&zeros).unwrap();
    }
    packed.finish().unwrap()
}

#[test]
fn a_page_that_needs_too_much_memory_ends_only_its_helper() {
    let dir = tempfile::tempdir().unwrap();
    let square: (&str, &[u8]) = ("", b"0 0 0 rg 0 0 50 50 re f");
    let file = pdf(dir.path(), &[square, ("/Filter/FlateDecode", &bomb())]);
    let document = helpers().open(&file).unwrap();
    let size = PageSize {
        width: 200.,
        height: 100.,
    };
    assert_eq!(document.pages(), [size, size]);
    let black = |index| {
        let page = document.render(index, 200).unwrap();
        assert_eq!((page.width, page.height), (200, 100));
        page.rgba[(99 * 200) * 4..][..4] == [0, 0, 0, 255]
    };
    assert!(black(0));
    let why = document.render(1, 200).unwrap_err().to_string();
    assert!(why.contains("too much memory"), "{why}");
    assert!(black(0), "another helper goes on");
    assert!(document.render(9, 200).is_err());
    document.close();
    assert!(document.render(0, 200).is_err());
    assert!(document.render(0, 200).is_err(), "it stays closed");
}

#[test]
fn closing_ends_a_page_that_is_being_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let slow = "0 0 200 100 re f\n".repeat(3_000_000);
    let file = pdf(dir.path(), &[("", slow.as_bytes())]);
    let document = helpers().open(&file).unwrap();
    let start = Instant::now();
    std::thread::scope(|scope| {
        let drawn = scope.spawn(|| document.render(0, 4000));
        std::thread::sleep(Duration::from_millis(200));
        document.close();
        assert!(drawn.join().unwrap().is_err());
    });
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn documents_and_sounds_are_read_by_a_helper() {
    let dir = tempfile::tempdir().unwrap();
    let letter = dir.path().join("a.rtf");
    std::fs::write(&letter, r"{\rtf1 Hello\par there}").unwrap();
    let helpers = helpers();
    let read = |file: &Path| OfficeReader::read(&helpers, file);
    assert_eq!(read(&letter).unwrap().paragraphs, ["Hello", "there"]);
    assert!(OfficeReader::accepts(&helpers, "docx") && helpers.extensions().is_empty());
    let empty = dir.path().join("a.docx");
    std::fs::write(&empty, "").unwrap();
    assert!(read(&empty).unwrap_err().to_string().contains("damaged"));
    let tone = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media/tone.mp3");
    assert_eq!(helpers.probe(&tone).unwrap().audio.unwrap().codec, "MP3");
    assert!(MediaProbe::accepts(&helpers, "mp3"));
    assert!(helpers.probe(&letter).is_err());
}

#[test]
fn a_program_of_another_version_or_none_says_so() {
    let gone = Helpers::new("/no/such/program", MEMORY);
    assert!(gone.start(Job::Pdf, Path::new("a")).is_err());
    let own = Helpers::here();
    let wrong = own.start(Job::Pdf, Path::new("a")).unwrap();
    assert!(matches!(
        wrong.wait(Some(Duration::from_secs(20))),
        Err(Trouble::Gone(_))
    ));
}

#[cfg(unix)]
#[test]
fn a_helper_that_says_nothing_is_ended() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = |name: &str, does: &str| {
        let program = dir.path().join(name);
        std::fs::write(&program, format!("#!/bin/sh\n{does}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let helper = Helpers::new(program, MEMORY).start(Job::Media, Path::new("a"));
        let why = helper.unwrap().wait(Some(Duration::from_millis(300)));
        why.unwrap_err().to_string()
    };
    assert!(script("slow", "exec sleep 60").contains("too long"));
    assert!(script("old", "exit 3").contains("updated"));
}

#[test]
fn a_sound_that_cannot_be_played_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.mp3");
    std::fs::write(&file, "no sound").unwrap();
    let player = AudioOutput::player(&helpers(), &file);
    for _ in 0..2 {
        player.seek(Duration::from_secs(1));
        player.play();
        let start = Instant::now();
        while player.playing().trouble.is_none() {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        let playing = player.playing();
        assert!(!playing.on && playing.at == Duration::from_secs(1));
        assert_eq!(
            playing.trouble.as_deref(),
            Some("Oryn cannot play this kind of sound")
        );
    }
}
