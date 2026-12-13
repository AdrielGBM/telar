use std::fmt;
use std::rc::Rc;

use icu_calendar::options::{DateAddOptions, DateFromFieldsOptions, Overflow};
use icu_calendar::preferences::CalendarPreferences;
use icu_calendar::types::{DateDuration, DateFields, Weekday};
use icu_calendar::week::WeekInformation;
use icu_calendar::{AnyCalendar, AnyCalendarKind, Date, Gregorian, Iso, Ref};
use icu_datetime::fieldsets::{E, M, Y, YM, YMD, YMDE};
use icu_datetime::options::{Alignment, YearStyle};
use icu_datetime::pattern::{DateTimePattern, FixedCalendarDateTimeNames, WeekdayNameLength};
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_decimal::options::GroupingStrategy;
use icu_locale_core::Locale;
use icu_locale_core::preferences::extensions::unicode::keywords::CalendarAlgorithm;
use writeable::{Part, PartsWrite, TryWriteable, Writeable};

use telar::i18n::Direction;

use crate::locale::active_locale;

/// A step a date takes through a [`Calendar`]: a number of days, months or years, back where it is negative. A step by months or years that lands past the end of a shorter month lands on its last day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateStep {
    /// Days on.
    Days(i32),
    /// Months on, counted in the calendar's own months.
    Months(i32),
    /// Years on, counted in the calendar's own years.
    Years(i32),
}

/// A day of the week as a calendar names it: in the column header, and in full for a reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekdayName {
    narrow: String,
    long: String,
}

impl WeekdayName {
    /// The shortest name, one or two letters, as a column of days is headed.
    pub fn narrow(&self) -> &str {
        &self.narrow
    }

    /// The full name, as a reader announces the column.
    pub fn long(&self) -> &str {
        &self.long
    }
}

/// A part of a date written in numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateField {
    /// The day of the month.
    Day,
    /// The month of the year, counted from 1.
    Month,
    /// The year, counted on without eras.
    Year,
}

impl DateField {
    /// How many digits the part is written with at most: two for a day or a month, four for a year.
    pub fn digits(self) -> usize {
        match self {
            Self::Day | Self::Month => 2,
            Self::Year => 4,
        }
    }
}

/// A piece of a date as the locale writes it in numbers: a part of it, or what stands between two parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatePiece {
    /// A part of the date.
    Field(DateField),
    /// What is written between parts: "/", ". ", "-".
    Between(String),
}

/// Dates as they are laid out and named where the user is: in the calendar the active locale prefers (Persian for `fa`, Buddhist for `th`, a Hijri one where the locale names it with `-u-ca-`) or one asked for, with its months, its first day of the week, its names and its digits.
///
/// Every date in and out is a [`Date<Iso>`], so what an application keeps never depends on the calendar it is shown in; only the steps through it and the names it is given do. Read with [`Calendar::current`], which follows the active locale reactively.
#[derive(Clone)]
pub struct Calendar(Rc<Shown>);

struct Shown {
    locale: Locale,
    algorithm: Option<CalendarAlgorithm>,
    calendar: AnyCalendar,
    week: WeekInformation,
    weekdays: Vec<WeekdayName>,
    title: DateTimeFormatter<YM>,
    month: DateTimeFormatter<M>,
    year: DateTimeFormatter<Y>,
    full: DateTimeFormatter<YMDE>,
    numeric: Vec<DatePiece>,
    numeric_reads: Direction,
    numbers: DecimalFormatter,
}

/// Why loading compiled data cannot fail: a locale it has nothing for falls back through its parents to the root locale, which it always holds.
const RESOLVES: &str = "compiled data resolves every locale to the root at worst";

telar::dropless_thread_local! {
    static SHOWN: released Vec<Calendar> = Vec::new();
}

impl Calendar {
    /// The calendar of the active locale, read reactively, or with `algorithm` the one it names in its place, as a booking kept in Gregorian days asks for [`CalendarAlgorithm::Gregory`] whatever the locale prefers.
    pub fn current(algorithm: Option<CalendarAlgorithm>) -> Self {
        let locale = active_locale();
        SHOWN.with(|shown| {
            let mut shown = shown.borrow_mut();
            if let Some(calendar) = shown
                .iter()
                .find(|calendar| calendar.0.locale == locale && calendar.0.algorithm == algorithm)
            {
                return calendar.clone();
            }
            let calendar = Self(Rc::new(Shown::new(locale, algorithm)));
            shown.push(calendar.clone());
            calendar
        })
    }

