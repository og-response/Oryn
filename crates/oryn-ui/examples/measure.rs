//! Measures what the main thread does for each act of the user, without a
//! window: `cargo run --release --example measure -- <folder>`
//!
//! A time is that of a whole frame: the act, the layout and the list of what
//! to draw. The work of Metal comes on top.

#[cfg(target_os = "macos")]
#[path = "../src/bin/oryn-window/browser.rs"]
mod browser;
#[cfg(target_os = "macos")]
#[allow(dead_code, reason = "it does no work with files")]
#[path = "../src/bin/oryn-window/work.rs"]
mod work;

#[cfg(target_os = "macos")]
fn main() {
    use std::path::Path;

    let Some(folder) = std::env::args()
        .nth(1)
        .and_then(|f| Path::new(&f).canonicalize().ok())
    else {
        eprintln!("usage: measure <folder>");
        std::process::exit(2);
    };
    if let Err(trouble) = browser::list(&folder) {
        eprintln!("{trouble}");
        std::process::exit(1);
    }
    for mode in [oryn_ui::Mode::List, oryn_ui::Mode::Grid] {
        run::all(&folder, mode);
    }
}

#[cfg(target_os = "macos")]
mod run {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use organza::{EditCommand, Event, Key, KeyModifiers, Role, WindowOptions, point};
    use organza_macos::Headless;
    use oryn_ui::{Mode, View};

    use crate::browser::{self, Browser};

    const COMMAND: KeyModifiers = KeyModifiers {
        shift: false,
        control: false,
        option: false,
        command: true,
    };

    pub fn all(folder: &Path, mode: Mode) {
        println!("{mode:?}");
        report("read the folder, on a thread", 5, |_| {
            drop(browser::list(folder))
        });
        let options = WindowOptions {
            width: 1440.,
            height: 900.,
            ..Default::default()
        };
        let view = View {
            mode,
            ..View::default()
        };
        let start = Instant::now();
        let mut app = Headless::new(&options, 2., |ui| {
            Box::new(Browser::new(ui, folder, view, || {}))
        })
        .expect("a Mac with Metal");
        app.frame();
        println!("  {:32} {:>10.1?}", "build the window", start.elapsed());
        // The slowest of these frames is the one that takes the listing.
        let mut slowest = Duration::ZERO;
        while !app
            .ui()
            .access_tree()
            .iter()
            .any(|n| n.label.ends_with(" items") || n.label == "1 item")
        {
            let start = Instant::now();
            app.frame();
            slowest = slowest.max(start.elapsed());
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("  {:32} {slowest:>10.1?}", "show the folder");

        let (row, pos) = (
            if mode == Mode::List { 33. } else { 131. },
            point(600., 400.),
        );
        app.ui().dispatch(Event::MouseMove { pos });
        for rows in [1., 5.] {
            let name = format!("scroll by {rows} rows");
            report(&name, 1000, |i| {
                let y = if i / 20 % 2 == 0 {
                    row * rows
                } else {
                    -row * rows
                };
                app.ui().dispatch(Event::Scroll {
                    pos,
                    delta: point(0., y),
                });
                app.frame();
            });
        }
        let plain = KeyModifiers::default();
        report("select the next file", 500, |i| {
            press(
                &mut app,
                if i / 100 % 2 == 0 { "down" } else { "up" },
                plain,
            )
        });
        report("select all, then nothing", 50, |_| {
            press(&mut app, "a", COMMAND);
            press(&mut app, "escape", plain);
        });
        report("list to grid to list", 50, |_| {
            press(&mut app, "2", COMMAND);
            press(&mut app, "1", COMMAND);
        });
        press(&mut app, "1", COMMAND);
        let sorts = app.ui().access_tree().into_iter();
        let sorts: Vec<_> = sorts
            .filter(|n| n.role == Role::Button && n.can_press)
            .filter(|n| ["Modified", "Size", "Name"].contains(&n.label.as_str()))
            .map(|n| n.id)
            .collect();
        for (name, id) in ["name", "date", "size"].iter().zip(sorts) {
            report(&format!("sort by {name}"), 20, |_| {
                app.ui().access_press(id);
                app.frame();
            });
        }
        press(&mut app, "f", COMMAND);
        report("search: type or delete a letter", 40, |i| {
            app.ui().edit(match i % 2 {
                0 => EditCommand::Insert("7".into()),
                _ => EditCommand::Delete(organza::Motion::Left),
            });
            app.frame();
        });
        report("a frame with nothing to do", 200, |_| app.frame());
    }

    fn press(app: &mut Headless, name: &str, held: KeyModifiers) {
        app.key(&Key {
            name: name.into(),
            command: held.command,
            ..Key::default()
        });
        app.frame();
    }

    /// Runs `act` a number of times and prints the median and the slow end.
    fn report(name: &str, times: usize, mut act: impl FnMut(usize)) {
        let mut took: Vec<Duration> = (0..times)
            .map(|i| {
                let start = Instant::now();
                act(i);
                start.elapsed()
            })
            .collect();
        took.sort();
        let at = |share: f64| took[((times - 1) as f64 * share) as usize];
        println!(
            "  {name:32} {:>10.1?} {:>10.1?} (95%) {:>10.1?} (max)",
            at(0.5),
            at(0.95),
            at(1.)
        );
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("this example runs on macOS");
}
