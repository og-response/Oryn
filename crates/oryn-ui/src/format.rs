//! Sizes and dates as the window writes them.

use std::time::Duration;

use organza_files::local_time;
pub(crate) use oryn_words::number;
use oryn_words::{decimal, later, tr, translated};

/// A size in decimal units, as the Finder counts: `973 KB`, `4.6 MB`, `50 MB`.
pub(crate) fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    let scaled = |unit: f64| match bytes / unit {
        v if v >= 9.95 => format!("{v:.0}"),
        v => decimal(v),
    };
    if bytes >= 999.5e9 {
        tr!("{size} TB", size = scaled(1e12))
    } else if bytes >= 999.5e6 {
        tr!("{size} GB", size = scaled(1e9))
    } else if bytes >= 999.5e3 {
        tr!("{size} MB", size = scaled(1e6))
    } else if bytes > 0. {
        tr!("{size} KB", size = (bytes / 1e3).max(1.).round())
    } else {
        "–".into()
    }
}

/// A count of things: `1 item`, `12 items`.
pub fn items(count: usize) -> String {
    tr!("{count} item", "{count} items", count = count)
}

const DAY: i64 = 86_400;
const MONTHS: [&str; 12] = [
    later!("Jan"),
    later!("Feb"),
    later!("Mar"),
    later!("Apr"),
    later!("May"),
    later!("Jun"),
    later!("Jul"),
    later!("Aug"),
    later!("Sep"),
    later!("Oct"),
    later!("Nov"),
    later!("Dec"),
];

/// The days from 1 January 1970 to that of `at`.
pub(crate) fn day(at: i64) -> i64 {
    at.div_euclid(DAY)
}

/// A date for someone whose clock shows `now`: `Today, 14:05`,
/// `Yesterday, 09:30`, `21 Sep, 17:31`, and with the year when it is another one.
pub(crate) fn date(at: i64, now: i64) -> String {
    let seconds = at.rem_euclid(DAY);
    let time = format!("{:02}:{:02}", seconds / 3600, seconds / 60 % 60);
    let (that, today) = (day(at), day(now));
    if that == today {
        return tr!("Today, {time}", time = time);
    }
    if that == today - 1 {
        return tr!("Yesterday, {time}", time = time);
    }
    let (year, month, date) = civil(that);
    let month = translated(MONTHS[month as usize - 1]);
    if year == civil(today).0 {
        tr!(
            "{day} {month}, {time}",
            day = date,
            month = month,
            time = time
        )
    } else {
        tr!(
            "{day} {month} {year}, {time}",
            day = date,
            month = month,
            year = year,
            time = time,
        )
    }
}

pub(crate) fn modified(at: i64, now: i64) -> String {
    match at {
        0 => "–".into(),
        at => date(local_time(at), now),
    }
}

/// The year, the month and the day of the month, `days` after 1 January 1970.
/// The years are counted from 1 March, so a leap day is the last day of one.
/// See "chrono-Compatible Low-Level Date Algorithms" by Howard Hinnant.
pub(crate) fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day = z.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let from_march = (5 * day + 2) / 153;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    let year = year + era * 400 + i64::from(month <= 2);
    (year, month, day - (153 * from_march + 2) / 5 + 1)
}

pub(crate) fn clock(at: Duration) -> String {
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
    fn a_date_that_nobody_knows_is_a_dash() {
        assert_eq!(modified(0, 0), "–");
        assert_eq!(modified(86_400 * 3, 0), date(local_time(86_400 * 3), 0));
    }

    #[test]
    fn sizes_have_one_decimal_below_ten_and_never_four_digits() {
        let cases = [
            (0, "–"),
            (1, "1 KB"),
            (973_400, "973 KB"),
            (999_600, "1.0 MB"),
            (4_600_000, "4.6 MB"),
            (9_960_000, "10 MB"),
            (50_000_000, "50 MB"),
            (999_700_000, "1.0 GB"),
            (18_400_000_000, "18 GB"),
            (2_500_000_000_000, "2.5 TB"),
        ];
        for (bytes, text) in cases {
            assert_eq!(size(bytes), text, "{bytes}");
        }
    }

    #[test]
    fn dates_near_now_have_names_and_dates_of_other_years_have_the_year() {
        // 25 September 2026, 12:00.
        let now = 1_790_337_600;
        assert_eq!(date(now + 60, now), "Today, 12:01");
        assert_eq!(date(now - 12 * 3600 - 1, now), "Yesterday, 23:59");
        assert_eq!(date(now - 4 * DAY, now), "21 Sep, 12:00");
        assert_eq!(date(0, now), "1 Jan 1970, 00:00");
        assert_eq!(date(-1, now), "31 Dec 1969, 23:59");
        assert_eq!(date(1_709_164_800, now), "29 Feb 2024, 00:00");
    }

    #[test]
    fn one_item_is_not_items() {
        assert_eq!(
            (items(0), items(1), items(2)),
            ("0 items".into(), "1 item".into(), "2 items".into())
        );
    }
}
