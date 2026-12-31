use std::time::{Duration, Instant};

use organza::style::{Display, LengthPercentageAuto};
use organza::{Color, El, FONT_SEMIBOLD, NodeId, Slot, Ui, div, text};
use organza_widgets::Value;
use oryn_words::tr;

use super::{Act, facts_row, middle};
use crate::contents::Sound;
use crate::icons::Glyph;
use crate::kit::{Kit, at, line, show};
use crate::message::Message;

const TILE: f32 = 132.;
const PLAY: f32 = 42.;
const WIDE: f32 = 560.;
const LOOK: Duration = Duration::from_millis(200);
const SKIP: Duration = Duration::from_secs(5);

pub(super) struct SoundView {
    sound: Sound,
    button: Slot,
    play: Slot,
    pause: Slot,
    time: Slot,
    trouble: Slot,
    slider: Value<f32>,
    on: bool,
}

impl SoundView {
    pub fn new(ui: &mut Ui, kit: &Kit, body: NodeId, name: &str, sound: Sound) -> SoundView {
        let view = SoundView {
            sound,
            button: Slot::default(),
            play: Slot::default(),
            pause: Slot::default(),
            time: Slot::default(),
            trouble: Slot::default(),
            slider: Value::new(0.),
            on: false,
        };
        ui.append(body, view.el(kit, name));
        view
    }

    fn el(&self, kit: &Kit, name: &str) -> El {
        let sound = &self.sound;
        let tile = div()
            .size(TILE)
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .justify_center()
            .rounded(24.)
            .bg(kit.colors.accent.opacity(0.16))
            .text_color(kit.colors.accent)
            .child(kit.icon(Glyph::Music, 60.));
        let title = line(sound.title.as_deref().unwrap_or(name))
            .max_w(WIDE)
            .text_size(18.)
            .line_height(24.)
            .font_weight(FONT_SEMIBOLD);
        let by = sound.by.as_deref();
        let by = by.map(|by| line(by).max_w(WIDE).text_color(kit.colors.muted));
        let time = |words: String, slot: &Slot| {
            text(words)
                .slot(slot)
                .whitespace_nowrap()
                .tabular_numbers()
                .flex_shrink_0()
        };
        let slider = sound.length.map(|_| {
            let inbox = kit.inbox.clone();
            let change = move |ui: &mut Ui, to| inbox.send(ui, Message::Quick(Act::Seek(to)));
            let slider = kit.menus.slider(&self.slider, change);
            slider
                .access_label(tr!("Position"))
                .style(|s| s.size.width = organza::style::Dimension::Auto)
                .flex_1()
        });
        let length = sound
            .length
            .map(|length| time(clock(length), &Slot::default()).text_color(kit.colors.muted));
        let controls = div()
            .w_full()
            .style(|s| s.max_size.width = LengthPercentageAuto::Length(WIDE))
            .flex_row()
            .items_center()
            .justify_center()
            .gap(14.)
            .child(round(kit, PLAY, Act::Play).slot(&self.button).children([
                kit.icon(Glyph::Play, 18.).slot(&self.play),
                kit.icon(Glyph::Pause, 18.).slot(&self.pause).hidden(),
            ]))
            .child(time(clock(Duration::ZERO), &self.time))
            .children(slider)
            .children(length);
        middle()
            .gap(18.)
            .child(tile)
            .child(
                div()
                    .flex_col()
                    .items_center()
                    .gap(4.)
                    .child(title)
                    .children(by),
            )
            .child(controls)
            .child(facts_row(kit, &sound.facts))
            .child(
                text("")
                    .slot(&self.trouble)
                    .text_center()
                    .text_color(kit.colors.danger)
                    .hidden(),
            )
    }

    pub fn play(&mut self, ui: &mut Ui) {
        if self.on {
            self.sound.player.pause();
        } else {
            self.sound.player.play();
        }
        ui.request_frame();
    }

    pub fn seek(&mut self, ui: &mut Ui, to: f32) {
        if let Some(length) = self.sound.length {
            self.sound.player.seek(length.mul_f32(to.clamp(0., 1.)));
            ui.request_frame();
        }
    }

    pub fn skip(&mut self, ui: &mut Ui, forward: bool) {
        let now = self.sound.player.heard().at;
        let to = if forward {
            now + SKIP
        } else {
            now.saturating_sub(SKIP)
        };
        let to = self.sound.length.map_or(to, |length| to.min(length));
        self.sound.player.seek(to);
        ui.request_frame();
    }

    pub fn settle(&mut self, ui: &mut Ui, now: Instant) {
        let heard = self.sound.player.heard();
        ui.set_text(at(&self.time), &clock(heard.at));
        if let Some(length) = self.sound.length.filter(|length| !length.is_zero()) {
            self.slider
                .set(ui, heard.at.as_secs_f32() / length.as_secs_f32());
        }
        show(
            ui,
            at(&self.trouble),
            Display::Block,
            heard.trouble.is_some(),
        );
        if let Some(why) = &heard.trouble {
            ui.set_text(at(&self.trouble), why);
        }
        if heard.on != self.on {
            self.on = heard.on;
            show(ui, at(&self.play), Display::Block, !heard.on);
            show(ui, at(&self.pause), Display::Block, heard.on);
            let label = if heard.on { tr!("Pause") } else { tr!("Play") };
            ui.set_access(at(&self.button), |a| a.label = Some(label.into()));
        }
        if heard.on {
            ui.wake_at(now + LOOK);
        }
    }
}

pub(super) fn round(kit: &Kit, size: f32, act: Act) -> El {
    kit.control(tr!("Play"), Message::Quick(act))
        .size(size)
        .justify_center()
        .rounded_full()
        .bg(kit.colors.fill)
        .hover_bg(kit.colors.fill.opacity(0.85))
        .text_color(Color::WHITE)
        .focus_ring(kit.colors.accent, 2., 2.)
}

pub(super) fn clock(at: Duration) -> String {
    let seconds = at.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_has_hours_only_when_there_are_some() {
        let clocks = [0, 65, 3600 * 3 + 7 * 60 + 9].map(|s| clock(Duration::from_secs(s)));
        assert_eq!(clocks, ["0:00", "1:05", "3:07:09"]);
    }
}
