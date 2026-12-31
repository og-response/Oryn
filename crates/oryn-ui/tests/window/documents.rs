use std::sync::{Arc, Mutex};
use std::time::Duration;

use organza::{AccessValue, Event, Image, Role, point, size};
use oryn_ui::{
    Contents, Film, Heard, Line, Mode, PageRequest, Pages, Paragraph, Player, Sheet, Sound, Work,
};

use crate::stage::{SHIFT, Stage};

type Log = Arc<Mutex<Vec<String>>>;

struct Book {
    sizes: Vec<(f32, f32)>,
    log: Log,
}

impl Pages for Book {
    fn sizes(&self) -> &[(f32, f32)] {
        &self.sizes
    }

    fn draw(&self, _: usize, _: u32) -> Result<Image, String> {
        Err("the window does not draw".into())
    }

    fn close(&self) {
        self.log.lock().unwrap().push("close".into());
    }
}

fn book(count: usize) -> (Contents, Log) {
    let log = Log::default();
    let book = Book {
        sizes: vec![(600., 800.); count],
        log: log.clone(),
    };
    (Contents::Pages(Arc::new(book)), log)
}

struct Radio {
    log: Log,
    heard: Arc<Mutex<Heard>>,
}

impl Radio {
    fn note(&self, words: String) {
        self.log.lock().unwrap().push(words);
    }
}

impl Player for Radio {
    fn play(&self) {
        self.note("play".into());
        self.heard.lock().unwrap().on = true;
    }

    fn pause(&self) {
        self.note("pause".into());
        self.heard.lock().unwrap().on = false;
    }

    fn seek(&self, to: Duration) {
        self.note(format!("seek {to:?}"));
        self.heard.lock().unwrap().at = to;
    }

    fn heard(&self) -> Heard {
        self.heard.lock().unwrap().clone()
    }
}

impl Drop for Radio {
    fn drop(&mut self) {
        self.note("gone".into());
    }
}

struct Tune {
    log: Log,
    heard: Arc<Mutex<Heard>>,
}

impl Tune {
    fn new() -> Tune {
        Tune {
            log: Log::default(),
            heard: Arc::default(),
        }
    }

    fn sound(&self, length: Option<Duration>) -> Contents {
        Contents::Sound(Sound {
            title: Some("Morning".into()),
            by: Some("The Lake".into()),
            facts: vec![("Sound".into(), "MP3".into())],
            length,
            player: Box::new(Radio {
                log: self.log.clone(),
                heard: self.heard.clone(),
            }),
        })
    }

    fn log(&self) -> Vec<String> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

fn sheet(name: &str, rows: &[&[&str]], cut: bool) -> Sheet {
    let row = |row: &&[&str]| row.iter().map(|cell| cell.to_string()).collect();
    Sheet {
        name: name.into(),
        rows: rows.iter().map(row).collect(),
        cut,
    }
}

impl Stage {
    fn wanted(&mut self) -> Option<PageRequest> {
        self.window.next_page(&self.ui)
    }

    fn draw(&mut self, request: &PageRequest, image: Option<Image>) {
        self.window.page_drawn(&mut self.ui, request, image);
        self.frame();
    }

    fn draw_all(&mut self) -> Vec<usize> {
        let mut drawn = Vec::new();
        while let Some(request) = self.wanted() {
            assert!(self.wanted().is_none(), "one page at once");
            drawn.push(request.page);
            self.draw(&request, Image::new(1, 1, vec![255; 4]));
        }
        drawn
    }
}

#[test]
fn a_pdf_draws_only_the_pages_near_the_view() {
    let mut stage = Stage::new(Mode::List);
    let before = stage.pictures();
    let request = stage.quick("c.pdf");
    let (pages, log) = book(5000);
    stage.answer(request.ticket, Ok(pages));
    assert!(stage.shows("5,000 pages") && stage.shows("Page 1 of 5,000"));
    let first = stage.draw_all();
    assert_eq!(first[0], 0);
    assert!(first.len() < 6, "{first:?}");
    assert_eq!(stage.pictures(), before + first.len());
    stage.key("end");
    stage.frame();
    stage.frame();
    assert!(stage.shows("Page 5,000 of 5,000"));
    let last = stage.draw_all();
    assert!(last.contains(&4999) && last.len() < 6, "{last:?}");
    assert_eq!(stage.pictures(), before + last.len(), "the others are gone");
    stage.key("escape");
    assert_eq!(stage.pictures(), before);
    assert_eq!(*log.lock().unwrap(), ["close"]);
}

#[test]
fn a_page_that_cannot_be_drawn_says_so_and_is_not_asked_for_again() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("c.pdf");
    stage.answer(request.ticket, Ok(book(1).0));
    assert!(stage.shows("1 page"));
    let page = stage.wanted().expect("a page");
    stage.draw(&page, None);
    stage.frame();
    assert!(stage.shows("This page cannot be shown"));
    assert!(stage.wanted().is_none());
}