    /// The first day of the month `date` falls in.
    pub fn month_start(&self, date: Date<Iso>) -> Date<Iso> {
        let shown = self.shown(date);
        self.at(shown.year().extended_year(), shown.month().ordinal, 1)
            .unwrap_or(date)
    }

    /// The day of its month `date` is, from 1.
    pub fn day_of_month(&self, date: Date<Iso>) -> u8 {
        self.shown(date).day_of_month().0
    }

    /// How many days the month `date` falls in has.
    pub fn days_in_month(&self, date: Date<Iso>) -> u8 {
        self.shown(date).days_in_month()
    }

    /// The month of its year `date` falls in, from 1, counting a leap month as one of them.
    pub fn month_of_year(&self, date: Date<Iso>) -> u8 {
        self.shown(date).month().ordinal
    }

    /// How many months the year `date` falls in has: 13 in a Hebrew leap year.
    pub fn months_in_year(&self, date: Date<Iso>) -> u8 {
        self.shown(date).months_in_year()
    }

    /// The year `date` falls in, counted on without eras, so years compare and step as numbers.
    pub fn year(&self, date: Date<Iso>) -> i32 {
        self.shown(date).year().extended_year()
    }

    /// Whether `a` and `b` fall in the same month.
    pub fn same_month(&self, a: Date<Iso>, b: Date<Iso>) -> bool {
        self.year(a) == self.year(b) && self.month_of_year(a) == self.month_of_year(b)
    }

    /// `date` moved to the month `month` of its year, on the same day or the last of a shorter month; `None` for a month the year does not have.
    pub fn in_month(&self, date: Date<Iso>, month: u8) -> Option<Date<Iso>> {
        (1..=self.months_in_year(date))
            .contains(&month)
            .then_some(())?;
        self.at(self.year(date), month, self.day_of_month(date))
    }

    /// `date` moved to the year `year`, in the same month and on the same day, or the last of them the year has.
    pub fn in_year(&self, date: Date<Iso>, year: i32) -> Option<Date<Iso>> {
        self.at(year, self.month_of_year(date), self.day_of_month(date))
    }

    /// `date` moved by `step`, `None` past the dates the calendar can count.
    pub fn step(&self, date: Date<Iso>, step: DateStep) -> Option<Date<Iso>> {
        let duration = match step {
            DateStep::Days(days) => DateDuration::for_days(days),
            DateStep::Months(months) => DateDuration::for_months(months),
            DateStep::Years(years) => DateDuration::for_years(years),
        };
        let mut options = DateAddOptions::default();
        options.overflow = Some(Overflow::Constrain);
        self.shown(date)
            .try_added_with_options(duration, options)
            .ok()
            .map(|moved| moved.to_calendar(Iso))
    }

    /// The days of the week in the order a week is laid out where the user is, from its first day.
    pub fn weekdays(&self) -> &[WeekdayName] {
        &self.0.weekdays
    }

    /// The column of a week laid out from its first day that `date` falls in, from 0.
    pub fn column(&self, date: Date<Iso>) -> usize {
        usize::from((7 + date.weekday() as u8 - self.0.week.first_weekday as u8) % 7)
    }

    /// Whether `date` falls on a day of the weekend where the user is.
    pub fn is_weekend(&self, date: Date<Iso>) -> bool {
        self.0.week.weekend().any(|day| day == date.weekday())
    }

    /// The week of the year a row of seven days from `row_start` is: the week of the year, counted from the Monday of a week holding at least four days of it, holding most of the row's days, so a row starting on any day is one week.
    pub fn week_of_year(&self, row_start: Date<Iso>) -> u8 {
        self.step(row_start, DateStep::Days(3))
            .unwrap_or(row_start)
            .week_of_year()
            .week_number
    }

    /// `number` in the digits used where the user is, never grouped, as the parts of a date are written.
    pub fn number(&self, number: i64) -> String {
        self.0.numbers.format(&Decimal::from(number)).to_string()
    }

    /// `number` in the digits used where the user is, with zeros before it to `width` digits: "03".
    pub fn padded_number(&self, number: i64, width: usize) -> String {
        let mut decimal = Decimal::from(number);
        decimal
            .absolute
            .pad_start(i16::try_from(width).unwrap_or(i16::MAX));
        self.0.numbers.format(&decimal).to_string()
    }

