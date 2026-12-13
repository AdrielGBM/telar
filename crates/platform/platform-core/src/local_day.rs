//! The date it is where the user is, as the system's clock and time zone say, with the moment the next one begins, for a native runner to report the date and wake when it turns over.

use std::time::SystemTime;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use web_time::Instant;

use crate::LocalDate;

/// The local date read at one moment, and when, by the wall clock, the next local day begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDay {
    date: LocalDate,
    ends: SystemTime,
}

impl LocalDay {
    /// The day it is now where the user is, or `None` when the system names no time zone it can read.
    pub fn now() -> Option<Self> {
        let zone = TimeZone::try_system()
            .inspect_err(|error| {
                tracing::debug!(%error, "the system's time zone is unknown, so is today's date");
            })
            .ok()?;
        Self::at(Timestamp::now().to_zoned_datetime(zone))
    }

    fn at(now: ZonedDateTime) -> Option<Self> {
        let date = now.date();
        let next_day = now.tomorrow().ok()?.start_of_day().ok()?;
        Some(Self {
            date: LocalDate::new(
                date.year().into(),
                u8::try_from(date.month()).ok()?,
                u8::try_from(date.day()).ok()?,
            )?,
            ends: SystemTime::try_from(next_day.timestamp()).ok()?,
        })
    }

    /// The date it was when this was read.
    pub fn date(&self) -> LocalDate {
        self.date
    }

    /// Whether the next day has begun.
    ///
    /// Asked of the wall clock rather than of a loop's own, which on most systems stands still while the machine sleeps, so the first turn after a night asleep already sees the new day.
    pub fn has_ended(&self) -> bool {
        SystemTime::now() >= self.ends
    }

    /// When a loop should wake to read the next day, on its own clock.
    pub fn wake_at(&self) -> Instant {
        let left = self
            .ends
            .duration_since(SystemTime::now())
            .unwrap_or_default();
        Instant::now() + left
    }
}

#[cfg(test)]
#[path = "local_day.test.rs"]
mod tests;
