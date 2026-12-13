//! A day of the calendar, as it is where the user is.

/// A day of the Gregorian calendar: a year, a month from 1 to 12 and a day that month has in that year. Built only through [`LocalDate::new`], so every value names a day that exists. Dates order from earliest to latest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalDate {
    year: i32,
    month: u8,
    day: u8,
}

impl LocalDate {
    /// The date `day` of `month` in `year`, or `None` when that month has no such day: a month outside 1 to 12, a day 0, or one past the month's last, February 29 only in a leap year.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let last = days_in_month(year, month)?;
        (1..=last)
            .contains(&day)
            .then_some(Self { year, month, day })
    }

    /// The year, negative before year 1 the way astronomers count, with year 0 the one before it.
    pub fn year(self) -> i32 {
        self.year
    }

    /// The month, 1 for January through 12 for December.
    pub fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        self.day
    }
}

fn days_in_month(year: i32, month: u8) -> Option<u8> {
    Some(match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => return None,
    })
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

#[cfg(test)]
#[path = "local_date.test.rs"]
mod tests;
