use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use organza::{AccessValue, EditCommand, El, Key, Role, Ui, size};
use organza_terminal::Terminal;
use oryn_ui::{Mode, Order, Settings, Shell, Shells, Theme, Unfinished, Work};

use crate::server::{PASSWORD, answer, call, far, far_folder, go, has_dialog, question, there};
use crate::stage::{COMMAND, Stage};

type End = Box<dyn Fn(&mut Ui, Option<String>)>;
type Closes = Box<dyn Fn(&Key) -> bool>;

#[derive(Default)]
struct Pretended {
    worn: RefCell<Vec<organza::Color>>,
    started: RefCell<Vec<Option<PathBuf>>>,
    went: RefCell<Vec<PathBuf>>,
    typed: RefCell<String>,
    waits: Cell<bool>,
    runs: Cell<bool>,
    end: RefCell<Option<End>>,
    closes: RefCell<Option<Closes>>,
}

struct Shown(Terminal, Rc<Pretended>);

struct Computer(Rc<Pretended>);

impl Shells for Computer {
    fn start(&self, order: Order) -> Rc<dyn Shell> {
        let shell = self.0.clone();
        let folder = order.folder.map(Path::to_path_buf);
        shell.started.borrow_mut().push(folder);
        shell.end.replace(Some(order.ended));
        shell.closes.replace(Some(order.closes));
        let typed = shell.clone();
        let terminal = Terminal::new(&order.theme).on_input(move |_, bytes| {
            let bytes = String::from_utf8(bytes).expect("a text");
            typed.typed.borrow_mut().push_str(&bytes);
        });
        Rc::new(Shown(terminal, shell))
    }
}

impl Shell for Shown {
    fn el(&self) -> El {
        self.0.el()
    }

    fn focus(&self, ui: &mut Ui) {
        self.0.focus(ui);
    }

    fn go_to(&self, _: &mut Ui, folder: &Path) -> bool {
        if self.1.waits.get() {
            self.1.went.borrow_mut().push(folder.into());
        }
        self.1.waits.get()
    }

    fn runs_program(&self) -> bool {
        self.1.runs.get()
    }

    fn dress(&self, _: &mut Ui, theme: &organza_widgets::Theme) {
        self.1.worn.borrow_mut().push(theme.background);
    }
}

fn stage() -> (Stage, Rc<Pretended>) {
    offered(Stage::new(Mode::List))
}

fn offered(mut stage: Stage) -> (Stage, Rc<Pretended>) {
    let shell = Rc::new(Pretended::default());
    let computer = Rc::new(Computer(shell.clone()));
    stage.window.offer_terminal(&mut stage.ui, computer);
    stage.settle();
    (stage, shell)
}

fn toggle(stage: &mut Stage) {
    assert!(stage.send_key("f9"));
    stage.settle();
}

fn is_open(stage: &Stage) -> bool {
    stage.node(Role::Group, "Terminal").is_some()
}

fn visit(stage: &mut Stage, folder: &str) {
    stage.window.visit(folder);
    stage.settle();
}

fn went(shell: &Pretended) -> Vec<String> {
    let went = shell.went.take().into_iter();
    went.map(|path| path.to_string_lossy().into()).collect()
}

fn types(stage: &mut Stage, words: &str) {
    stage.ui.edit(EditCommand::Insert(words.into()));
}

#[test]
fn keys_and_a_button_open_the_terminal_and_close_it() {
    let (mut stage, shell) = stage();
    assert!(!is_open(&stage));
    let below = stage.files().bounds.bottom();
    let key = if cfg!(target_os = "macos") {
        "ctrl-`"
    } else {
        "cmd-`"
    };
    assert!(stage.send_key(key));
    stage.settle();
    assert!(is_open(&stage));
    assert_eq!(shell.started.take(), [Some(PathBuf::from("/home"))]);
    let terminal = stage.node(Role::Group, "Terminal").expect("it is open");
    assert!(stage.files().bounds.bottom() < below);
    assert!(terminal.bounds.h >= 120. && terminal.bounds.bottom() <= 800. - 34.);
    let button = stage.button("Terminal");
    assert_eq!(button.value, AccessValue::Toggled(true));

    types(&mut stage, "ls");
    assert_eq!(shell.typed.take(), "ls");
    assert!(stage.send_key(key));
    stage.settle();
    assert!(!is_open(&stage));
    assert_eq!(stage.files().bounds.bottom(), below);
    stage.key("down");
    assert_eq!(stage.selected().len(), 1, "the files have the keyboard");

    stage.click("Terminal");
    assert!(is_open(&stage));
    types(&mut stage, "pwd");
    assert_eq!(shell.typed.take(), "pwd");
    assert!(shell.started.take().is_empty(), "it is the same shell");
}

