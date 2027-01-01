use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{io, thread};

use super::pace::Ways;
use super::past::{History, Way};
use super::queue::{Queue, Turn};
use super::reach::{Disks, Reach};
use super::unfinished::Notes;
use super::{Answers, Desk, News, Task, locked, says, why};
use crate::host::{
    Archives, CheckCopies, Dates, KeepTags, Parts, Permit, Remakes, Seals, TrashCan, Utilities,
};
use crate::{Choice, Outcome, Phase, Running};
use oryn_words::{later, number, tr, translated};

/// A test never reaches the Trash of the user. It has one in its room, and fails
/// without a room.
#[cfg(test)]
use super::tests::to_trash as trash;
#[cfg(not(test))]
use organza_files::trash;

const HANDS: usize = 64;
const ROWS: usize = 100;
const PARTING: Duration = Duration::from_secs(3);
const BROKEN: &str = later!("It was not finished, as something in Oryn went wrong");
const UNFINISHED: &str = later!("The last thing is still being done. Stop ends it");

type Tell = dyn Fn(News) + Send + Sync;

#[derive(Clone, Default)]
pub struct Tools {
    pub permit: Option<Permit>,
    pub tags: Option<Arc<dyn KeepTags>>,
    pub archives: Option<Arc<dyn Archives>>,
    pub utilities: Option<Arc<dyn Utilities>>,
    pub seals: Option<Arc<dyn Seals>>,
    pub parts: Option<Arc<dyn Parts>>,
    pub remakes: Option<Arc<dyn Remakes>>,
    pub dates: Option<Arc<dyn Dates>>,
    pub can: Option<Arc<dyn TrashCan>>,
    pub checks: Option<Arc<dyn CheckCopies>>,
}

pub struct Worker {
    crew: Arc<Crew>,
    answers: Sender<Option<Vec<Choice>>>,
}

