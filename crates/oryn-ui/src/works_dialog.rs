use organza::style::Display;
use organza::{El, NodeId, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{self, Bar, title};
use crate::kit::{Kit, at, show};
use crate::message::Message;
use crate::work::{Phase, Running};

const ROWS: f32 = 336.;

pub(crate) struct WorksDialog {
    kit: Kit,
    pub node: NodeId,
    body: Slot,
    rows: Vec<Row>,
}

struct Row {
    job: u64,
    words: Slot,
    about: Slot,
    pause: Slot,
    go_on: Slot,
}

impl WorksDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, works: &[Running]) -> WorksDialog {
        let (body, bar) = (Slot::default(), Bar::default());
        let words = tr!("Work on files");
        let head = div().flex_shrink_0().px(24.).pt(22.).pb(14.);
        let rows = div().slot(&body).flex_col().role(Role::List);
        let content = div()
            .flex_col()
            .child(head.child(title(words)))
            .child(kit.widgets.scroll_area(rows).max_h(ROWS).min_h_0());
        let node = dialog::open(ui, kit, words, (620., None), content, &bar);
        bar.show(ui, kit, tr!("Close"), true, "", false);
        bar.offer_cancel(ui, false);
        bar.focus(ui);
        let mut dialog = WorksDialog {
            kit: kit.clone(),
            node,
            body,
            rows: Vec::new(),
        };
        dialog.show(ui, works);
        dialog
    }

    pub fn show(&mut self, ui: &mut Ui, works: &[Running]) {
        let known = self.rows.iter().map(|row| row.job);
        if !known.eq(works.iter().map(|work| work.job)) {
            ui.clear_children(at(&self.body));
            self.rows.clear();
            for work in works {
                let (el, row) = Row::new(&self.kit, work.job);
                ui.append(at(&self.body), el);
                self.rows.push(row);
            }
        }
        for (row, work) in self.rows.iter().zip(works) {
            row.show(ui, work);
        }
    }
}

impl Row {
    fn new(kit: &Kit, job: u64) -> (El, Row) {
        let row = Row {
            job,
            words: Slot::default(),
            about: Slot::default(),
            pause: Slot::default(),
            go_on: Slot::default(),
        };
        let button = |label, message| {
            kit.text_button(label, "", message)
                .text_color(kit.colors.accent)
        };
        let words = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .child(text("").slot(&row.words).truncate_middle())
            .child(
                text("")
                    .slot(&row.about)
                    .truncate_middle()
                    .text_color(kit.colors.muted)
                    .hidden(),
            );
        let el = div()
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(4.)
            .pl(24.)
            .pr(16.)
            .py(8.)
            .border_t(1.)
            .border_color(kit.colors.line)
            .child(words)
            .child(button(tr!("Pause"), Message::PauseWork(job, true)).slot(&row.pause))
            .child(button(tr!("Continue"), Message::PauseWork(job, false)).slot(&row.go_on))
            .child(button(tr!("Stop"), Message::StopWork(job)));
        (el, row)
    }

    fn show(&self, ui: &mut Ui, work: &Running) {
        let stage = match work.stage {
            Phase::Runs => "",
            Phase::Paused => tr!("Paused"),
            Phase::Waits => tr!("Waiting"),
        };
        ui.set_text(at(&self.words), &work.words);
        let about = [&work.files, stage].map(str::to_string);
        let about: Vec<_> = about.into_iter().filter(|part| !part.is_empty()).collect();
        ui.set_text(at(&self.about), &about.join(". "));
        show(ui, at(&self.about), Display::Block, !about.is_empty());
        let runs = work.stage == Phase::Runs;
        show(ui, at(&self.pause), Display::Flex, runs);
        let paused = work.stage == Phase::Paused;
        show(ui, at(&self.go_on), Display::Flex, paused);
    }
}
