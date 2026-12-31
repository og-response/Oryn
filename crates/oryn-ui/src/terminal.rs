use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{Color, El, Key, NodeId, Role, Slot, Ui, div};
use oryn_words::tr;

use crate::kit::{Kit, at, show};
use crate::message::Message;

const PART: f32 = 0.36;
const LEAST: f32 = 120.;
const MOST: f32 = 360.;
const STARTS: Duration = Duration::from_secs(10);
const ARRIVES: Duration = Duration::from_secs(3);
const LOOKS: Duration = Duration::from_millis(100);

pub trait Shells {
    fn start(&self, order: Order) -> Rc<dyn Shell>;
}

pub trait Shell {
    fn el(&self) -> El;

    fn focus(&self, ui: &mut Ui);

    fn go_to(&self, ui: &mut Ui, folder: &Path) -> bool;

    fn runs_program(&self) -> bool;

    fn dress(&self, ui: &mut Ui, theme: &organza_widgets::Theme);
}

pub type Ended = Box<dyn Fn(&mut Ui, Option<String>)>;

pub struct Order<'a> {
    pub folder: Option<&'a Path>,
    pub theme: organza_widgets::Theme,
    pub closes: Box<dyn Fn(&Key) -> bool>,
    pub close: Box<dyn Fn(&mut Ui)>,
    pub ended: Ended,
}

fn colours(kit: &Kit) -> organza_widgets::Theme {
    let ground = Color {
        a: 1.,
        ..kit.colors.card
    };
    organza_widgets::Theme {
        surface: ground,
        border: ground,
        radius: 0.,
        ..kit.widgets.clone()
    }
}

#[derive(Default)]
pub(crate) struct Drawer {
    shells: Option<Rc<dyn Shells>>,
    shell: Option<Rc<dyn Shell>>,
    slot: Slot,
    shown: bool,
    seen: Option<String>,
    told: Option<String>,
    patient: Option<Instant>,
}

impl Drawer {
    pub fn el(&mut self, kit: &Kit) -> El {
        self.slot = Slot::default();
        let gap = kit.layout.gap();
        let drawer = div()
            .slot(&self.slot)
            .role(Role::Group)
            .access_label(tr!("Terminal"))
            .flex_shrink_0()
            .flex_col()
            .border_t(1.)
            .style(|s| {
                let gap = LengthPercentageAuto::Length(gap);
                (s.margin.top, s.margin.left, s.margin.right) = (gap, gap, gap);
            })
            .overflow_hidden()
            .hidden();
        kit.card(drawer, kit.colors.card)
    }

    pub fn offer(&mut self, shells: Rc<dyn Shells>) {
        self.shells = Some(shells);
    }

    pub fn is_offered(&self) -> bool {
        self.shells.is_some()
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }

    pub fn runs_program(&self) -> bool {
        self.shell
            .as_ref()
            .is_some_and(|shell| shell.runs_program())
    }

    pub fn has_focus(&self, ui: &Ui) -> bool {
        let mut up = std::iter::successors(ui.focused(), |&node| ui.parent(node));
        up.any(|node| self.slot.get() == Some(node))
    }

    pub fn open(&mut self, ui: &mut Ui, kit: &Kit, folder: Option<&str>) {
        let Some(shells) = &self.shells else { return };
        if self.shell.is_none() {
            let (close, ended) = (kit.inbox.clone(), kit.inbox.clone());
            let keys = kit.keys.clone();
            let shell = shells.start(Order {
                folder: folder.map(Path::new),
                theme: colours(kit),
                closes: Box::new(move |key| keys.message(key) == Some(Message::ToggleTerminal)),
                close: Box::new(move |ui| close.send(ui, Message::ToggleTerminal)),
                ended: Box::new(move |ui, why| ended.send(ui, Message::TerminalEnded(why))),
            });
            self.told = folder.map(Into::into);
            self.patient = Some(Instant::now() + STARTS);
            self.shell = Some(shell);
            self.furnish(ui);
        }
        self.seen = None;
        self.show(ui, true);
        self.shell.iter().for_each(|shell| shell.focus(ui));
    }

    pub fn close(&mut self, ui: &mut Ui) {
        self.show(ui, false);
    }

    pub fn end(&mut self, ui: &mut Ui) {
        self.shell = None;
        self.close(ui);
        ui.clear_children(at(&self.slot));
    }

    pub fn come_back(&self, ui: &mut Ui, kit: &Kit) {
        self.furnish(ui);
        if let Some(shell) = &self.shell {
            shell.dress(ui, &colours(kit));
        }
        show(ui, at(&self.slot), Display::Flex, self.shown);
    }

    fn furnish(&self, ui: &mut Ui) {
        if let Some(shell) = &self.shell {
            ui.append(at(&self.slot), shell.el().flex_1());
        }
        self.fit(ui);
    }

    fn show(&mut self, ui: &mut Ui, shown: bool) {
        self.shown = shown;
        show(ui, at(&self.slot), Display::Flex, shown);
    }

    pub fn fit(&self, ui: &mut Ui) {
        let height = (ui.viewport().h * PART).clamp(LEAST, MOST).round();
        let slot: NodeId = at(&self.slot);
        ui.set_style(slot, |s| s.size.height = Dimension::Length(height));
    }

    pub fn follow(&mut self, ui: &mut Ui, folder: Option<&str>, now: Instant) {
        let shell = self.shell.as_ref().filter(|_| self.shown);
        let (Some(shell), Some(folder)) = (shell, folder) else {
            return;
        };
        if self.seen.as_deref() == Some(folder) {
            return;
        }
        if self.told.as_deref() == Some(folder) {
            self.seen = self.told.clone();
        } else if shell.go_to(ui, Path::new(folder)) {
            self.told = Some(folder.into());
            self.seen = self.told.clone();
            self.patient = Some(now + ARRIVES);
        } else if self.patient.is_some_and(|end| now < end) {
            ui.wake_at(now + LOOKS);
        } else {
            self.seen = Some(folder.into());
        }
    }
}
