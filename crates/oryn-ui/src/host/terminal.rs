use std::io;
use std::path::Path;
use std::process::ExitStatus;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{El, Ui, View, div};
use organza_terminal::{Terminal, TerminalOptions, shell};
use organza_widgets::Theme;
use oryn_words::tr;

use super::work::why;
use crate::terminal::{Order, Shell, Shells};

const TEXT: f32 = 12.5;
const AT_ONCE: Duration = Duration::from_secs(2);

pub struct SystemShells;

impl Shells for SystemShells {
    fn start(&self, order: Order) -> Rc<dyn Shell> {
        let mut command = shell();
        if let Some(folder) = order.folder.filter(|folder| folder.is_dir()) {
            command.current_dir(folder);
        }
        let (key_closes, close) = (order.closes, order.close);
        let (ended, start) = (order.ended, Instant::now());
        let terminal = Terminal::run(&order.theme, command)
            .options(options())
            .on_key(move |ui, terminal, key| {
                let closes = key_closes(key) && !terminal.runs_program();
                if closes {
                    close(ui);
                }
                closes
            })
            .on_exit(move |ui, end| ended(ui, trouble(end, start.elapsed())));
        let shown = terminal.clone();
        let view = View::new(None, move |theme: &Option<Theme>, _| match theme {
            Some(theme) => Terminal::run(theme, shell())
                .options(options())
                .el()
                .flex_1(),
            None => shown.el().flex_1(),
        });
        Rc::new(Dressed { terminal, view })
    }
}

struct Dressed {
    terminal: Terminal,
    view: View<Option<Theme>>,
}

fn options() -> TerminalOptions {
    TerminalOptions {
        text_size: TEXT,
        ..TerminalOptions::default()
    }
}

impl Shell for Dressed {
    fn el(&self) -> El {
        div().flex_col().min_h_0().child(self.view.el())
    }

    fn focus(&self, ui: &mut Ui) {
        self.terminal.focus(ui);
    }

    fn go_to(&self, ui: &mut Ui, folder: &Path) -> bool {
        self.terminal.go_to_folder(ui, folder)
    }

    fn runs_program(&self) -> bool {
        self.terminal.runs_program()
    }

    fn dress(&self, ui: &mut Ui, theme: &Theme) {
        self.view.update(ui, |worn| *worn = Some(theme.clone()));
    }
}

