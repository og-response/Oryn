use std::sync::Arc;
use std::time::Duration;

use organza::Image;

use crate::contents::{Contents, Heard, Pages, Player};

pub fn held<K: Send + Sync + 'static>(contents: Contents, kept: K) -> Contents {
    match contents {
        Contents::Pages(inner) => Contents::Pages(Arc::new(Held { inner, _kept: kept })),
        Contents::Sound(mut sound) => {
            sound.player = Box::new(Held {
                inner: sound.player,
                _kept: kept,
            });
            Contents::Sound(sound)
        }
        whole => whole,
    }
}

struct Held<T, K> {
    inner: T,
    _kept: K,
}

impl<K: Send + Sync> Pages for Held<Arc<dyn Pages>, K> {
    fn sizes(&self) -> &[(f32, f32)] {
        self.inner.sizes()
    }

    fn draw(&self, page: usize, width: u32) -> Result<Image, String> {
        self.inner.draw(page, width)
    }

    fn close(&self) {
        self.inner.close();
    }
}

impl<K: Send> Player for Held<Box<dyn Player>, K> {
    fn play(&self) {
        self.inner.play();
    }

    fn pause(&self) {
        self.inner.pause();
    }

    fn seek(&self, to: Duration) {
        self.inner.seek(to);
    }

    fn heard(&self) -> Heard {
        self.inner.heard()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::contents::Sound;

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<String>>>);

    impl Log {
        fn note(&self, words: impl Into<String>) {
            self.0.lock().unwrap().push(words.into());
        }

        fn words(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    struct Kept(Log);

    impl Drop for Kept {
        fn drop(&mut self) {
            self.0.note("gone");
        }
    }

    impl Player for Kept {
        fn play(&self) {
            self.0.note("play");
        }

        fn pause(&self) {
            self.0.note("pause");
        }

        fn seek(&self, to: Duration) {
            self.0.note(format!("seek {to:?}"));
        }

        fn heard(&self) -> Heard {
            Heard {
                on: true,
                ..Heard::default()
            }
        }
    }

    #[test]
    fn a_sound_keeps_its_file_until_its_player_has_ended() {
        let (player, file) = (Log::default(), Log::default());
        let sound = Contents::Sound(Sound {
            title: None,
            by: None,
            facts: Vec::new(),
            length: None,
            player: Box::new(Kept(player.clone())),
        });
        let Contents::Sound(sound) = held(sound, Kept(file.clone())) else {
            panic!("it is no sound any more");
        };
        sound.player.play();
        sound.player.pause();
        sound.player.seek(Duration::from_secs(1));
        assert!(sound.player.heard().on);
        assert_eq!(player.words(), ["play", "pause", "seek 1s"]);
        assert!(file.words().is_empty());
        drop(sound);
        assert_eq!(file.words(), ["gone"]);
    }

    #[test]
    fn what_is_whole_does_not_need_its_file() {
        let file = Log::default();
        let paper = Contents::Paper {
            paragraphs: Vec::new(),
            cut: false,
        };
        let paper = held(paper, Kept(file.clone()));
        assert!(matches!(paper, Contents::Paper { .. }));
        assert_eq!(file.words(), ["gone"]);
    }
}
