use std::ops::RangeInclusive;
use std::rc::Rc;

use icu_datetime::fieldsets::T;
use icu_datetime::input::Time;
use icu_datetime::{DateTimeFormatterPreferences, NoCalendarFormatter};
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_decimal::options::GroupingStrategy;
use icu_locale_core::Locale;
use writeable::{Part, Writeable};

use telar::HourCycle;
use telar::i18n::Direction;

use crate::locale::active_locale;
use crate::pieces::Pieces;

/// A part of a time of day as it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeField {
    /// The hour, as the clock counts it: from 0 to 23, or from 1 to 12 beside a [`Period`](Self::Period).
    Hour,
    /// The minute of the hour.
    Minute,
    /// The second of the minute.
    Second,
    /// Whether the hour is before noon or after it, written where the clock counts twelve hours.
    Period,
}

/// A piece of a time of day as the locale writes it: a part of it, or what stands between two parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimePiece {
    /// A part of the time.
    Field(TimeField),
    /// What is written between parts: ":", ".", a space before the period.
    Between(String),
}

/// Times of day as they are written where the user is: the order of their parts and the marks between them, the hours the clock counts, what the two halves of the day are called, and the digits. Twelve hours or twenty-four, and the digits, are those of the regional preferences in force ([`telar::use_regional_preferences`]) where they set any, and the locale's elsewhere.
///
/// Every time in and out is a [`Time`] counted from midnight to 23:59:59, so what an application keeps never depends on the clock it is shown on. Read with [`Clock::current`], which follows the active locale and those preferences reactively.
#[derive(Clone)]
pub struct Clock(Rc<Kept>);

struct Kept {
    locale: Locale,
    cycle: Option<HourCycle>,
    minutes: Vec<TimePiece>,
    seconds: Vec<TimePiece>,
    reads: Direction,
    hours: RangeInclusive<u8>,
    periods: [String; 2],
    numbers: DecimalFormatter,
    short: NoCalendarFormatter<T>,
    long: NoCalendarFormatter<T>,
}

/// Why loading compiled data cannot fail: a locale it has nothing for falls back through its parents to the root locale, which it always holds.
const RESOLVES: &str = "compiled data resolves every locale to the root at worst";

telar::dropless_thread_local! {
    static SHOWN: released Vec<Clock> = Vec::new();
}

impl Clock {
    /// The clock of the active locale and the regional preferences in force, read reactively, or with `cycle` counting the hours it names whatever they say, as a timetable asks for [`HourCycle::Clock24`] wherever it is read.
    pub fn current(cycle: Option<HourCycle>) -> Self {
        let locale = active_locale();
        SHOWN.with(|shown| {
            let mut shown = shown.borrow_mut();
            if let Some(clock) = shown
                .iter()
                .find(|clock| clock.0.locale == locale && clock.0.cycle == cycle)
            {
                return clock.clone();
            }
            let clock = Self(Rc::new(Kept::new(locale, cycle)));
            shown.push(clock.clone());
            clock
        })
    }

    /// How the locale writes a time of day, in order: its parts and what stands between them, with its seconds or without, as "4:05 PM" is the hour, ":", the minute, a space and the period.
    pub fn layout(&self, seconds: bool) -> &[TimePiece] {
        match seconds {
            true => &self.0.seconds,
            false => &self.0.minutes,
        }
    }

    /// Which way the parts of [`layout`](Self::layout) run: from the right where the locale reads a time so, and from the left elsewhere.
    pub fn reads(&self) -> Direction {
        self.0.reads
    }

    /// The hours as the clock writes them: 0 to 23, 1 to 12, 0 to 11, or 1 to 24.
    pub fn hours(&self) -> RangeInclusive<u8> {
        self.0.hours.clone()
    }

    /// Whether the clock counts twelve hours and writes which half of the day they fall in.
    pub fn is_twelve_hour(&self) -> bool {
        *self.0.hours.end() <= 12
    }

    /// The hour of the day `hour`, from 0 to 23, as the clock writes it.
    pub fn written_hour(&self, hour: u8) -> u8 {
        let (first, last) = (*self.0.hours.start(), *self.0.hours.end());
        let counted = hour % (last - first + 1);
        match counted {
            0 if first == 1 => last,
            counted => counted,
        }
    }

    /// The hour of the day, from 0 to 23, that the clock writes as `written`, in the afternoon half where it counts twelve hours and `afternoon` is set; `None` for an hour it does not write.
    pub fn hour(&self, written: u8, afternoon: bool) -> Option<u8> {
        if !self.0.hours.contains(&written) {
            return None;
        }
        let count = *self.0.hours.end() - *self.0.hours.start() + 1;
        let hour = written % count;
        Some(match self.is_twelve_hour() && afternoon {
            true => hour + 12,
            false => hour,
        })
    }

    /// What the morning half of the day is called, or with `afternoon` the other: "AM", "PM".
    pub fn period_name(&self, afternoon: bool) -> &str {
        &self.0.periods[usize::from(afternoon)]
    }