#[test]
fn without_shells_there_is_no_terminal() {
    let mut stage = Stage::new(Mode::List);
    assert!(stage.node(Role::Button, "Terminal").is_none());
    stage.send_key("f9");
    stage.settle();
    assert!(!is_open(&stage));
    assert!(!stage.window.runs_in_terminal());
}

#[test]
fn keys_for_files_do_nothing_while_the_terminal_has_the_keyboard() {
    let (mut stage, _) = stage();
    stage.click("b.txt");
    toggle(&mut stage);
    for key in ["cmd-shift-n", "cmd-d", "cmd-z", "cmd-alt-v"] {
        stage.send_key(key);
        stage.settle();
        assert_eq!(stage.window.next_work(), None, "{key}");
        assert!(stage.node(Role::Dialog, "New folder").is_none(), "{key}");
    }
    stage.key_with(",", COMMAND);
    assert!(stage.node(Role::Dialog, "Settings").is_some());
}

#[test]
fn the_shell_follows_the_active_pane() {
    let (mut stage, shell) = stage();
    shell.waits.set(true);
    visit(&mut stage, "/home/Photos");
    assert!(went(&shell).is_empty(), "there is none so far");
    stage.key_with("\\", COMMAND);
    toggle(&mut stage);
    assert!(went(&shell).is_empty(), "it starts there");
    visit(&mut stage, "/home/Work");
    assert_eq!(went(&shell), ["/home/Work"]);
    let other = stage.side("right").bounds.center();
    stage.click_at(other);
    assert_eq!(went(&shell), ["/home/Photos"]);
    toggle(&mut stage);
    visit(&mut stage, "/home");
    assert!(went(&shell).is_empty(), "it is closed");
    toggle(&mut stage);
    stage.settle();
    assert_eq!(went(&shell), ["/home"]);
}

#[test]
fn what_is_no_folder_of_the_disk_is_not_followed() {
    let (mut stage, shell) = stage();
    shell.waits.set(true);
    stage.disk.push(("/home/a.zip", vec!["in.txt".into()]));
    toggle(&mut stage);
    for path in ["/home/a.zip", "/gone"] {
        visit(&mut stage, path);
        assert!(went(&shell).is_empty(), "{path}");
    }

    let (mut tagged, shell) = offered(Stage::red(&[("/home", &["a.txt"])]));
    toggle(&mut tagged);
    assert_eq!(shell.started.take(), [None], "it starts where a shell does");
}

#[test]
fn no_shell_starts_for_a_folder_on_a_server() {
    let (mut stage, shell) = offered(there());
    toggle(&mut stage);
    assert!(!is_open(&stage) && shell.started.borrow().is_empty());
    assert!(stage.has_text("This does not work on a server yet"));

    visit(&mut stage, "/home/Photos");
    toggle(&mut stage);
    assert!(is_open(&stage));
    shell.waits.set(true);
    stage.click("Back");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert!(went(&shell).is_empty(), "it stays where it is");
    stage.click("b.txt");
    toggle(&mut stage);
    assert!(!is_open(&stage), "it can be closed there");
}

#[test]
fn a_question_about_a_server_does_not_take_what_is_typed_in_the_terminal() {
    let (mut stage, shell) = stage();
    toggle(&mut stage);
    stage.window.visit(far("/home"));
    stage.settle();
    let ticket = call(&mut stage).ticket;
    question(&mut stage, ticket, PASSWORD);
    assert!(!has_dialog(&stage));
    types(&mut stage, "ls");
    assert_eq!(shell.typed.take(), "ls");
    stage.click_at(stage.files().bounds.center());
    assert!(has_dialog(&stage));

    // The field with the address waits for its own question, but not over the terminal.
    let (mut stage, shell) = self::stage();
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    toggle(&mut stage);
    question(&mut stage, ticket, PASSWORD);
    assert!(!has_dialog(&stage));
    types(&mut stage, "ls");
    assert_eq!(shell.typed.take(), "ls");
}

