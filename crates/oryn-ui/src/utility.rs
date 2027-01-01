use std::cell::Cell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use organza::{NodeId, Ui};
use oryn_words::tr;

use crate::format;
use crate::git::{GitAct, GitChanges, GitDiff, GitLines, GitPast, PastAct};
use crate::measures::Measure;
use crate::seal::{KeyKind, Locked, Seal, Secret, Unseal};
use crate::work::Work;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SumKind {
    #[default]
    Sha256,
    Sha512,
    Blake3,
    Sha1,
    Md5,
}

impl SumKind {
    pub const SAFE: [SumKind; 3] = [SumKind::Sha256, SumKind::Sha512, SumKind::Blake3];
    pub const WEAK: [SumKind; 2] = [SumKind::Sha1, SumKind::Md5];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SumKind::Sha256 => "SHA-256",
            SumKind::Sha512 => "SHA-512",
            SumKind::Blake3 => "BLAKE3",
            SumKind::Sha1 => "SHA-1",
            SumKind::Md5 => "MD5",
        }
    }

    pub(crate) fn ending(self) -> &'static str {
        match self {
            SumKind::Sha256 => ".sha256",
            SumKind::Sha512 => ".sha512",
            SumKind::Blake3 => ".b3",
            SumKind::Sha1 => ".sha1",
            SumKind::Md5 => ".md5",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sum {
    pub name: OsString,
    pub kind: SumKind,
    pub value: Result<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Changed,
    Missing,
    Unread(String),
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub id: (u64, u64),
    pub size: u64,
    pub modified: i128,
    pub changed: i128,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twin {
    pub path: PathBuf,
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spares {
    Copies { goes: Vec<Twin>, stays: Vec<Twin> },
    Empty(Vec<PathBuf>),
}

impl Spares {
    pub fn paths(&self) -> Vec<PathBuf> {
        match self {
            Spares::Copies { goes, .. } => goes.iter().map(|twin| twin.path.clone()).collect(),
            Spares::Empty(folders) => folders.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thrown {
    pub path: PathBuf,
    pub name: String,
    pub place: Option<PathBuf>,
    pub gone: i64,
    pub folder: bool,
    pub size: u64,
    pub inside: Option<usize>,
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    pub path: PathBuf,
    pub at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    pub partial: bool,
    pub elsewhere: bool,
}

impl Weight {
    pub(crate) fn words(&self) -> String {
        let size = match self.bytes {
            0 => tr!("{size} KB", size = 0),
            bytes => format::size(bytes),
        };
        if self.partial {
            format!("≥ {size}")
        } else {
            size
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portion {
    pub name: OsString,
    pub folder: bool,
    pub weight: Weight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disk {
    pub free: u64,
    pub total: u64,
}

impl Disk {
    pub(crate) fn used(self) -> f32 {
        let free = self.free as f64 / self.total.max(1) as f64;
        1. - free.min(1.) as f32
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Space {
    pub portions: Vec<Portion>,
    pub whole: Weight,
    pub disk: Option<Disk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    File,
    Folder,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub shape: Shape,
    pub size: u64,
    pub modified: i128,
    pub inside: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    Same,
    LeftNewer,
    RightNewer,
    Differs,
    LeftOnly,
    RightOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Half {
    pub path: PathBuf,
    pub seen: Seen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Couple {
    pub left: Option<Half>,
    pub right: Option<Half>,
    pub beside: Option<PathBuf>,
    pub is: Match,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bring {
    pub from: Option<Half>,
    pub to: PathBuf,
    pub there: Option<Seen>,
    pub missing: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub find: String,
    pub replace: String,
    pub names: String,
    pub case_sensitive: bool,
    pub regex: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Print {
    pub len: u64,
    pub hash: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swap {
    pub at: usize,
    pub len: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrite {
    pub path: PathBuf,
    pub print: Print,
    pub swaps: Vec<Swap>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub swap: Swap,
    pub line: usize,
    pub before: String,
    pub old: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spotted {
    pub path: PathBuf,
    pub spots: Result<(Print, Vec<Spot>), String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Sum {
        files: Vec<PathBuf>,
        kinds: Vec<SumKind>,
    },
    CheckList(PathBuf),
    FindCopies {
        folder: PathBuf,
        hidden: bool,
    },
    FindEmpty {
        folder: PathBuf,
        hidden: bool,
    },
    ListTrash,
    ListRecent,
    LookFor(Vec<PathBuf>),
    Weigh(PathBuf),
    WeighEach(Vec<PathBuf>),
    MeasureEach(Vec<PathBuf>),
    CompareFolders {
        folders: [PathBuf; 2],
        contents: bool,
    },
    FindText {
        folder: PathBuf,
        hidden: bool,
        rule: Rule,
    },
    Git {
        folder: PathBuf,
        act: GitAct,
    },
    CheckKeys(Seal),
    MakeKey(PathBuf),
    AskKey(PathBuf),
    TryKey {
        file: PathBuf,
        with: Unseal,
    },
    Unlock {
        locked: Locked,
        password: Secret,
    },
    Past {
        file: PathBuf,
        act: PastAct,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    Seen(usize),
    Read {
        done: u64,
        whole: u64,
    },
    Sums(Vec<Sum>),
    Checked(Vec<Checked>),
    Copies(Vec<Vec<Twin>>),
    Empty(Vec<PathBuf>),
    Trash {
        items: Vec<Thrown>,
        whole: bool,
    },
    Recent {
        files: Vec<Used>,
        folders: Vec<PathBuf>,
    },
    LookedFor(Vec<(PathBuf, Option<bool>)>),
    Space(Space),
    Weighed(Vec<(usize, Option<Weight>)>),
    Measured(Vec<(usize, Measure)>),
    Compared(Vec<Couple>),
    Spotted {
        files: Vec<Spotted>,
        more: bool,
    },
    Changes(GitChanges),
    Diff(GitDiff),
    Asks(KeyKind),
    OlderKeys,
    Key {
        private: PathBuf,
        public: PathBuf,
    },
    Past(GitPast),
    Lines(GitLines),
    Refused(String),
    Done {
        left_out: usize,
    },
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct JobRequest {
    pub ticket: u32,
    pub job: Job,
    pub stop: Arc<AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choose {
    None,
    All,
    ButOldest,
    ButNewest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Right,
    Left,
    Both,
}

pub(crate) type Row = Rc<Cell<usize>>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    Kind(SumKind),
    Weak,
    CopySum(Row),
    KeepSums,
    Tick(Row),
    Open(Row),
    Choose(Choose),
    Contents(bool),
    Same,
    Go(Way),
    Mirror,
    Case,
    Regex,
    Look,
    Browse(usize),
    Lock(KeyKind),
    Reveal,
    Enter(Row),
    Locate(Row),
    Leave,
    Retype,
    Confirm,
    TickAll,
    Purge,
    Empty,
    Discard(Row),
    Bring,
    Line(Row),
    Branches,
    Branch(String),
    NewBranch,
    Pull,
    Push,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Stay,
    Halt,
    Run(Job),
    Ask(Work),
    Seek(usize, Seek),
    Close(Option<Work>),
    Show {
        folder: PathBuf,
        name: Option<String>,
    },
}

#[derive(Debug, PartialEq)]
pub(crate) enum Seek {
    At(String),
    Chosen {
        title: String,
        button: String,
        start: String,
    },
    File {
        title: String,
        start: String,
    },
}

impl Seek {
    pub fn work(self, ticket: u32) -> Work {
        match self {
            Seek::At(path) => Work::FindFolder {
                ticket,
                path,
                opens: false,
            },
            Seek::Chosen {
                title,
                button,
                start,
            } => Work::ChooseFolder {
                ticket,
                title,
                button,
                start: start.into(),
            },
            Seek::File { title, start } => Work::ChooseFile {
                ticket,
                title,
                start,
            },
        }
    }
}

pub(crate) trait Utility {
    fn node(&self) -> NodeId;

    fn show(&mut self, ui: &mut Ui, finding: Finding);

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then;

    fn found(&mut self, _ui: &mut Ui, _field: usize, _found: Result<PathBuf, String>) -> Then {
        Then::Stay
    }

    fn next(&mut self, _ui: &mut Ui) -> Then {
        Then::Stay
    }

    fn renew(&mut self, _ui: &mut Ui) -> Then {
        Then::Stay
    }

    fn goes_back(&mut self, _ui: &mut Ui) -> bool {
        false
    }

    fn settle(&mut self, ui: &mut Ui);
}

pub(crate) struct UtilityDialog {
    utility: Box<dyn Utility>,
    ticket: u32,
    stop: Arc<AtomicBool>,
    sought: Option<(u32, usize)>,
}

impl UtilityDialog {
    pub fn new(utility: Box<dyn Utility>) -> UtilityDialog {
        UtilityDialog {
            utility,
            ticket: 0,
            stop: Arc::default(),
            sought: None,
        }
    }

    pub fn node(&self) -> NodeId {
        self.utility.node()
    }

    pub fn run(&mut self, ticket: u32, job: Job) -> JobRequest {
        self.halt();
        self.ticket = ticket;
        self.stop = Arc::default();
        JobRequest {
            ticket,
            job,
            stop: self.stop.clone(),
        }
    }

    pub fn halt(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_for(&self, ticket: u32) -> bool {
        ticket == self.ticket
    }

    pub fn show(&mut self, ui: &mut Ui, finding: Finding) -> Then {
        self.utility.show(ui, finding);
        self.utility.next(ui)
    }

    pub fn renew(&mut self, ui: &mut Ui) -> Then {
        self.utility.renew(ui)
    }

    pub fn goes_back(&mut self, ui: &mut Ui) -> bool {
        self.utility.goes_back(ui)
    }

    pub fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        if press == Press::Retype {
            self.sought = None;
        }
        self.utility.press(ui, press)
    }

    pub fn seek(&mut self, ticket: u32, field: usize) {
        self.sought = Some((ticket, field));
    }

    pub fn found(&mut self, ui: &mut Ui, ticket: u32, found: Result<PathBuf, String>) -> Then {
        match self.sought.take_if(|(sought, _)| *sought == ticket) {
            Some((_, field)) => self.utility.found(ui, field, found),
            None => Then::Stay,
        }
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        self.utility.settle(ui);
    }
}

impl Drop for UtilityDialog {
    fn drop(&mut self) {
        self.halt();
    }
}

pub(crate) fn percent(done: u64, whole: u64) -> u64 {
    let whole = u128::from(whole.max(1));
    (u128::from(done) * 100 / whole).min(99) as u64
}