#[test]
fn a_page_is_drawn_again_for_a_larger_window_and_the_old_one_stays_until_then() {
    let mut stage = Stage::new(Mode::List);
    stage.ui.set_viewport(size(700., 700.), 1.);
    stage.settle();
    let before = stage.pictures();
    let request = stage.quick("c.pdf");
    stage.answer(request.ticket, Ok(book(1).0));
    let small = stage.wanted().expect("a page");
    stage.draw(&small, Image::new(1, 1, vec![255; 4]));
    assert!(stage.wanted().is_none());
    stage.ui.set_viewport(size(1400., 900.), 1.);
    stage.settle();
    let large = stage.wanted().expect("a larger one");
    assert!(large.width > small.width);
    assert_eq!(stage.pictures(), before + 1);
    stage.draw(&large, Image::new(1, 1, vec![255; 4]));
    assert_eq!(stage.pictures(), before + 1);
}

#[test]
fn a_page_of_the_file_before_is_not_shown() {
    let mut stage = Stage::new(Mode::List);
    let before = stage.pictures();
    let request = stage.quick("b.txt");
    stage.answer(request.ticket, Ok(book(3).0));
    let late = stage.wanted().expect("a page");
    stage.key("right");
    assert!(stage.wanted().is_none(), "nothing is shown yet");
    let request = stage.asked();
    stage.answer(request.ticket, Ok(book(3).0));
    stage.draw(&late, Image::new(1, 1, vec![255; 4]));
    assert_eq!(stage.pictures(), before);
    let next = stage.wanted().expect("its own page");
    stage.key("escape");
    stage.draw(&next, Image::new(1, 1, vec![255; 4]));
    assert_eq!(stage.pictures(), before);
}

#[test]
fn a_long_document_shows_the_paragraphs_in_view_and_that_it_goes_on() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let mut paragraphs = vec![Paragraph::Title("Slide 1".into())];
    paragraphs.extend((1..5000).map(|n| Paragraph::Text(format!("words {n}."))));
    paragraphs.push(Paragraph::Title("Slide 2".into()));
    let cut = true;
    stage.answer(request.ticket, Ok(Contents::Paper { paragraphs, cut }));
    assert!(stage.shows("Slide 1") && stage.shows("words 1."));
    assert!(!stage.shows("words 200."));
    assert!(stage.shows("This is the beginning of the document"));
    stage.key("end");
    stage.frame();
    stage.frame();
    assert!(stage.shows("Slide 2") && !stage.shows("words 1."));
    stage.key("tab");
    assert!(!stage.shows("This is the beginning of the document"));
}

#[test]
fn a_document_without_words_says_so() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let paragraphs = vec![
        Paragraph::Title("Slide 1".into()),
        Paragraph::Text(" \n".into()),
    ];
    let cut = false;
    stage.answer(request.ticket, Ok(Contents::Paper { paragraphs, cut }));
    assert!(stage.shows("There is no text in this document"));
    stage.key("right");
    let request = stage.asked();
    stage.answer(request.ticket, Ok(Contents::Sheets(vec![Sheet::default()])));
    assert!(stage.shows("There is nothing in this document"));
}

#[test]
fn the_sheets_of_a_workbook_are_tables_and_the_buttons_go_between_them() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let sheets = vec![
        sheet("Budget", &[&["Month", "Food"], &["May", "12.5"]], false),
        sheet("Trips", &[&["Lake", "", "3"]], true),
    ];
    stage.answer(request.ticket, Ok(Contents::Sheets(sheets)));
    assert!(stage.shows("Month") && stage.shows("12.5") && !stage.shows("Lake"));
    let chosen = |stage: &Stage| ["Budget", "Trips"].map(|name| stage.way(name));
    assert_eq!(chosen(&stage), [Some(true), Some(false)]);
    assert!(!stage.shows("Only the first rows"));
    stage.click("Trips");
    stage.frame();
    assert!(stage.shows("Lake") && !stage.shows("Month"));
    assert_eq!(chosen(&stage), [Some(false), Some(true)]);
    assert!(stage.shows("Only the first rows and columns of this sheet are shown"));
    stage.click("Budget");
    stage.frame();
    assert!(stage.shows("Month") && !stage.shows("Only the first rows"));
}

