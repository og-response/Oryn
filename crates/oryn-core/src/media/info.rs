use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub duration: Option<Duration>,
    pub audio: Option<AudioStream>,
    pub video: Option<VideoStream>,
    pub tags: Tags,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioStream {
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VideoStream {
    pub codec: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

impl MediaInfo {
    pub fn merge(mut self, other: MediaInfo) -> MediaInfo {
        self.duration = self.duration.or(other.duration);
        self.audio = self.audio.or(other.audio);
        self.video = self.video.or(other.video);
        self.tags.title = self.tags.title.or(other.tags.title);
        self.tags.artist = self.tags.artist.or(other.tags.artist);
        self.tags.album = self.tags.album.or(other.tags.album);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_known_values_first() {
        let a = MediaInfo {
            duration: Some(Duration::from_secs(1)),
            ..Default::default()
        };
        let b = MediaInfo {
            duration: Some(Duration::from_secs(9)),
            tags: Tags {
                title: Some("Song".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let m = a.merge(b);
        assert_eq!(m.duration, Some(Duration::from_secs(1)));
        assert_eq!(m.tags.title.as_deref(), Some("Song"));
    }
}