impl Worker {
    pub fn start(
        notes: Option<PathBuf>,
        tools: Tools,
        ways: Arc<Ways>,
        tell: impl Fn(News) + Send + Sync + 'static,
    ) -> Worker {
        let (answers, heard) = channel();
        let crew = Crew {
            queue: Queue::default(),
            roster: Mutex::default(),
            board: Board::new(tell),
            answers: Arc::new(Mutex::new(heard)),
            trash,
            past: Arc::default(),
            notes: notes.map(Notes::new),
            tools,
            ways,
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

    pub fn pause(&self, job: u64, on: bool) {
        self.crew.queue.pause(job, on);
        self.crew.board.pause(job, on, self.crew.queue.waiting());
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
    tools: Tools,
    ways: Arc<Ways>,
}

impl Crew {
    fn enlist(&self, task: Task) -> bool {
        let mut roster = locked(&self.roster);
        let (number, stop) = self.queue.join(task.can_be_undone());
        self.board.join(number, (task.words(), task.files()));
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
        } else {
            self.board.leave(turn.number);
        }
    }

    fn work(self: &Arc<Self>, turn: &Turn, task: Task) -> Option<Outcome> {
        match task {
            Task::Undo(number) => return self.walk(turn, Way::Undo, number),
            Task::Redo(number) => return self.walk(turn, Way::Redo, number),
            _ => {}
        }
        turn.claim(Reach::of(&task));
        let goes = turn.begin(Disks::of(&task));
        goes.then(|| {
            let asked_checks = task.asks_checks();
            Desk {
                asked_checks,
                ..self.desk(turn)
            }
            .work(task)
        })
    }

    fn walk(self: &Arc<Self>, turn: &Turn, way: Way, wanted: Option<u64>) -> Option<Outcome> {
        if !turn.wait_for_small_ones() {
            return None;
        }
        let history = locked(&self.past);
        let last = history.last(way).map(|past| (past.number, past.job));
        let job = last.map_or(0, |(_, job)| job);
        if wanted.is_none() && turn.follows_later_than(job) {
            return Some(says(translated(UNFINISHED).into()));
        }
        let steps = history.last(way).map(|past| past.steps.clone());
        drop(history);
        let steps = steps.unwrap_or_default();
        turn.claim(Reach::back(&steps));
        let number = wanted.or(last.map(|(number, _)| number));
        let goes = turn.begin(Disks::back(&steps));
        goes.then(|| self.desk(turn).walk(way, number))
    }

    fn desk(self: &Arc<Self>, turn: &Turn) -> Desk {
        let crew = self.clone();
        Desk {
            job: turn.number,
            tell: Box::new(move |news| match news {
                News::Working { job, words, .. } => {
                    crew.board.show(job, words, crew.queue.waiting())
                }
                news => (crew.board.tell)(news),
            }),
            answers: self.answers.clone(),
            stop: turn.stop.clone(),
            pause: turn.pause(),
            ways: self.ways.clone(),
            asked_checks: None,
            checks: self.tools.checks.clone(),
            trash: self.trash,
            past: self.past.clone(),
            notes: self.notes.clone(),
            permit: self.tools.permit.clone(),
            tags: self.tools.tags.clone(),
            archives: self.tools.archives.clone(),
            utilities: self.tools.utilities.clone(),
            seals: self.tools.seals.clone(),
            parts: self.tools.parts.clone(),
            remakes: self.tools.remakes.clone(),
            dates: self.tools.dates.clone(),
            can: self.tools.can.clone(),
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
    paused: BTreeSet<u64>,
    names: BTreeMap<u64, (String, String)>,
    listed: Vec<Running>,
    told: Option<(u64, String, bool)>,
}

impl Works {
    fn list(&mut self) -> Option<News> {
        if self.names.len() < 2 && self.listed.is_empty() {
            return None;
        }
        let list = self.names.iter().take(ROWS).map(|(&job, (name, files))| {
            let words = self.words.get(&job);
            let stage = match words {
                _ if self.paused.contains(&job) => Phase::Paused,
                Some(_) => Phase::Runs,
                None => Phase::Waits,
            };
            let words = words.unwrap_or(name).clone();
            Running {
                job,
                words,
                files: files.clone(),
                stage,
            }
        });
        let list = list.collect::<Vec<_>>();
        if list == self.listed {
            return None;
        }
        self.listed = list.clone();
        Some(News::Works(list))
    }

    fn news(&mut self, waiting: usize) -> Option<News> {
        let (&job, words) = self.words.first_key_value()?;
        let paused = self.paused.contains(&job);
        let words = match paused {
            true => tr!("Paused: {words}", words = words),
            false => words.clone(),
        };
        let words = match self.words.len() - 1 + waiting {
            0 => words,
            more => tr!(
                "{words}. {more} more to do",
                words = words,
                more = number(more)
            ),
        };
        let now = Some((job, words.clone(), paused));
        if self.told == now {
            return None;
        }
        self.told = now;
        Some(News::Working { job, words, paused })
    }
}

impl Board {
    fn new(tell: impl Fn(News) + Send + Sync + 'static) -> Arc<Board> {
        Arc::new(Board {
            tell: Box::new(tell),
            works: Mutex::default(),
        })
    }

    fn join(&self, job: u64, name: (String, String)) {
        let mut works = locked(&self.works);
        works.names.insert(job, name);
        works.list().into_iter().for_each(&self.tell);
    }

    fn leave(&self, job: u64) {
        let mut works = locked(&self.works);
        works.names.remove(&job);
        works.list().into_iter().for_each(&self.tell);
    }

    fn show(&self, job: u64, words: String, waiting: usize) {
        let mut works = locked(&self.works);
        works.words.insert(job, words);
        let news = works.news(waiting).into_iter().chain(works.list());
        news.for_each(&self.tell);
    }

    fn pause(&self, job: u64, on: bool, waiting: usize) {
        let mut works = locked(&self.works);
        if !works.words.contains_key(&job) {
            return;
        }
        match on {
            true => works.paused.insert(job),
            false => works.paused.remove(&job),
        };
        let news = works.news(waiting).into_iter().chain(works.list());
        news.for_each(&self.tell);
    }

    fn end(&self, job: u64, outcome: Outcome, waiting: usize) {
        let mut works = locked(&self.works);
        works.words.remove(&job);
        works.names.remove(&job);
        works.paused.remove(&job);
        works.told = None;
        (self.tell)(News::Done(outcome));
        let news = works.news(waiting).into_iter().chain(works.list());
        news.for_each(&self.tell);
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
