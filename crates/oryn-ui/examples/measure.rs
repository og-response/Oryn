fn main() {
    use std::path::Path;

    use oryn_ui::host::list;

    let Some(folder) = std::env::args()
        .nth(1)
        .and_then(|f| organza_files::real_path(Path::new(&f)).ok())
    else {
        eprintln!("usage: measure <folder>");
        std::process::exit(2);
    };
    if let Err(trouble) = list(&folder) {
        eprintln!("{trouble}");
        std::process::exit(1);
    }
    for mode in [
        oryn_ui::Mode::List,
        oryn_ui::Mode::Grid,
        oryn_ui::Mode::Columns,
    ] {
        run::all(&folder, mode);
    }
}

mod run {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use organza::{EditCommand, Event, Key, KeyModifiers, Role, WindowOptions, point};
    use organza_desktop::Headless;
    use oryn_ui::host::{Browser, list};
    use oryn_ui::{FileView, Mode, View};

    const COMMAND: KeyModifiers = KeyModifiers {
        shift: false,
        control: false,
        option: false,
        command: true,
    };

    pub fn all(folder: &Path, mode: Mode) {
        println!("{mode:?}");
        report("read the folder, on a thread", 5, |_| drop(list(folder)));
        let options = WindowOptions {
            width: 1440.,
            height: 900.,
            ..Default::default()
        };
        let view = View::default();
        let files = FileView {
            mode,
            ..FileView::default()
        };
        let start = Instant::now();
        let mut app = Headless::new(&options, 2., |ui| {
            Box::new(Browser::new(ui, folder, None, view, files, || {}))
        })
        .expect("a system that can draw");
        app.frame();
        println!("  {:32} {:>10.1?}", "build the window", start.elapsed());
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

        let row = if mode == Mode::Grid { 131. } else { 33. };
        let tiles = app.ui().access_tree().into_iter();
        let pos = tiles
            .filter(|n| n.role == Role::ListItem)
            .map(|n| n.bounds.center())
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .map_or(point(600., 400.), |tile| point(tile.x, 400.));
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
        if mode == Mode::Columns {
            report("a frame with nothing to do", 200, |_| app.frame());
            return;
        }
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
