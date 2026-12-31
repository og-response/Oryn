use std::fmt;

use organza::{NodeId, Slot, Ui, div};
use oryn_words::tr;

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::format::civil;
use crate::kit::{Kit, at};
use crate::work::{Selected, Work};

const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Moment {
    fn of(local: i64) -> Moment {
        let (year, month, day) = civil(local.div_euclid(DAY));
        let clock = local.rem_euclid(DAY) as u32;
        Moment {
            year: year as i32,
            month: month as u32,
            day: day as u32,
            hour: clock / 3600,
            minute: clock / 60 % 60,
            second: clock % 60,
        }
    }

    fn read(text: &str) -> Result<Moment, &'static str> {
        let shape = tr!("Type it as 2026-12-31 18:30");
        let (date, clock) = match text.trim().split_once(char::is_whitespace) {
            Some((date, clock)) => (date, clock.trim_start()),
            None => (text.trim(), "00:00"),
        };
        let date = numbers(date, '-', &[4, 2, 2]).ok_or(shape)?;
        let clock = numbers(clock, ':', &[2, 2, 2])
            .or_else(|| numbers(clock, ':', &[2, 2]))
            .ok_or(shape)?;
        let (year, month, day) = (date[0], date[1], date[2]);
        if !(1..=12).contains(&month) || !(1..=days(year, month)).contains(&day) {
            return Err(tr!("There is no such day"));
        }
        let second = clock.get(2).copied().unwrap_or(0);
        if clock[0] > 23 || clock[1] > 59 || second > 59 {
            return Err(tr!("There is no such time"));
        }
        Ok(Moment {
            year: year as i32,
            month,
            day,
            hour: clock[0],
            minute: clock[1],
            second,
        })
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

fn numbers(text: &str, between: char, widths: &[usize]) -> Option<Vec<u32>> {
    let parts: Vec<_> = text.split(between).collect();
    let fits = |(part, width): (&&str, &usize)| {
        part.len() == *width && part.bytes().all(|b| b.is_ascii_digit())
    };
    if parts.len() != widths.len() || !parts.iter().zip(widths).all(fits) {
        return None;
    }
    parts.iter().map(|part| part.parse().ok()).collect()
}

fn days(year: u32, month: u32) -> u32 {
    let leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub(crate) struct DateDialog {
    kit: Kit,
    pub node: NodeId,
    files: Selected,
    date: Slot,
    bar: Bar,
}

impl DateDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, files: Selected, now: i64) -> DateDialog {
        let (date, bar) = (Slot::default(), Bar::default());
        let words = tr!("Change the date of {what}", what = files.words());
        let label = tr!("Modified, in the time of this computer");
        let start = Moment::of(now).to_string();
        let content = div()
            .flex_col()
            .gap(14.)
            .p(22.)
            .child(title(&words))
            .child(labelled(kit, label, field(kit, label, &start, &date)));
        let node = dialog::open(ui, kit, &words, (440., None), content, &bar);
        ui.focus(at(&date));
        ui.set_input_selection(at(&date), 0..start.len());
        let dialog = DateDialog {
            kit: kit.clone(),
            node,
            files,
            date,
            bar,
        };
        dialog.show(ui);
        dialog
    }

    pub fn show(&self, ui: &mut Ui) {
        let trouble = Moment::read(&typed(ui, &self.date)).err();
        let (works, note) = (trouble.is_none(), trouble.unwrap_or_default());
        self.bar
            .show(ui, &self.kit, tr!("Change"), works, note, true);
    }

    pub fn work(&self, ui: &Ui) -> Result<Work, ()> {
        let at = Moment::read(&typed(ui, &self.date)).map_err(drop)?;
        Ok(Work::SetDate {
            files: self.files.clone(),
            at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_read_as_it_is_written() {
        for local in [0, -1, 1_790_337_600, 1_709_164_799, 951_782_400] {
            let moment = Moment::of(local);
            assert_eq!(Moment::read(&moment.to_string()), Ok(moment), "{local}");
        }
        assert_eq!(Moment::of(951_782_400).to_string(), "2000-02-29 00:00:00");
        let short = |text| Moment::read(text).map(|moment| moment.to_string());
        assert_eq!(short(" 2026-12-02 "), Ok("2026-12-02 00:00:00".into()));
        assert_eq!(short("2026-12-02  14:05"), Ok("2026-12-02 14:05:00".into()));
    }

    #[test]
    fn what_is_no_date_is_told() {
        for (text, why) in [
            ("", "Type it"),
            ("2026-1-2", "Type it"),
            ("02.12.2026", "Type it"),
            ("2026-12-02T14:05", "Type it"),
            ("2026-12-02 14", "Type it"),
            ("2026-12-02 14:05:09 x", "Type it"),
            ("2026-+1-02", "Type it"),
            ("2026-13-01", "There is no such day"),
            ("2026-00-01", "There is no such day"),
            ("2026-04-31", "There is no such day"),
            ("2025-02-29", "There is no such day"),
            ("1900-02-29", "There is no such day"),
            ("2026-12-02 24:00", "There is no such time"),
            ("2026-12-02 23:60", "There is no such time"),
            ("2026-12-02 23:59:60", "There is no such time"),
        ] {
            let told = Moment::read(text).expect_err(text);
            assert!(told.starts_with(why), "{text}: {told}");
        }
    }
}
