use std::path::{Path, PathBuf};

use organza::{Color, El, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use organza_files::local_time;
use oryn_words::tr;

use crate::dialog::{self, Bar, button, title};
use crate::format;
use crate::icons::Glyph;
use crate::kind::kind;
use crate::kit::{Kit, SMALL, at, enable, line};
use crate::message::Message;
use crate::symbol::{Frame, Symbol};
use crate::utility::{Finding, Job, Press, Row, Then, Used, Utility};
use crate::work::{Selected, Work};

const WIDTH: f32 = 860.;
const ROW: f32 = 46.;
const ROWS: f32 = 9. * ROW;
const SYMBOL: Frame = Frame {
    width: 24.,
    height: 24.,
    folder: 24.,
    radius: 3.,
};

#[derive(Default)]
struct Cells {
    index: Row,
    press: Slot,
    symbol: Symbol,
    name: Slot,
    place: Slot,
    locate: Slot,
}

pub(crate) struct RecentDialog {
    kit: Kit,
    node: NodeId,
    now: i64,
    files: Vec<Used>,
    folders: Vec<PathBuf>,
    files_note: Slot,
    folders_note: Slot,
    clear: Slot,
    file_rows: VirtualGrid<Cells>,
    folder_rows: VirtualGrid<Cells>,
    bar: Bar,
}

impl RecentDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, now: i64) -> (RecentDialog, Job) {
        let [files, folders, files_note, folders_note, clear] = <[Slot; 5]>::default();
        let bar = Bar::default();
        let part = |words: &str, note: &Slot, body: &Slot| {
            let head = div()
                .flex_row()
                .items_center()
                .gap(10.)
                .px(12.)
                .pb(8.)
                .child(text(words).text_color(kit.colors.muted))
                .child(
                    text("")
                        .slot(note)
                        .role(Role::Status)
                        .text_color(kit.colors.dim),
                );
            div().flex_1().min_w_0().flex_col().child(head).child(
                kit.widgets
                    .scroll_area(div().slot(body).relative())
                    .h(ROWS)
                    .min_h_0(),
            )
        };
        let head = div()
            .flex_row()
            .items_center()
            .px(22.)
            .pt(22.)
            .pb(14.)
            .child(title(tr!("Recent")))
            .child(div().flex_1())
            .child(
                button(
                    kit,
                    tr!("Clear both lists"),
                    Message::InUtility(Press::Empty),
                )
                .slot(&clear),
            );
        let both = div()
            .flex_row()
            .gap(8.)
            .px(10.)
            .child(part(tr!("Files you used last"), &files_note, &files))
            .child(part(tr!("Folders you use often"), &folders_note, &folders));
        let content = div().flex_col().child(head).child(both);
        let node = dialog::open(ui, kit, tr!("Recent"), (WIDTH, None), content, &bar);
        bar.focus(ui);
        bar.offer_cancel(ui, false);
        bar.show(ui, kit, tr!("Close"), true, "", false);
        let grid = |body: &Slot| VirtualGrid::new(at(body), GridShape::rows(ROW));
        let dialog = RecentDialog {
            kit: kit.clone(),
            node,
            now,
            files: Vec::new(),
            folders: Vec::new(),
            file_rows: grid(&files),
            folder_rows: grid(&folders),
            files_note,
            folders_note,
            clear,
            bar,
        };
        enable(ui, at(&dialog.clear), false);
        dialog.say(ui, tr!("Looking"));
        (dialog, Job::ListRecent)
    }

    fn say(&self, ui: &mut Ui, words: &str) {
        let none = |is_empty: bool| if is_empty { words } else { "" };
        ui.set_text(at(&self.files_note), none(self.files.is_empty()));
        ui.set_text(at(&self.folders_note), none(self.folders.is_empty()));
    }

    fn fill(&mut self, ui: &mut Ui) {
        self.file_rows.set_count(self.files.len());
        self.folder_rows.set_count(self.folders.len());
        let some = !(self.files.is_empty() && self.folders.is_empty());
        enable(ui, at(&self.clear), some);
        self.say(ui, tr!("Nothing is here"));
        if ui.focused().is_none() {
            self.bar.focus(ui);
        }
    }
}

fn split(path: &Path) -> Option<(PathBuf, String)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some((path.parent()?.into(), name))
}

