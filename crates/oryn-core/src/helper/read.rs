use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use serde::de::DeserializeOwned;

use super::{Helpers, Job};
use crate::media::{MediaInfo, MediaProbe, ProbeRouter};
use crate::office::{is_office, OfficeDoc, OfficeReader};

const TO_READ: Duration = Duration::from_secs(20);

impl Helpers {
    fn read<T: DeserializeOwned>(&self, job: Job, file: &Path) -> Result<T> {
        let found = self.start(job, file)?.wait(Some(TO_READ))?;
        Ok(serde_json::from_slice(&found)?)
    }
}

impl OfficeReader for Helpers {
    fn extensions(&self) -> &'static [&'static str] {
        &[]
    }

    fn accepts(&self, ext: &str) -> bool {
        is_office(ext)
    }

    fn read(&self, file: &Path) -> Result<OfficeDoc> {
        self.read(Job::Office, file)
    }
}

impl MediaProbe for Helpers {
    fn accepts(&self, ext: &str) -> bool {
        ProbeRouter::default().accepts(ext)
    }

    fn probe(&self, file: &Path) -> Result<MediaInfo> {
        self.read(Job::Media, file)
    }
}