    /// How the locale writes a date in numbers, in order: its parts and what stands between them, as "15/03/2024" is the day, "/", the month, "/" and the year.
    pub fn numeric_layout(&self) -> &[DatePiece] {
        &self.0.numeric
    }

    /// Which way the parts of [`numeric_layout`](Self::numeric_layout) run: from the right where the locale reads a date in numbers so, as Arabic does, and from the left elsewhere, even in a right-to-left language that writes the date as one number, as Persian does.
    pub fn numeric_reads(&self) -> Direction {
        self.0.numeric_reads
    }

    /// The part `field` of `date`, counted in this calendar.
    pub fn field(&self, date: Date<Iso>, field: DateField) -> i32 {
        match field {
            DateField::Day => i32::from(self.day_of_month(date)),
            DateField::Month => i32::from(self.month_of_year(date)),
            DateField::Year => self.year(date),
        }
    }

    /// The date with these parts, counted in this calendar; `None` for one it does not have, as February 30.
    pub fn date(&self, year: i32, month: u8, day: u8) -> Option<Date<Iso>> {
        let mut fields = DateFields::default();
        fields.extended_year = Some(year);
        fields.ordinal_month = Some(month);
        fields.day = Some(day);
        let mut options = DateFromFieldsOptions::default();
        options.overflow = Some(Overflow::Reject);
        Date::try_from_fields(fields, options, Ref(&self.0.calendar))
            .ok()
            .map(|date| date.to_calendar(Iso))
    }

    /// The month and year `date` falls in, as a calendar is headed: "March 2024".
    pub fn month_title(&self, date: Date<Iso>) -> String {
        self.0.title.format(&date).to_string()
    }

    /// The name of the month `date` falls in: "March".
    pub fn month_name(&self, date: Date<Iso>) -> String {
        self.0.month.format(&date).to_string()
    }

    /// The year `date` falls in, as it is written: "2024".
    pub fn year_name(&self, date: Date<Iso>) -> String {
        self.0.year.format(&date).to_string()
    }

    /// `date` in full, as a reader announces a day: "Friday, March 15, 2024".
    pub fn full_date(&self, date: Date<Iso>) -> String {
        self.0.full.format(&date).to_string()
    }

    fn shown(&self, date: Date<Iso>) -> Date<Ref<'_, AnyCalendar>> {
        date.to_calendar(Ref(&self.0.calendar))
    }

    fn at(&self, year: i32, month: u8, day: u8) -> Option<Date<Iso>> {
        let mut fields = DateFields::default();
        fields.extended_year = Some(year);
        fields.ordinal_month = Some(month);
        fields.day = Some(day);
        let mut options = DateFromFieldsOptions::default();
        options.overflow = Some(Overflow::Constrain);
        Date::try_from_fields(fields, options, Ref(&self.0.calendar))
            .ok()
            .map(|date| date.to_calendar(Iso))
    }
}

impl Shown {
    fn new(locale: Locale, algorithm: Option<CalendarAlgorithm>) -> Self {
        let preferences = || {
            let mut preferences = DateTimeFormatterPreferences::from(&locale);
            preferences.calendar_algorithm = algorithm.or(preferences.calendar_algorithm);
            preferences
        };
        let mut calendar_preferences = CalendarPreferences::from(&locale);
        calendar_preferences.calendar_algorithm =
            algorithm.or(calendar_preferences.calendar_algorithm);
        let kind =
            AnyCalendarKind::try_new(calendar_preferences).unwrap_or(AnyCalendarKind::Gregorian);
        let week = WeekInformation::try_new((&locale).into()).expect(RESOLVES);
        let weekdays = weekday_names(preferences(), week.first_weekday);
        let numeric = numeric_layout(preferences());
        Self {
            calendar: AnyCalendar::new(kind),
            week,
            weekdays,
            title: DateTimeFormatter::try_new(preferences(), YM::long()).expect(RESOLVES),
            month: DateTimeFormatter::try_new(preferences(), M::long()).expect(RESOLVES),
            year: DateTimeFormatter::try_new(preferences(), Y::long()).expect(RESOLVES),
            full: DateTimeFormatter::try_new(preferences(), YMDE::long()).expect(RESOLVES),
            numeric: numeric.pieces,
            numeric_reads: numeric.reads,
            numbers: DecimalFormatter::try_new((&locale).into(), GroupingStrategy::Never.into())
                .expect(RESOLVES),
            locale,
            algorithm,
        }
    }
}