    /// The half of the day whose name `typed` starts, a letter typed into it: either name's first letter where they differ, or "a" or "p" for any locale. `None` for a letter that names neither.
    pub fn period_typed(&self, typed: char) -> Option<bool> {
        let typed = typed.to_lowercase().collect::<String>();
        let first = |afternoon: bool| {
            self.period_name(afternoon)
                .chars()
                .next()
                .map(|c| c.to_lowercase().collect::<String>())
        };
        let (morning, afternoon) = (first(false), first(true));
        match typed.as_str() {
            _ if morning != afternoon && morning.as_deref() == Some(&typed) => Some(false),
            _ if morning != afternoon && afternoon.as_deref() == Some(&typed) => Some(true),
            "a" => Some(false),
            "p" => Some(true),
            _ => None,
        }
    }

    /// `number` in the digits used where the user is, never grouped.
    pub fn number(&self, number: i64) -> String {
        self.0.numbers.format(&Decimal::from(number)).to_string()
    }

    /// `number` in the digits used where the user is, with zeros before it to `width` digits: "05".
    pub fn padded_number(&self, number: i64, width: usize) -> String {
        let mut decimal = Decimal::from(number);
        decimal
            .absolute
            .pad_start(i16::try_from(width).unwrap_or(i16::MAX));
        self.0.numbers.format(&decimal).to_string()
    }

    /// `time` as the locale writes it, with its seconds or without: "4:05 PM".
    pub fn time_name(&self, time: Time, seconds: bool) -> String {
        match seconds {
            true => self.0.long.format(&time).to_string(),
            false => self.0.short.format(&time).to_string(),
        }
    }
}

impl Kept {
    fn new(locale: Locale, cycle: Option<HourCycle>) -> Self {
        let preferences = || {
            let mut preferences = DateTimeFormatterPreferences::from(&locale);
            preferences.hour_cycle = cycle.or(preferences.hour_cycle);
            preferences
        };
        let short = NoCalendarFormatter::try_new(preferences(), T::hm()).expect(RESOLVES);
        let long = NoCalendarFormatter::try_new(preferences(), T::hms()).expect(RESOLVES);
        let sample = at(16, 5, 9);
        let minutes = layout(&short.format(&sample));
        let seconds = layout(&long.format(&sample));
        let hours = hours_of(&short.format(&sample).pattern().to_string());
        let period_at = |hour: u8| {
            part_text(
                &short.format(&at(hour, 5, 9)),
                icu_datetime::parts::DAY_PERIOD,
            )
        };
        Self {
            periods: [period_at(10), period_at(15)],
            numbers: DecimalFormatter::try_new((&locale).into(), GroupingStrategy::Never.into())
                .expect(RESOLVES),
            reads: minutes.reads,
            minutes: minutes.pieces,
            seconds: seconds.pieces,
            hours,
            short,
            long,
            locale,
            cycle,
        }
    }
}

fn at(hour: u8, minute: u8, second: u8) -> Time {
    Time::try_new(hour, minute, second, 0).expect("a real time")
}

/// How `written`, a time written in numbers, lays out its parts.
fn layout(written: &impl Writeable) -> Pieces<TimePiece> {
    Pieces::read(
        written,
        |part| {
            let field = match part {
                icu_datetime::parts::HOUR => TimeField::Hour,
                icu_datetime::parts::MINUTE => TimeField::Minute,
                icu_datetime::parts::SECOND => TimeField::Second,
                icu_datetime::parts::DAY_PERIOD => TimeField::Period,
                _ => return None,
            };
            Some(TimePiece::Field(field))
        },
        TimePiece::Between,
    )
}

/// The hours a time pattern such as "h:mm a" counts, read off the letter its hour is written with outside the text it quotes.
fn hours_of(pattern: &str) -> RangeInclusive<u8> {
    let mut quoted = false;
    for c in pattern.chars() {
        match c {
            '\'' => quoted = !quoted,
            'h' if !quoted => return 1..=12,
            'K' if !quoted => return 0..=11,
            'k' if !quoted => return 1..=24,
            'H' if !quoted => return 0..=23,
            _ => {}
        }
    }
    0..=23
}

/// The text `written` writes in its part `part`, empty where it writes none.
fn part_text(written: &impl Writeable, part: Part) -> String {
    let mut text = PartText {
        part,
        inside: false,
        text: String::new(),
    };
    let _ = written.write_to_parts(&mut text);
    text.text
}

struct PartText {
    part: Part,
    inside: bool,
    text: String,
}

impl std::fmt::Write for PartText {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        if self.inside {
            self.text.push_str(text);
        }
        Ok(())
    }
}

impl writeable::PartsWrite for PartText {
    type SubPartsWrite = Self;

    fn with_part(
        &mut self,
        part: Part,
        mut write: impl FnMut(&mut Self) -> std::fmt::Result,
    ) -> std::fmt::Result {
        let outer = self.inside;
        self.inside |= part == self.part;
        let written = write(self);
        self.inside = outer;
        written
    }
}

#[cfg(test)]
#[path = "clock.test.rs"]
mod tests;
