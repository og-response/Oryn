use std::collections::{BTreeMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{io, thread};

use super::past::History;
use super::queue::{Queue, Turn};
use super::reach::{Disks, Reach};
use super::unfinished::Notes;
use super::{Answers, Desk, News, Task, locked, says, why};
use crate::host::{Archives, KeepTags, Parts, Permit, Seals, Utilities};
use crate::{Choice, Outcome};
use oryn_words::{later, number, tr, translated};

const HANDS: usize = 64;
const PARTING: Duration = Duration::from_secs(3);
const BROKEN: &str = later!("It was not finished, as something in Oryn went wrong");
const UNFINISHED: &str = later!("The last thing is still being done. Stop ends it");

type Tell = dyn Fn(News) + Send + Sync;

pub struct Worker {
    crew: Arc<Crew>,
    answers: Sender<Option<Vec<Choice>>>,
}

#[derive(Default)]
pub struct Tools {
    pub permit: Option<Permit>,
    pub tags: Option<Arc<dyn KeepTags>>,
    pub archives: Option<Arc<dyn Archives>>,
    pub utilities: Option<Arc<dyn Utilities>>,
    pub seals: Option<Arc<dyn Seals>>,
    pub parts: Option<Arc<dyn Parts>>,
}

impl Worker {
    pub fn start(
        notes: Option<PathBuf>,
        tools: Tools,
        tell: impl Fn(News) + Send + Sync + 'static,
    ) -> Worker {
        let (answers, heard) = channel();
        let crew = Crew {
            queue: Queue::default(),
            roster: Mutex::default(),
            board: Board::new(tell),
            answers: Arc::new(Mutex::new(heard)),
            trash: organza_files::trash,
            past: Arc::default(),
            notes: notes.map(Notes::new),
            permit: tools.permit,
            tags: tools.tags,
            archives: tools.archives,
            utilities: tools.utilities,
            seals: tools.seals,
            parts: tools.parts,
        };
        Worker {
            crew: Arc::new(crew),
            answers,
        }
    }

    pub fn ask(&self, task: Task) {
        if self.crew.enlist(task) {
            let crew = self.crew.clone();
            let hand = thread::Builder::new().spawn(move || crew.labour());
            if let Err(error) = hand {
                self.crew.dismiss(&error);
            }
        }
    }

    pub fn is_busy(&self) -> bool {
        self.crew.queue.is_busy()
    }

    pub fn settle(&self, choices: Option<Vec<Choice>>) {
        let _ = self.answers.send(choices);
    }

    pub fn stop(&self, job: u64) {
        self.crew.queue.stop(job);
    }

    pub fn close(self) {
        let Worker { crew, answers } = self;
        crew.queue.close();
        drop(answers);
        crew.queue.wait_until_empty(Instant::now() + PARTING);
    }
}

struct Job {
    number: u64,
    stop: Arc<AtomicBool>,
    task: Task,
}

#[derive(Default)]
struct Roster {
    jobs: VecDeque<Job>,
    hands: usize,
}

struct Crew {
    queue: Queue,
    roster: Mutex<Roster>,
    board: Arc<Board>,
    answers: Arc<Answers>,
    trash: fn(&Path) -> io::Result<PathBuf>,
    past: Arc<Mutex<History>>,
    notes: Option<Arc<Notes>>,
    permit: Option<Permit>,
    tags: Option<Arc<dyn KeepTags>>,
    archives: Option<Arc<dyn Archives>>,
    utilities: Option<Arc<dyn Utilities>>,
    seals: Option<Arc<dyn Seals>>,
    parts: Option<Arc<dyn Parts>>,
}

impl Crew {
    fn enlist(&self, task: Task) -> bool {
        let mut roster = locked(&self.roster);
        let (number, stop) = self.queue.join(task.can_be_undone());
        roster.jobs.push_back(Job { number, stop, task });
        let more = roster.hands < HANDS;
        roster.hands += usize::from(more);
        more
    }

    fn labour(self: &Arc<Self>) {
        while let Some(Job { number, stop, task }) = self.next() {
            self.take(&self.queue.turn(number, stop), task);
        }
    }

    fn next(&self) -> Option<Job> {
        let mut roster = locked(&self.roster);
        let job = roster.jobs.pop_front();
        roster.hands -= usize::from(job.is_none());
        job
    }

    fn dismiss(&self, error: &io::Error) {
        let mut roster = locked(&self.roster);
        roster.hands -= 1;
        if roster.hands > 0 {
            return;
        }
        let jobs = std::mem::take(&mut roster.jobs);
        drop(roster);
        for Job { number, stop, .. } in jobs {
            drop(self.queue.turn(number, stop));
            let words = tr!("Nothing was done: {why}", why = why(error));
            self.board.end(number, says(words), 0);
        }
    }

    fn take(self: &Arc<Self>, turn: &Turn, task: Task) {
        let done = catch_unwind(AssertUnwindSafe(|| self.work(turn, task)));
        if let Some(outcome) = done.unwrap_or_else(|_| Some(says(translated(BROKEN).into()))) {
            turn.end();
            self.board.end(turn.number, outcome, self.queue.waiting());
        }
    }

    fn work(self: &Arc<Self>, turn: &Turn, task: Task) -> Option<Outcome> {
        if let Task::Undo(number) = task {
            return self.undo(turn, number);
        }
        turn.claim(Reach::of(&task));
        let goes = turn.begin(Disks::of(&task));
        goes.then(|| self.desk(turn).work(task))
    }

    fn undo(self: &Arc<Self>, turn: &Turn, wanted: Option<u64>) -> Option<Outcome> {
        if !turn.wait_for_small_ones() {
            return None;
        }
        let history = locked(&self.past);
        let last = history.last().map(|past| (past.number, past.job));
        let job = last.map_or(0, |(_, job)| job);
        if wanted.is_none() && turn.follows_later_than(job) {
            return Some(says(translated(UNFINISHED).into()));
        }
        let steps = history.last().map(|past| past.steps.clone());
        drop(history);
        let steps = steps.unwrap_or_default();
        turn.claim(Reach::back(&steps));
        let number = wanted.or(last.map(|(number, _)| number));
        let goes = turn.begin(Disks::back(&steps));
        goes.then(|| self.desk(turn).work(Task::Undo(number)))
    }

    fn desk(self: &Arc<Self>, turn: &Turn) -> Desk {
        let crew = self.clone();
        Desk {
            job: turn.number,
            tell: Box::new(move |news| match news {
                News::Working { job, words } => crew.board.show(job, words, crew.queue.waiting()),
                news => (crew.board.tell)(news),
            }),
            answers: self.answers.clone(),
            stop: turn.stop.clone(),
            trash: self.trash,
            past: self.past.clone(),
            notes: self.notes.clone(),
            permit: self.permit.clone(),
            tags: self.tags.clone(),
            archives: self.archives.clone(),
            utilities: self.utilities.clone(),
            seals: self.seals.clone(),
            parts: self.parts.clone(),
        }
    }
}

struct Board {
    tell: Box<Tell>,
    works: Mutex<Works>,
}

#[derive(Default)]
struct Works {
    words: BTreeMap<u64, String>,
    told: Option<(u64, String)>,
}

impl Works {
    fn news(&mut self, waiting: usize) -> Option<News> {
        let (&job, words) = self.words.first_key_value()?;
        let words = match self.words.len() - 1 + waiting {
            0 => words.clone(),
            more => tr!(
                "{words}. {more} more to do",
                words = words,
                more = number(more)
            ),
        };
        let now = Some((job, words.clone()));
        if self.told == now {
            return None;
        }
        self.told = now;
        Some(News::Working { job, words })
    }
}

impl Board {
    fn new(tell: impl Fn(News) + Send + Sync + 'static) -> Arc<Board> {
        Arc::new(Board {
            tell: Box::new(tell),
            works: Mutex::default(),
        })
    }

    fn show(&self, job: u64, words: String, waiting: usize) {
        let mut works = locked(&self.works);
        works.words.insert(job, words);
        if let Some(news) = works.news(waiting) {
            (self.tell)(news);
        }
    }

    fn end(&self, job: u64, outcome: Outcome, waiting: usize) {
        let mut works = locked(&self.works);
        works.words.remove(&job);
        works.told = None;
        (self.tell)(News::Done(outcome));
        if let Some(news) = works.news(waiting) {
            (self.tell)(news);
        }
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