#[test]
fn a_shell_that_starts_is_waited_for_and_one_with_a_program_is_not() {
    let (mut stage, shell) = stage();
    toggle(&mut stage);
    visit(&mut stage, "/home/Photos");
    assert!(went(&shell).is_empty());
    shell.waits.set(true);
    stage.frame();
    assert_eq!(went(&shell), ["/home/Photos"]);

    stage.time += Duration::from_secs(20);
    shell.waits.set(false);
    visit(&mut stage, "/home/Work");
    shell.waits.set(true);
    stage.frame();
    assert!(went(&shell).is_empty(), "it stays where its program ran");
    visit(&mut stage, "/home");
    assert_eq!(went(&shell), ["/home"]);
}

#[test]
fn a_shell_that_ends_closes_the_terminal_and_the_next_one_is_new() {
    let (mut stage, shell) = stage();
    toggle(&mut stage);
    let end = |stage: &mut Stage, why: Option<&str>| {
        let end = shell.end.take().expect("it runs");
        end(&mut stage.ui, why.map(Into::into));
        stage.settle();
    };
    end(&mut stage, None);
    assert!(!is_open(&stage));
    stage.key("down");
    assert_eq!(stage.selected().len(), 1, "the files have the keyboard");
    toggle(&mut stage);
    assert!(is_open(&stage));
    assert_eq!(shell.started.borrow().len(), 2);
    end(&mut stage, Some("It did not start"));
    assert!(!is_open(&stage) && stage.has_text("It did not start"));
}

#[test]
fn the_question_whether_to_quit_names_the_program() {
    let (mut stage, shell) = stage();
    toggle(&mut stage);
    assert!(!stage.window.runs_in_terminal());
    shell.runs.set(true);
    assert!(stage.window.runs_in_terminal());
    let asked = stage.window.ask_to_quit(&mut stage.ui, Unfinished::Program);
    stage.frame();
    assert!(asked && stage.has_text("Quit while a program runs in the terminal?"));
    stage.key("enter");
    assert_eq!(stage.window.next_work(), Some(Work::Quit));
}

#[test]
fn the_terminal_goes_on_when_the_window_is_built_again() {
    let (mut stage, shell) = stage();
    toggle(&mut stage);
    let view = stage.window.view();
    stage.window.set_view(&mut stage.ui, view);
    stage.settle();
    assert!(is_open(&stage));
    assert_eq!(shell.started.borrow().len(), 1);
    let terminal = stage.node(Role::Group, "Terminal").expect("it is open");
    stage.click_at(terminal.bounds.center());
    types(&mut stage, "still here");
    assert_eq!(shell.typed.take(), "still here");
}

#[test]
fn a_small_window_leaves_room_for_files() {
    let (mut stage, _) = stage();
    toggle(&mut stage);
    stage.ui.set_viewport(size(640., 420.), 2.);
    stage.settle();
    assert!(stage.files().bounds.h > 60., "{:?}", stage.files().bounds);
    assert!(stage.node(Role::Button, "Terminal").is_some());
}

#[test]
fn the_terminal_is_a_command_whose_key_can_be_changed() {
    let name = "Open or close the terminal";
    let offers = |stage: &mut Stage| {
        stage.key_with("p", COMMAND);
        let offers = stage.node(Role::ListItem, name).is_some();
        stage.type_text(name);
        offers
    };
    let mut without = Stage::new(Mode::List);
    assert!(!offers(&mut without));
    let (mut stage, shell) = stage();
    assert!(offers(&mut stage));
    stage.key("enter");
    assert!(is_open(&stage));
    let closes = |key: &str| {
        let key = key.parse().expect("a key");
        shell.closes.borrow().as_ref().expect("it started")(&key)
    };
    assert!(closes("f9") && !closes("f10"));
    let keys = [("oryn::ToggleTerminal".into(), vec!["f10".into()])];
    (stage.window).set_shortcuts(&mut stage.ui, keys.into(), None);
    assert!(closes("f10") && !closes("f9"));
    stage.click("b.txt");
    stage.send_key("f10");
    stage.settle();
    assert!(!is_open(&stage));
}

#[test]
fn a_terminal_that_runs_takes_the_colours_that_are_chosen() {
    let (mut stage, shell) = stage();
    toggle(&mut stage);
    types(&mut stage, "ls");
    let mut worn = Vec::new();
    for theme in [Theme::Light, Theme::Dark] {
        let settings = Settings {
            theme: Some(theme),
            ..Settings::default()
        };
        stage.window.set_settings(&mut stage.ui, settings, None);
        stage.settle();
        assert!(is_open(&stage));
        worn.push(shell.worn.take().pop().expect("its colours"));
    }
    assert_ne!(worn[0], worn[1]);
    assert_eq!(shell.started.take().len(), 1, "it is the same shell");
}