impl Utility for RecentDialog {
    fn node(&self) -> NodeId {
        self.node
    }

    fn show(&mut self, ui: &mut Ui, finding: Finding) {
        match finding {
            Finding::Recent { files, folders } => {
                (self.files, self.folders) = (files, folders);
                self.fill(ui);
            }
            Finding::Failed(why) => self.say(ui, &why),
            _ => {}
        }
    }

    fn press(&mut self, ui: &mut Ui, press: Press) -> Then {
        let file = |row: &Row| split(&self.files.get(row.get())?.path);
        match press {
            Press::Open(row) => match file(&row) {
                Some((folder, name)) => Then::Close(Some(Work::Open(Selected {
                    folder: folder.to_string_lossy().into(),
                    names: vec![name],
                }))),
                None => Then::Stay,
            },
            Press::Locate(row) => match file(&row) {
                Some((folder, name)) => Then::Show {
                    folder,
                    name: Some(name),
                },
                None => Then::Stay,
            },
            Press::Enter(row) => match self.folders.get(row.get()) {
                Some(folder) => Then::Show {
                    folder: folder.clone(),
                    name: None,
                },
                None => Then::Stay,
            },
            Press::Empty => {
                self.files.clear();
                self.folders.clear();
                self.fill(ui);
                self.bar.focus(ui);
                Then::Ask(Work::ForgetRecent)
            }
            Press::Confirm => Then::Close(None),
            _ => Then::Stay,
        }
    }

    fn settle(&mut self, ui: &mut Ui) {
        let (kit, files, now) = (&self.kit, &self.files, self.now);
        self.file_rows
            .update(ui, &mut |_| cells(kit, true), &mut |ui, cell| {
                if let Some(Used { path, at }) = files.get(cell.index) {
                    let when = format::date(local_time(*at), now);
                    cell.state.show(ui, kit, cell.index, path, Some(&when));
                }
            });
        let folders = &self.folders;
        self.folder_rows
            .update(ui, &mut |_| cells(kit, false), &mut |ui, cell| {
                if let Some(path) = folders.get(cell.index) {
                    cell.state.show(ui, kit, cell.index, path, None);
                }
            });
    }
}

impl Cells {
    fn show(&self, ui: &mut Ui, kit: &Kit, index: usize, path: &Path, when: Option<&str>) {
        self.index.set(index);
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = name.to_string_lossy();
        let place = path.parent().unwrap_or(path).to_string_lossy();
        let below = match when {
            Some(when) => format!("{when} · {place}"),
            None => place.into_owned(),
        };
        self.symbol
            .show(ui, kit, &kind(&name, when.is_none()), None);
        ui.set_text(at(&self.name), &name);
        ui.set_text(at(&self.place), &below);
        ui.set_access(at(&self.press), |a| {
            a.label = Some(name.to_string());
            a.help = Some(below.clone());
        });
        if let Some(locate) = self.locate.get() {
            let words = tr!("Show {name} in its folder", name = name);
            ui.set_access(locate, |a| a.label = Some(words.clone()));
        }
    }
}

fn cells(kit: &Kit, of_files: bool) -> (El, Cells) {
    let cells = Cells::default();
    let index = || cells.index.clone();
    let press = match of_files {
        true => Press::Open(index()),
        false => Press::Enter(index()),
    };
    let names = div()
        .flex_1()
        .min_w_0()
        .flex_col()
        .child(line("").slot(&cells.name).access_hidden())
        .child(
            line("")
                .slot(&cells.place)
                .text_size(SMALL)
                .text_color(kit.colors.dim)
                .access_hidden(),
        );
    let press = kit
        .control("", Message::InUtility(press))
        .slot(&cells.press)
        .flex_1()
        .min_w_0()
        .h_full()
        .gap(12.)
        .hover_bg(Color::TRANSPARENT)
        .child(cells.symbol.el(kit, SYMBOL))
        .child(names);
    let locate = of_files.then(|| {
        let locate = Message::InUtility(Press::Locate(index()));
        kit.icon_button(Glyph::Folder, 15., "", locate)
            .slot(&cells.locate)
    });
    let el = div()
        .flex_row()
        .items_center()
        .gap(4.)
        .px(12.)
        .rounded(8.)
        .hover_bg(kit.colors.hover)
        .child(press)
        .children(locate);
    (el, cells)
}
