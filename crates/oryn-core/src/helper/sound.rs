use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use oryn_words::tr;
use parking_lot::Mutex;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

use super::server::{refuse, Asked};
use super::wire::{self, number, DONE};
use super::{Helper, Helpers, Job};
use crate::plain_error::plain_error;
use crate::preview::extension;

const TICK: Duration = Duration::from_millis(100);
const PLAY: u8 = 1;
const PAUSE: u8 = 2;
const SEEK: u8 = 3;

pub trait Deck {
    fn play(&self);
    fn pause(&self);
    fn seek(&self, to: Duration) -> Result<()>;
    fn position(&self) -> Duration;
    fn is_over(&self) -> bool;
}

pub trait Decks {
    fn open(&self, file: &Path) -> Result<Box<dyn Deck>>;
}

pub struct Speakers;

struct Speaker {
    player: Player,
    _device: MixerDeviceSink,
}

impl Decks for Speakers {
    fn open(&self, file: &Path) -> Result<Box<dyn Deck>> {
        let sound = File::open(file)?;
        let len = sound.metadata()?.len();
        let decoder = Decoder::builder()
            .with_data(BufReader::new(sound))
            .with_byte_len(len)
            .with_seekable(true)
            .with_hint(&extension(file))
            .build()
            .context(tr!("Oryn cannot play this kind of sound"))?;
        let mut device = DeviceSinkBuilder::open_default_sink()
            .context(tr!("There is nothing to play sound with on this computer"))?;
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        player.pause();
        player.append(decoder);
        Ok(Box::new(Speaker {
            player,
            _device: device,
        }))
    }
}

impl Deck for Speaker {
    fn play(&self) {
        self.player.play();
    }

    fn pause(&self) {
        self.player.pause();
    }

    fn seek(&self, to: Duration) -> Result<()> {
        self.player
            .try_seek(to)
            .map_err(|_| anyhow::anyhow!(tr!("This sound can only be played from its beginning")))
    }

    fn position(&self) -> Duration {
        self.player.get_pos()
    }

    fn is_over(&self) -> bool {
        self.player.empty()
    }
}