#[test]
fn a_single_sheet_has_no_button_and_its_letters_go_with_the_columns() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let cell = "a long cell of many words that takes room";
    let wide = sheet("One", &[&[cell; 12]], false);
    stage.answer(request.ticket, Ok(Contents::Sheets(vec![wide])));
    assert_eq!(stage.way("One"), None);
    let left = |stage: &Stage, words: &str| {
        let mut tree = stage.ui.access_tree().into_iter();
        let node = tree.find(|node| node.label == words).expect("a cell");
        stage.ui.drawn_bounds(node.id).expect("its place").x
    };
    let (letter, words) = (left(&stage, "A"), left(&stage, cell));
    assert_eq!(letter, words);
    let pos = stage.view().expect("Quick View").bounds.center();
    let delta = point(300., 0.);
    stage.ui.dispatch(Event::Scroll { pos, delta });
    stage.frame();
    stage.frame();
    assert_ne!(left(&stage, cell), words);
    assert_eq!(left(&stage, "A"), left(&stage, cell));
}

#[test]
fn a_sound_plays_only_after_a_press_and_shows_where_it_is() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let tune = Tune::new();
    stage.answer(
        request.ticket,
        Ok(tune.sound(Some(Duration::from_secs(100)))),
    );
    for words in ["Morning", "The Lake", "MP3", "0:00", "1:40"] {
        assert!(stage.shows(words), "{words}");
    }
    assert!(tune.log().is_empty());
    stage.click("Play");
    stage.frame();
    assert_eq!(tune.log(), ["play"]);
    assert!(stage.node(Role::Button, "Pause").is_some());
    tune.heard.lock().unwrap().at = Duration::from_secs(25);
    stage.frame();
    assert!(stage.shows("0:25"));
    let slider = stage.node(Role::Slider, "Position").expect("a slider");
    assert!(matches!(slider.value, AccessValue::Number { now, .. } if now == 0.25));
    stage.key("space");
    stage.frame();
    assert_eq!(tune.log(), ["pause"]);
    assert!(stage.node(Role::Button, "Play").is_some());
    stage.key_with("right", SHIFT);
    stage.key_with("left", SHIFT);
    assert_eq!(tune.log(), ["seek 30s", "seek 25s"]);
    stage.click_at(slider.bounds.center());
    stage.frame();
    assert_eq!(tune.log(), ["seek 50s"]);
    assert!(stage.shows("0:50"));
}

#[test]
fn a_sound_ends_when_another_file_is_shown_or_quick_view_closes() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("a.jpg");
    let (first, second) = (Tune::new(), Tune::new());
    stage.answer(request.ticket, Ok(first.sound(None)));
    stage.key("space");
    stage.key("right");
    assert_eq!(first.log(), ["play", "gone"]);
    let request = stage.asked();
    stage.answer(request.ticket, Ok(second.sound(None)));
    assert!(second.log().is_empty(), "the next does not start by itself");
    stage.key("space");
    stage.key("escape");
    assert_eq!(second.log(), ["play", "gone"]);
}

#[test]
fn a_sound_of_unknown_length_has_no_slider_and_says_what_went_wrong() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let tune = Tune::new();
    stage.answer(request.ticket, Ok(tune.sound(None)));
    assert!(stage.node(Role::Slider, "Position").is_none());
    stage.key_with("right", SHIFT);
    assert_eq!(tune.log(), ["seek 5s"]);
    tune.heard.lock().unwrap().trouble = Some("There are no speakers".into());
    stage.key("space");
    stage.frame();
    assert!(stage.shows("There are no speakers"));
}

#[test]
fn a_film_shows_its_picture_and_size_and_play_opens_it() {
    let film = |picture| {
        Contents::Film(Film {
            picture,
            size: Some((1920, 1080)),
            facts: vec![("Length".into(), "1:35".into())],
        })
    };
    for press in ["Play", "space"] {
        let mut stage = Stage::new(Mode::List);
        let before = stage.pictures();
        let request = stage.quick("b.txt");
        stage.answer(request.ticket, Ok(film(Image::new(1, 1, vec![255; 4]))));
        assert_eq!(stage.pictures(), before + 1);
        assert!(stage.shows("1920 × 1080") && stage.shows("1:35"));
        match press {
            "space" => stage.key(press),
            button => stage.click(button),
        }
        let work = stage.window.next_work();
        assert!(matches!(work, Some(Work::Open(files)) if files.names == ["b.txt"]));
        assert!(stage.view().is_none());
        assert_eq!(stage.pictures(), before);
    }
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    stage.answer(request.ticket, Ok(film(None)));
    assert!(stage.shows("There is no picture of this video"));
}

#[test]
fn space_does_nothing_for_a_file_that_does_not_play() {
    let mut stage = Stage::new(Mode::List);
    let request = stage.quick("b.txt");
    let lines = vec![Line {
        mark: "1".into(),
        parts: Vec::new(),
    }];
    let text = Contents::Lines {
        lines,
        cut: None,
        bytes: false,
    };
    stage.answer(request.ticket, Ok(text));
    stage.key("space");
    stage.key_with("left", SHIFT);
    assert!(stage.view().is_some() && stage.window.next_work().is_none());
}
