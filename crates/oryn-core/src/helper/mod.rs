mod client;
mod limit;
mod pdf;
mod read;
mod server;
mod sound;
mod wire;

use std::ffi::OsString;
use std::path::PathBuf;

use oryn_words::Language;

pub use client::{Helper, Helpers, Trouble};
pub use sound::{AudioOutput, AudioPlayer, Playing};

const ASKED: &str = "--oryn-helper";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const WRONG_VERSION: i32 = 3;
const WRONG_WORDS: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Pdf,
    Office,
    Media,
    Sound,
}

impl Job {
    const ALL: [Job; 4] = [Job::Pdf, Job::Office, Job::Media, Job::Sound];

    fn name(self) -> &'static str {
        match self {
            Job::Pdf => "pdf",
            Job::Office => "office",
            Job::Media => "media",
            Job::Sound => "sound",
        }
    }
}

pub fn serve(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    let mut args = args.into_iter();
    if args.next()? != ASKED {
        return None;
    }
    if args.next()? != VERSION {
        return Some(WRONG_VERSION);
    }
    let Some((memory, job, file)) = order(args) else {
        return Some(WRONG_WORDS);
    };
    limit::memory(memory);
    server::run(std::io::stdin(), std::io::stdout(), move |asked, out| {
        server::work(job, &file, asked, out)
    });
    Some(0)
}

fn order(mut args: impl Iterator<Item = OsString>) -> Option<(u64, Job, PathBuf)> {
    Language::of_code(args.next()?.to_str()?)?.speak();
    let memory = args.next()?.to_str()?.parse().ok()?;
    let name = args.next()?;
    let job = Job::ALL.into_iter().find(|job| name == job.name())?;
    Some((memory, job, args.next()?.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_a_whole_order_of_the_same_version_is_taken() {
        assert_eq!(serve(args(&[])), None);
        assert_eq!(serve(args(&["/home/me"])), None);
        assert_eq!(serve(args(&[ASKED, "0.0.1"])), Some(WRONG_VERSION));
        assert_eq!(serve(args(&[ASKED, VERSION])), Some(WRONG_WORDS));
        for wrong in [
            ["xx", "9", "pdf", "/a"],
            ["en", "much", "pdf", "/a"],
            ["en", "9", "exe", "/a"],
        ] {
            let words = [&[ASKED, VERSION], &wrong[..]].concat();
            assert_eq!(serve(args(&words)), Some(WRONG_WORDS), "{wrong:?}");
        }
    }

    #[test]
    fn every_job_is_known_by_its_name() {
        for job in Job::ALL {
            let order = order(args(&["en", "9", job.name(), "/a"]).into_iter());
            assert_eq!(order, Some((9, job, PathBuf::from("/a"))));
        }
    }
}
