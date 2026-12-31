use std::io;
use std::path::Path;
use std::time::SystemTime;

use oryn_core::set_date;
use oryn_ui::Moment;
use oryn_ui::host::Dates;

pub struct DiskDates;

impl Dates for DiskDates {
    fn time_of(&self, at: Moment) -> Result<SystemTime, String> {
        set_date::local((at.year, at.month, at.day), (at.hour, at.minute, at.second))
    }

    fn set(&self, path: &Path, at: SystemTime) -> io::Result<SystemTime> {
        set_date::set_modified(path, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::tests::Room;

    #[test]
    fn a_file_and_a_folder_get_the_date_of_the_clock_here() {
        let room = Room::new("dates");
        let file = room.0.join("a.txt");
        std::fs::write(&file, "a").expect("a file");
        let mut at = Moment {
            year: 2024,
            month: 2,
            day: 29,
            hour: 12,
            minute: 5,
            second: 9,
        };
        let time = DiskDates.time_of(at).expect("it is a time");
        assert_eq!(set_date::show_local(time), "2024-02-29 12:05:09");
        for path in [&file, &room.0] {
            assert_eq!(DiskDates.set(path, time).expect("it is set"), time);
            assert_eq!(set_date::modified(path).expect("its date"), time);
        }
        at.year = 2023;
        assert!(DiskDates.time_of(at).is_err());
    }
}
