use std::path::Path;
use std::thread;
use std::time::Duration;

use anyhow::Result;
use oryn_core::helper::{AudioOutput, AudioPlayer};
use oryn_core::media::frames::VideoFrames;
use oryn_core::media::{MediaInfo, MediaProbe};
use oryn_core::thumbs::Pixels;
use oryn_ui::host::Image;
use oryn_ui::{Contents, Film, Heard, Player, Sound};
use oryn_words::{decimal, tr};

use super::papers::line;

const SIDE: u32 = 1024;
const TAG: usize = 200;

pub fn sound(probe: &dyn MediaProbe, output: &dyn AudioOutput, path: &Path) -> Result<Contents> {
    let info = probe.probe(path)?;
    let facts = facts(&info, false);
    let tag = |tag: Option<String>| tag.map(|tag| line(&tag, TAG));
    let by = [tag(info.tags.artist), tag(info.tags.album)];
    let by: Vec<String> = by.into_iter().flatten().collect();
    Ok(Contents::Sound(Sound {
        title: tag(info.tags.title),
        by: (!by.is_empty()).then(|| by.join(" · ")),
        facts,
        length: info.duration,
        player: Box::new(Speaker(output.player(path))),
    }))
}

pub fn film(probe: &dyn MediaProbe, frames: &dyn VideoFrames, path: &Path) -> Result<Contents> {
    let (info, picture) = thread::scope(|scope| {
        let picture = scope.spawn(|| frames.frame(path, SIDE));
        (probe.probe(path), picture.join().ok().flatten())
    });
    let info = match (info, &picture) {
        (Ok(info), _) => info,
        (Err(_), Some(_)) => MediaInfo::default(),
        (Err(why), None) => return Err(why),
    };
    let size = info.video.as_ref().map(|video| (video.width, video.height));
    Ok(Contents::Film(Film {
        picture: picture.map(image),
        size: size.filter(|&(width, height)| width > 0 && height > 0),
        facts: facts(&info, true),
    }))
}

fn image(frame: Pixels) -> Image {
    Image {
        width: frame.width,
        height: frame.height,
        pixels: frame.rgba.into(),
    }
}

fn facts(info: &MediaInfo, film: bool) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    let mut add = |name: &str, fact: Option<String>| {
        facts.extend(fact.map(|fact| (name.to_owned(), fact)));
    };
    let codec = |codec: &String| (!codec.is_empty()).then(|| line(codec, TAG));
    let (video, audio) = (info.video.as_ref(), info.audio.as_ref());
    if film {
        add(tr!("Length"), info.duration.map(oryn_core::media::clock));
        add(tr!("Video"), video.and_then(|video| codec(&video.codec)));
    }
    add(tr!("Sound"), audio.and_then(|audio| codec(&audio.codec)));
    let rate = audio.and_then(|audio| audio.sample_rate).map(kilohertz);
    add(tr!("Sample rate"), rate);
    let channels = audio.and_then(|audio| audio.channels).map(channels);
    add(tr!("Channels"), channels);
    facts
}

fn kilohertz(rate: u32) -> String {
    let rate = f64::from(rate) / 1000.;
    tr!("{rate} kHz", rate = decimal(rate))
}

fn channels(count: u16) -> String {
    match count {
        1 => tr!("Mono").into(),
        2 => tr!("Stereo").into(),
        count => count.to_string(),
    }
}

struct Speaker(Box<dyn AudioPlayer>);

impl Player for Speaker {
    fn play(&self) {
        self.0.play();
    }

    fn pause(&self) {
        self.0.pause();
    }

    fn seek(&self, to: Duration) {
        self.0.seek(to);
    }

    fn heard(&self) -> Heard {
        let playing = self.0.playing();
        Heard {
            on: playing.on,
            at: playing.at,
            trouble: playing.trouble,
        }
    }
}

#[cfg(test)]
mod tests {
    use oryn_core::media::{AudioStream, Tags, VideoStream};

    use super::super::shed::{DAMAGED, Frames, Log, Output, Probe};
    use super::*;

    fn info() -> MediaInfo {
        MediaInfo {
            duration: Some(Duration::from_secs(95)),
            audio: Some(AudioStream {
                codec: "AAC".into(),
                sample_rate: Some(44_100),
                channels: Some(2),
            }),
            video: Some(VideoStream {
                codec: "H.264".into(),
                width: 1920,
                height: 1080,
            }),
            tags: Tags {
                title: Some("A\nsong".into()),
                artist: Some("Someone".into()),
                album: Some("Songs".into()),
            },
        }
    }

    fn listed(facts: &[(String, String)]) -> Vec<String> {
        let facts = facts.iter();
        facts
            .map(|(name, fact)| format!("{name}: {fact}"))
            .collect()
    }

    #[test]
    fn a_sound_has_its_name_its_facts_and_a_player_that_waits() {
        let log = Log::default();
        let output = Output(log.clone());
        let found = sound(&Probe(Some(info())), &output, Path::new("a.mp3"));
        let Contents::Sound(sound) = found.unwrap() else {
            panic!("no sound");
        };
        assert_eq!(sound.title.as_deref(), Some("A song"));
        assert_eq!(sound.by.as_deref(), Some("Someone · Songs"));
        assert_eq!(sound.length, Some(Duration::from_secs(95)));
        let facts = ["Sound: AAC", "Sample rate: 44.1 kHz", "Channels: Stereo"];
        assert_eq!(listed(&sound.facts), facts);
        assert!(log.lock().unwrap().is_empty());
        sound.player.play();
        sound.player.pause();
        sound.player.seek(Duration::from_secs(2));
        assert_eq!(*log.lock().unwrap(), ["play a.mp3", "pause", "seek 2s"]);
        let heard = sound.player.heard();
        assert_eq!((heard.on, heard.at), (true, Duration::from_secs(3)));
        assert_eq!(heard.trouble.as_deref(), Some("no speakers"));
    }

    #[test]
    fn a_sound_that_says_nothing_about_itself_has_no_facts() {
        let bare = MediaInfo {
            audio: Some(AudioStream::default()),
            ..MediaInfo::default()
        };
        let found = sound(&Probe(Some(bare)), &Output(Log::default()), Path::new("a"));
        let Contents::Sound(sound) = found.unwrap() else {
            panic!("no sound");
        };
        assert!(sound.facts.is_empty() && sound.title.is_none() && sound.by.is_none());
        assert_eq!([1, 6].map(channels), ["Mono", "6"]);
    }

    fn filmed(info: Option<MediaInfo>, frame: Option<(u32, u32)>) -> Result<Film> {
        let found = film(&Probe(info), &Frames(frame), Path::new("a.mp4"))?;
        let Contents::Film(film) = found else {
            panic!("no film");
        };
        Ok(film)
    }

    #[test]
    fn a_film_shows_its_picture_size_and_length() {
        let film = filmed(Some(info()), Some((2, 1))).unwrap();
        let picture = film.picture.unwrap();
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(film.size, Some((1920, 1080)));
        let facts = listed(&film.facts);
        assert_eq!(facts[..2], ["Length: 1:35", "Video: H.264"]);
    }

    #[test]
    fn a_film_needs_a_picture_or_facts() {
        let film = filmed(None, Some((2, 1))).unwrap();
        assert!(film.facts.is_empty() && film.size.is_none());
        assert!(filmed(Some(info()), None).unwrap().picture.is_none());
        assert_eq!(filmed(None, None).unwrap_err().to_string(), DAMAGED);
    }
}
