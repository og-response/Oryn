use std::fs;
use std::path::Path;

use super::{FrameRequest, FrameSource, VideoFrames};
use crate::thumbs::{Cache, Key, Pixels};

pub struct FrameStore {
    source: Box<dyn FrameSource>,
    kept: Cache,
}

impl FrameStore {
    pub fn new(source: Box<dyn FrameSource>, kept: Cache) -> Self {
        Self { source, kept }
    }

    fn make(&self, video: &Path, side: u32) -> Option<Vec<u8>> {
        let out = self.kept.room().ok()?;
        let request = FrameRequest {
            video: video.into(),
            out,
            size: side,
        };
        let made = self.source.render(&request);
        let png = made.and_then(|made| fs::read(made).ok());
        let _ = fs::remove_file(&request.out);
        png
    }
}

impl VideoFrames for FrameStore {
    fn frame(&self, video: &Path, side: u32) -> Option<Pixels> {
        let video = fs::canonicalize(video).ok()?;
        let key = Key::of(&video, (side, side)).ok()?;
        let found = self.kept.get(&key).and_then(|png| Pixels::unpack(&png));
        if found.is_some() || !video.is_file() {
            return found;
        }
        let png = self.make(&video, side)?;
        let made = Pixels::unpack(&png)?;
        let _ = self.kept.put(&key, &png);
        Some(made)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];

    struct Writes {
        calls: Arc<AtomicUsize>,
        elsewhere: Option<PathBuf>,
        picture: Vec<u8>,
    }

    impl FrameSource for Writes {
        fn render(&self, request: &FrameRequest) -> Option<PathBuf> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            assert!(request.video.is_absolute());
            let out = self.elsewhere.as_ref().unwrap_or(&request.out);
            fs::write(out, &self.picture).ok()?;
            Some(out.clone())
        }
    }

    struct Room {
        dir: tempfile::TempDir,
        calls: Arc<AtomicUsize>,
    }

    impl Room {
        fn new() -> Room {
            Room {
                dir: tempfile::tempdir().unwrap(),
                calls: Arc::default(),
            }
        }

        fn video(&self, words: &str) -> PathBuf {
            let video = self.dir.path().join("a.mp4");
            fs::write(&video, words).unwrap();
            video
        }

        fn store(&self, picture: Vec<u8>, elsewhere: Option<PathBuf>) -> FrameStore {
            let source = Writes {
                calls: self.calls.clone(),
                elsewhere,
                picture,
            };
            let kept = Cache::new(self.dir.path().join("kept"), 1 << 20);
            FrameStore::new(Box::new(source), kept)
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }

        fn kept(&self) -> usize {
            fs::read_dir(self.dir.path().join("kept")).unwrap().count()
        }
    }

    fn png() -> Vec<u8> {
        Pixels::pack(1, 1, &RED).unwrap()
    }

    #[test]
    fn a_frame_is_made_once_until_the_video_changes() {
        let room = Room::new();
        let (video, store) = (room.video("video"), room.store(png(), None));
        for _ in 0..2 {
            assert_eq!(store.frame(&video, 512).unwrap().rgba, RED);
        }
        assert_eq!((room.calls(), room.kept()), (1, 1));
        room.video("a longer video");
        assert!(store.frame(&video, 512).is_some());
        assert_eq!((room.calls(), room.kept()), (2, 2));
    }

    #[test]
    fn a_frame_that_another_program_keeps_stays_there() {
        let room = Room::new();
        let theirs = room.dir.path().join("theirs.png");
        let store = room.store(png(), Some(theirs.clone()));
        assert!(store.frame(&room.video("video"), 512).is_some());
        assert!(theirs.exists());
    }

    #[test]
    fn what_is_no_picture_or_no_video_gives_no_frame() {
        let room = Room::new();
        let store = room.store(b"no picture".to_vec(), None);
        assert_eq!(store.frame(&room.video("video"), 64), None);
        assert_eq!((room.calls(), room.kept()), (1, 0));
        assert_eq!(store.frame(&room.dir.path().join("gone.mp4"), 64), None);
        assert_eq!(store.frame(room.dir.path(), 64), None);
        assert_eq!(room.calls(), 1);
    }
}
