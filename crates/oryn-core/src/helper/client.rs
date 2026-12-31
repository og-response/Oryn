use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use oryn_words::{tr, Language};
use parking_lot::Mutex;

use super::wire::{self, Frame, DONE, MOST_ANSWERED};
use super::{Job, ASKED, VERSION, WRONG_VERSION};

const MEMORY: u64 = 2 << 30;
const OWN: &str = "/proc/self/exe";

#[derive(Clone, Debug)]
pub struct Helpers {
    program: PathBuf,
    memory: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Refused(String),
    Gone(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Trouble::Refused(why) | Trouble::Gone(why)) = self;
        f.write_str(why)
    }
}

impl std::error::Error for Trouble {}

impl Helpers {
    pub fn new(program: impl Into<PathBuf>, memory: u64) -> Helpers {
        Helpers {
            program: program.into(),
            memory,
        }
    }

    pub fn here() -> Helpers {
        let own = Path::new(OWN);
        let program = match cfg!(target_os = "linux") && own.exists() {
            true => own.into(),
            false => std::env::current_exe().unwrap_or_default(),
        };
        Helpers::new(program, MEMORY)
    }

    pub fn start(&self, job: Job, file: &Path) -> io::Result<Helper> {
        let mut command = Command::new(&self.program);
        command
            .args([ASKED, VERSION, Language::spoken().code()])
            .args([&self.memory.to_string(), job.name()])
            .arg(file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let input = child.stdin.take();
        let answers = child.stdout.take().map(listen);
        Ok(Helper {
            child: Mutex::new(child),
            input: Mutex::new(input),
            answers: Mutex::new(answers),
        })
    }
}

fn listen(mut from: impl Read + Send + 'static) -> Receiver<Frame> {
    let (tell, told) = sync_channel(1);
    thread::spawn(move || {
        while let Ok(frame) = wire::read(&mut from, MOST_ANSWERED) {
            if tell.send(frame).is_err() {
                break;
            }
        }
    });
    told
}

pub struct Helper {
    child: Mutex<Child>,
    input: Mutex<Option<ChildStdin>>,
    answers: Mutex<Option<Receiver<Frame>>>,
}

impl Helper {
    pub fn ask(&self, parts: &[&[u8]]) {
        if let Some(input) = &mut *self.input.lock() {
            let _ = wire::write(input, DONE, parts);
        }
    }

    pub fn wait(&self, most: Option<Duration>) -> Result<Vec<u8>, Trouble> {
        let answers = self.answers.lock();
        let answer = match (&*answers, most) {
            (Some(answers), Some(most)) => answers.recv_timeout(most),
            (Some(answers), None) => answers.recv().map_err(RecvTimeoutError::from),
            (None, _) => Err(RecvTimeoutError::Disconnected),
        };
        match answer {
            Ok((DONE, found)) => Ok(found),
            Ok((_, why)) => Err(Trouble::Refused(String::from_utf8_lossy(&why).into())),
            Err(RecvTimeoutError::Timeout) => {
                self.stop();
                Err(Trouble::Gone(
                    tr!("This file takes too long to read").into(),
                ))
            }
            Err(RecvTimeoutError::Disconnected) => Err(Trouble::Gone(self.why_gone().into())),
        }
    }

    fn why_gone(&self) -> &'static str {
        let ended = self.child.lock().wait();
        match ended.ok().and_then(|status| status.code()) {
            Some(WRONG_VERSION) => tr!("Oryn was updated. Restart it to see this file."),
            _ => tr!("This file cannot be shown. It is damaged, or needs too much memory."),
        }
    }

    pub fn stop(&self) {
        let mut child = self.child.lock();
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.stop();
    }
}