pub fn serve(decks: &dyn Decks, file: &Path, asked: &Asked, out: &mut dyn Write) -> io::Result<()> {
    let mut deck = match decks.open(file) {
        Ok(deck) => deck,
        Err(why) => return refuse(out, &why),
    };
    let (mut on, mut last) = (false, 0);
    loop {
        let words = match on {
            true => asked.recv_timeout(TICK),
            false => asked.recv().map_err(RecvTimeoutError::from),
        };
        match words.as_deref() {
            Ok(words) => {
                last = number(words, 1).unwrap_or(last);
                let at = number(words, 5).unwrap_or(0);
                if deck.is_over() {
                    deck = match decks.open(file) {
                        Ok(deck) => deck,
                        Err(why) => return refuse(out, &why),
                    };
                }
                match words.first() {
                    Some(&PLAY) => {
                        deck.play();
                        on = true;
                    }
                    Some(&PAUSE) => {
                        deck.pause();
                        on = false;
                    }
                    _ => {
                        let _ = deck.seek(Duration::from_millis(at.into()));
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        let over = deck.is_over();
        on &= !over;
        let at = if over {
            Duration::ZERO
        } else {
            deck.position()
        };
        let told = [last, millis(at)].map(u32::to_le_bytes).concat();
        wire::write(out, DONE, &[&told, &[on.into()]])?;
    }
}

fn millis(at: Duration) -> u32 {
    u32::try_from(at.as_millis()).unwrap_or(u32::MAX)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playing {
    pub on: bool,
    pub at: Duration,
    pub trouble: Option<String>,
}

impl Playing {
    fn start(&mut self) {
        self.on = self.trouble.is_none();
    }
}

pub trait AudioPlayer: Send {
    fn play(&self);
    fn pause(&self);
    fn seek(&self, to: Duration);
    fn playing(&self) -> Playing;
}

pub trait AudioOutput: Send + Sync {
    fn player(&self, file: &Path) -> Box<dyn AudioPlayer>;
}

impl AudioOutput for Helpers {
    fn player(&self, file: &Path) -> Box<dyn AudioPlayer> {
        Box::new(Remote {
            helpers: self.clone(),
            file: file.into(),
            line: Mutex::new(None),
            state: Arc::default(),
        })
    }
}

#[derive(Default)]
struct State {
    playing: Playing,
    last: u32,
}

impl State {
    fn hear(&mut self, words: &[u8]) {
        if number(words, 0) == Some(self.last) {
            let at = number(words, 4).unwrap_or(0);
            self.playing.at = Duration::from_millis(at.into());
            self.playing.on = words.get(8) == Some(&1);
        }
    }

    fn fail(&mut self, why: String) {
        self.playing.on = false;
        self.playing.trouble = Some(why);
    }
}

struct Remote {
    helpers: Helpers,
    file: PathBuf,
    line: Mutex<Option<Arc<Helper>>>,
    state: Arc<Mutex<State>>,
}

impl Remote {
    fn connect(&self) -> io::Result<Arc<Helper>> {
        let helper = Arc::new(self.helpers.start(Job::Sound, &self.file)?);
        let (heard, state) = (helper.clone(), self.state.clone());
        thread::spawn(move || loop {
            match heard.wait(None) {
                Ok(words) => state.lock().hear(&words),
                Err(why) => return state.lock().fail(why.to_string()),
            }
        });
        Ok(helper)
    }

    fn ask(&self, what: u8, at: Duration, change: impl FnOnce(&mut Playing)) {
        let mut state = self.state.lock();
        state.last += 1;
        change(&mut state.playing);
        let number = state.last.to_le_bytes();
        drop(state);
        if let Some(line) = &*self.line.lock() {
            line.ask(&[&[what], &number, &millis(at).to_le_bytes()]);
        }
    }

    fn is_cut(&self) -> bool {
        self.line.lock().is_none() || self.state.lock().playing.trouble.is_some()
    }
}

impl AudioPlayer for Remote {
    fn play(&self) {
        if self.is_cut() {
            self.state.lock().playing.trouble = None;
            match self.connect() {
                Ok(line) => *self.line.lock() = Some(line),
                Err(why) => return self.state.lock().fail(plain_error(&why.to_string())),
            }
            let at = self.playing().at;
            if !at.is_zero() {
                self.seek(at);
            }
        }
        self.ask(PLAY, Duration::ZERO, Playing::start);
    }

    fn pause(&self) {
        self.ask(PAUSE, Duration::ZERO, |playing| playing.on = false);
    }

    fn seek(&self, to: Duration) {
        self.ask(SEEK, to, |playing| playing.at = to);
    }

    fn playing(&self) -> Playing {
        self.state.lock().playing.clone()
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        if let Some(line) = self.line.lock().take() {
            line.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::mpsc::channel;

    use super::*;

    #[derive(Default)]
    struct Fake {
        did: RefCell<Vec<String>>,
        over: Cell<bool>,
        broken: Cell<bool>,
    }

    struct FakeDeck(Rc<Fake>);
    struct FakeDecks(Rc<Fake>);

    impl Decks for FakeDecks {
        fn open(&self, _: &Path) -> Result<Box<dyn Deck>> {
            anyhow::ensure!(!self.0.broken.get(), "no sound (os error 5)");
            self.0.did.borrow_mut().push("open".into());
            Ok(Box::new(FakeDeck(self.0.clone())))
        }
    }

    impl Deck for FakeDeck {
        fn play(&self) {
            self.0.did.borrow_mut().push("play".into());
        }
        fn pause(&self) {
            self.0.did.borrow_mut().push("pause".into());
        }
        fn seek(&self, to: Duration) -> Result<()> {
            self.0.did.borrow_mut().push(format!("seek {to:?}"));
            Ok(())
        }
        fn position(&self) -> Duration {
            Duration::from_millis(1500)
        }
        fn is_over(&self) -> bool {
            self.0.over.get()
        }
    }

    fn words(what: u8, last: u32, at: u32) -> Vec<u8> {
        [&[what][..], &last.to_le_bytes(), &at.to_le_bytes()].concat()
    }

    fn told(fake: &Rc<Fake>, asks: &[Vec<u8>]) -> Vec<wire::Frame> {
        let (ask, asked) = channel();
        asks.iter()
            .for_each(|words| ask.send(words.clone()).unwrap());
        drop(ask);
        let mut out = Vec::new();
        serve(&FakeDecks(fake.clone()), Path::new("a"), &asked, &mut out).unwrap();
        let mut out = &out[..];
        std::iter::from_fn(|| wire::read(&mut out, 100).ok()).collect()
    }

    #[test]
    fn it_does_what_is_asked_and_tells_where_it_is() {
        let fake = Rc::new(Fake::default());
        let asks = [words(SEEK, 1, 700), words(PLAY, 2, 0), words(PAUSE, 3, 0)];
        let told = told(&fake, &asks);
        assert_eq!(*fake.did.borrow(), ["open", "seek 700ms", "play", "pause"]);
        let state = |last: u32, on| {
            let bytes = [last, 1500].map(u32::to_le_bytes).concat();
            (DONE, [bytes, vec![on]].concat())
        };
        assert_eq!(told, [state(1, 0), state(2, 1), state(3, 0)]);
    }

    #[test]
    fn a_sound_that_is_over_starts_again() {
        let fake = Rc::new(Fake::default());
        fake.over.set(true);
        let told = told(&fake, &[words(PLAY, 1, 0)]);
        assert_eq!(*fake.did.borrow(), ["open", "open", "play"]);
        assert_eq!(told, [(DONE, vec![1, 0, 0, 0, 0, 0, 0, 0, 0])]);
    }

    #[test]
    fn what_cannot_be_opened_says_why() {
        let fake = Rc::new(Fake::default());
        fake.broken.set(true);
        let told = told(&fake, &[]);
        assert_eq!(told, [(wire::REFUSED, b"no sound".to_vec())]);
    }

    #[test]
    fn a_report_from_before_the_last_press_is_not_taken() {
        let mut state = State {
            last: 2,
            ..State::default()
        };
        state.playing.at = Duration::from_secs(9);
        state.hear(&[1, 0, 0, 0, 1, 0, 0, 0, 1]);
        assert_eq!(state.playing.at, Duration::from_secs(9));
        state.hear(&[2, 0, 0, 0, 5, 0, 0, 0, 1]);
        assert_eq!(state.playing.at, Duration::from_millis(5));
        assert!(state.playing.on);
        state.fail("gone".into());
        assert!(!state.playing.on);
        state.playing.start();
        assert!(!state.playing.on, "it failed before it could start");
    }

    #[test]
    fn a_program_that_is_not_there_is_a_trouble() {
        let player = AudioOutput::player(&Helpers::new("/no/such/program", 0), Path::new("a"));
        player.seek(Duration::from_secs(1));
        player.play();
        let playing = player.playing();
        assert!(!playing.on && playing.trouble.is_some());
        assert_eq!(playing.at, Duration::from_secs(1));
        player.pause();
    }
}