fn trouble(end: io::Result<ExitStatus>, after: Duration) -> Option<String> {
    match end {
        Err(error) => Some(tr!("The terminal did not start: {why}", why = why(&error))),
        Ok(status) if !status.success() && after < AT_ONCE => Some(tr!(
            "The terminal closed right after its start ({status})",
            status = status
        )),
        Ok(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::thread;

    use organza::text::FakeText;
    use organza::{EditCommand, Key, size};
    use organza_shell::queue;
    use organza_terminal::TerminalColors;

    use super::*;

    type Ends = Rc<RefCell<Vec<Option<String>>>>;

    struct Desk {
        ui: Ui,
        shell: Rc<dyn Shell>,
        ends: Ends,
        closed: Rc<RefCell<u32>>,
    }

    impl Desk {
        fn new(folder: &Path) -> Desk {
            let (ends, closed) = (Ends::default(), Rc::new(RefCell::new(0)));
            let (heard, closes) = (ends.clone(), closed.clone());
            let shell = SystemShells.start(Order {
                folder: Some(folder),
                theme: organza_widgets::Theme::dark(),
                closes: Box::new(|key| key.to_string() == "f9"),
                close: Box::new(move |_| *closes.borrow_mut() += 1),
                ended: Box::new(move |_, why| heard.borrow_mut().push(why)),
            });
            let page = div().size_full().flex_col().child(shell.el().flex_1());
            let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 300.), 1., page);
            ui.prepare();
            shell.focus(&mut ui);
            Desk {
                ui,
                shell,
                ends,
                closed,
            }
        }

        fn until(&mut self, what: &str, mut done: impl FnMut(&mut Desk) -> bool) {
            let start = Instant::now();
            while !done(self) {
                assert!(start.elapsed() < Duration::from_secs(30), "{what}");
                let jobs = queue::take(self.ui.window_id());
                jobs.into_iter().for_each(|job| job(&mut self.ui));
                self.ui.advance_to(Instant::now());
                self.ui.prepare();
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn press(&mut self, key: &str) -> bool {
            let key: Key = key.parse().expect("a key");
            self.ui.key_first(&key) || self.ui.key(&key)
        }

        fn run(&mut self, line: &str) {
            self.ui.edit(EditCommand::Insert(line.into()));
            self.press("enter");
        }
    }

    #[test]
    fn the_shell_of_the_user_goes_along_and_ends() {
        let folder = std::env::temp_dir().join(format!("oryn-terminal-{}", std::process::id()));
        let other = folder.join("it's another");
        fs::create_dir_all(&other).expect("a folder");
        let mut desk = Desk::new(&folder);
        desk.until("it does not go", |desk| {
            desk.shell.go_to(&mut desk.ui, &other)
        });
        desk.run("mkdir made");
        desk.until("nothing is made", |_| other.join("made").is_dir());
        desk.until("it does not end", |desk| !desk.shell.runs_program());
        assert!(!folder.join("made").exists());

        for theme in [Theme::light(), Theme::dark()] {
            desk.shell.dress(&mut desk.ui, &theme);
            desk.ui.prepare();
            let mut nodes = vec![desk.ui.root()];
            let mut painted = false;
            while let Some(node) = nodes.pop() {
                let paint = desk.ui.paint(node).expect("a node");
                painted |= paint.bg == TerminalColors::of(&theme).background;
                nodes.extend(desk.ui.children(node));
            }
            assert!(painted, "it has the colours of before");
        }

        assert!(desk.press("f9"));
        assert_eq!(*desk.closed.borrow(), 1);
        desk.run(if cfg!(windows) {
            "ping -n 60 127.0.0.1"
        } else {
            "sleep 60"
        });
        desk.until("no program", |desk| desk.shell.runs_program());
        assert!(!desk.shell.go_to(&mut desk.ui, &folder));
        desk.press("f9");
        assert_eq!(*desk.closed.borrow(), 1, "the program gets the key");
        desk.press(if cfg!(target_os = "macos") {
            "ctrl-c"
        } else {
            "cmd-c"
        });
        desk.until("it does not go back", |desk| {
            desk.shell.go_to(&mut desk.ui, &folder)
        });
        desk.run("exit");
        desk.until("no end", |desk| !desk.ends.borrow().is_empty());
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn only_an_end_that_is_none_of_the_user_is_told() {
        let (soon, later) = (Duration::from_millis(20), Duration::from_secs(60));
        let end = |code: i32| {
            #[cfg(unix)]
            use std::os::unix::process::ExitStatusExt;
            #[cfg(windows)]
            use std::os::windows::process::ExitStatusExt;
            #[cfg(unix)]
            let code = code << 8;
            #[cfg(windows)]
            let code = code as u32;
            Ok(ExitStatus::from_raw(code))
        };
        assert_eq!(trouble(end(0), soon), None);
        assert_eq!(trouble(end(1), later), None);
        let words = trouble(end(1), soon).expect("it is told");
        assert!(words.contains("right after its start"), "{words}");
        let none = io::Error::from(io::ErrorKind::NotFound);
        let words = trouble(Err(none), later).expect("it is told");
        assert!(words.starts_with("The terminal did not start: "), "{words}");
    }

    #[test]
    fn a_folder_that_is_gone_does_not_keep_the_shell_from_starting() {
        let mut desk = Desk::new(Path::new("/no/such/folder"));
        let there = std::env::temp_dir();
        desk.until("it does not go", |desk| {
            desk.shell.go_to(&mut desk.ui, &there)
        });
        assert!(desk.ends.borrow().is_empty());
    }
}