/// How a date is written in numbers for `preferences`, read off one written that way.
fn numeric_layout(preferences: DateTimeFormatterPreferences) -> Pieces {
    let numeric = YMD::short()
        .with_year_style(YearStyle::Full)
        .with_alignment(Alignment::Column);
    let formatter = DateTimeFormatter::try_new(preferences, numeric).expect(RESOLVES);
    let sample = Date::try_new_iso(2024, 11, 22).expect("a real date");
    let mut pieces = Pieces::default();
    let _ = formatter.format(&sample).write_to_parts(&mut pieces);
    pieces.close_between();
    pieces
}

/// Collects the pieces of a date written in numbers, as its formatter hands them over.
#[derive(Default)]
struct Pieces {
    pieces: Vec<DatePiece>,
    reads: Direction,
    between: String,
    in_part: bool,
}

impl Pieces {
    /// Ends what stands after the last part, and reads the marks between the parts: a formatter sets a right-to-left mark between them where the locale reads a date in numbers from the right, the parts themselves being numbers that run left to right.
    fn close_between(&mut self) {
        let raw = std::mem::take(&mut self.between);
        if raw.chars().any(|c| matches!(c, '\u{200f}' | '\u{061c}')) {
            self.reads = Direction::Rtl;
        }
        let between: String = raw
            .chars()
            .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}'))
            .collect();
        if !between.is_empty() && !self.pieces.is_empty() {
            self.pieces.push(DatePiece::Between(between));
        }
    }
}

impl fmt::Write for Pieces {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if !self.in_part {
            self.between.push_str(text);
        }
        Ok(())
    }
}

impl PartsWrite for Pieces {
    type SubPartsWrite = Self;

    fn with_part(
        &mut self,
        part: Part,
        mut write: impl FnMut(&mut Self) -> fmt::Result,
    ) -> fmt::Result {
        let field = match part {
            icu_datetime::parts::DAY => Some(DateField::Day),
            icu_datetime::parts::MONTH => Some(DateField::Month),
            icu_datetime::parts::YEAR | icu_datetime::parts::EXTENDED_YEAR => Some(DateField::Year),
            _ => None,
        };
        match field {
            Some(field) if !self.in_part => {
                self.close_between();
                self.pieces.push(DatePiece::Field(field));
                self.in_part = true;
                let written = write(self);
                self.in_part = false;
                written
            }
            _ => write(self),
        }
    }
}

/// The days of the week named for `preferences`, from `first`.
fn weekday_names(preferences: DateTimeFormatterPreferences, first: Weekday) -> Vec<WeekdayName> {
    let named = |length, pattern: &str| {
        let mut names =
            FixedCalendarDateTimeNames::<Gregorian, E>::try_new(preferences).expect(RESOLVES);
        let pattern: DateTimePattern = pattern.parse().expect("a weekday pattern");
        let loaded = names.include_weekday_names(length).is_ok();
        (0..7)
            .map(|offset| {
                let day = first_on_or_after(first).to_calendar(Gregorian);
                let day = day
                    .try_added_with_options(DateDuration::for_days(offset), Default::default())
                    .expect("a week on from a fixed date");
                match loaded {
                    true => names
                        .with_pattern_unchecked(&pattern)
                        .format(&day)
                        .try_write_to_string()
                        .unwrap_or_else(|(_, written)| written)
                        .into_owned(),
                    false => String::new(),
                }
            })
            .collect::<Vec<_>>()
    };
    let narrow = named(WeekdayNameLength::StandaloneNarrow, "ccccc");
    let long = named(WeekdayNameLength::StandaloneWide, "cccc");
    narrow
        .into_iter()
        .zip(long)
        .map(|(narrow, long)| WeekdayName { narrow, long })
        .collect()
}

/// A date falling on `weekday`, the first of the week of 2024-01-01, a Monday.
fn first_on_or_after(weekday: Weekday) -> Date<Iso> {
    let monday = Date::try_new_iso(2024, 1, 1).expect("a real date");
    let offset = (7 + weekday as i32 - Weekday::Monday as i32) % 7;
    monday
        .try_added_with_options(DateDuration::for_days(offset), Default::default())
        .expect("a week on from a fixed date")
}

#[cfg(test)]
#[path = "calendar.test.rs"]
mod tests;
