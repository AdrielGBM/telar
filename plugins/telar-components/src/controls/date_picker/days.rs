use telar::GridStep;
use telar_i18n::{Calendar, Date, DateStep, Iso};

/// Days picked as a range, from its first to its last, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateRange {
    start: Date<Iso>,
    end: Date<Iso>,
}

impl DateRange {
    /// The days from `a` to `b`, whichever of them comes first.
    pub fn new(a: Date<Iso>, b: Date<Iso>) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }

    /// The first day of the range.
    pub fn start(&self) -> Date<Iso> {
        self.start
    }

    /// The last day of the range.
    pub fn end(&self) -> Date<Iso> {
        self.end
    }

    /// Whether `date` is one of the range's days.
    pub fn contains(&self, date: Date<Iso>) -> bool {
        (self.start..=self.end).contains(&date)
    }
}

/// A choice a [`date_picker`](crate::date_picker) offers beside its days, picking a day or a range in one press: "Today", "Last 7 days". Work its dates out from [`today`] where they hang on it, inside the closure handed to `presets`, so they move on as the day does.
#[derive(Clone, Debug, PartialEq)]
pub struct DatePreset {
    label: String,
    picks: Picks,
}

/// What a [`DatePreset`] picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picks {
    /// One day.
    Day(Date<Iso>),
    /// A range of days.
    Range(DateRange),
}

impl DatePreset {
    /// A choice named `label` that picks `day`. In a picker of a range, it picks the range of that one day.
    pub fn day(label: impl Into<String>, day: Date<Iso>) -> Self {
        Self {
            label: label.into(),
            picks: Picks::Day(day),
        }
    }

    /// A choice named `label` that picks `range`. In a picker of one day, it picks the range's first.
    pub fn range(label: impl Into<String>, range: DateRange) -> Self {
        Self {
            label: label.into(),
            picks: Picks::Range(range),
        }
    }

    /// What the choice is called.
    pub fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn picks(&self) -> Picks {
        self.picks
    }
}

impl Picks {
    /// The days it picks, as a range: one day's is that day alone.
    pub(crate) fn as_range(self) -> DateRange {
        match self {
            Self::Day(day) => DateRange::new(day, day),
            Self::Range(range) => range,
        }
    }
}

/// The months a date picker shows, named by the first day of the first of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    first: Date<Iso>,
}

impl Shown {
    /// The months from the one `day` falls in.
    pub(crate) fn from(calendar: &Calendar, day: Date<Iso>) -> Self {
        Self {
            first: calendar.month_start(day),
        }
    }

    /// The first day of the first month shown.
    pub(crate) fn first(&self) -> Date<Iso> {
        self.first
    }

    /// Turns the months shown on by `step`, back where it is negative.
    pub(crate) fn turn(&mut self, calendar: &Calendar, step: DateStep) {
        if let Some(first) = calendar.step(self.first, step) {
            self.first = calendar.month_start(first);
        }
    }

    /// Turns the `count` months shown as little as brings `day` into them.
    pub(crate) fn reveal(&mut self, calendar: &Calendar, day: Date<Iso>, count: usize) {
        let months = self.months(calendar, count);
        if months.iter().any(|month| month.holds(calendar, day)) {
            return;
        }
        let back = i32::try_from(count).unwrap_or(1) - 1;
        self.first = match day < self.first {
            true => calendar.month_start(day),
            false => calendar
                .step(calendar.month_start(day), DateStep::Months(-back))
                .map_or(self.first, |first| calendar.month_start(first)),
        };
    }

    /// The `count` months shown, in order.
    pub(crate) fn months(&self, calendar: &Calendar, count: usize) -> Vec<Month> {
        (0..count)
            .filter_map(|at| {
                let first = calendar.step(self.first, DateStep::Months(i32::try_from(at).ok()?))?;
                Some(Month {
                    first: calendar.month_start(first),
                    at,
                })
            })
            .collect()
    }

    /// The day a date picker opens on when nothing is picked and the platform cannot say what day it is.
    pub(crate) fn fallback_day() -> Date<Iso> {
        Date::try_new_iso(2000, 1, 1).expect("a real date")
    }
}

/// A month a date picker shows, named by its first day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Month {
    first: Date<Iso>,
    at: usize,
}

impl Month {
    /// The first day of the month.
    pub(crate) fn first(&self) -> Date<Iso> {
        self.first
    }

    /// What tells the month apart from the others shown, and from the month shown in its place before: where it stands and the ISO date of its first day.
    pub(crate) fn key(&self) -> (usize, (i32, u8, u8)) {
        (self.at, iso_key(self.first))
    }

    /// Whether `date` falls in the month.
    pub(crate) fn holds(&self, calendar: &Calendar, date: Date<Iso>) -> bool {
        calendar.same_month(self.first, date)
    }

    /// The weeks holding a day of the month, from the start of the week its first day falls in: each day, and whether it falls in the month.
    pub(crate) fn weeks(&self, calendar: &Calendar) -> Vec<[(Date<Iso>, bool); 7]> {
        let lead = i32::try_from(calendar.column(self.first)).unwrap_or(0);
        let start = calendar
            .step(self.first, DateStep::Days(-lead))
            .unwrap_or(self.first);
        (0..WEEKS)
            .map(|week| {
                std::array::from_fn(|day| {
                    let offset = i32::try_from(week * 7 + day).unwrap_or(0);
                    let date = calendar
                        .step(start, DateStep::Days(offset))
                        .unwrap_or(start);
                    (date, self.holds(calendar, date))
                })
            })
            .filter(|week: &[(Date<Iso>, bool); 7]| week.iter().any(|(_, in_month)| *in_month))
            .collect()
    }

    /// How many weeks' height is left blank under the month's own, so every month takes the same height.
    pub(crate) fn spare_weeks(&self, calendar: &Calendar) -> usize {
        WEEKS - self.weeks(calendar).len()
    }
}

/// How many weeks a month can fall in, and the height every month takes.
const WEEKS: usize = 6;

/// How many periods a row of months or years holds.
const ACROSS: usize = 3;

/// How many years a date picker lays out at once.
const SPAN: i32 = 12;

/// What a date picker lays out: the days of its months, or the months or years to turn them to, which its title moves through in turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum View {
    /// The days of the months shown.
    Days,
    /// The months of a year, or a span of years, to pick one from.
    Periods(Periods),
}

impl View {
    /// The view the title moves on to.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Days => Self::Periods(Periods::Months),
            Self::Periods(Periods::Months) => Self::Periods(Periods::Years),
            Self::Periods(Periods::Years) => Self::Days,
        }
    }
}

/// The months or years a date picker lays out to pick one from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Periods {
    /// The months of a year.
    Months,
    /// A span of twelve years.
    Years,
}

impl Periods {
    /// How far the arrows beside the title turn the periods, `by` times: a year of months, or a span of years.
    pub(crate) fn turn(self, by: i32) -> DateStep {
        match self {
            Self::Months => DateStep::Years(by),
            Self::Years => DateStep::Years(by * SPAN),
        }
    }

    /// The first day of the period `date` falls in.
    pub(crate) fn start(self, calendar: &Calendar, date: Date<Iso>) -> Date<Iso> {
        let month = calendar.month_start(date);
        match self {
            Self::Months => month,
            Self::Years => calendar.in_month(month, 1).unwrap_or(month),
        }
    }

    /// The periods laid out with the one `date` falls in, in rows, each named by its first day: the months of its year, or the span of years it falls in.
    pub(crate) fn rows(self, calendar: &Calendar, date: Date<Iso>) -> Vec<Vec<Date<Iso>>> {
        let first = self.start(calendar, date);
        let periods: Vec<Date<Iso>> = match self {
            Self::Months => (1..=calendar.months_in_year(first))
                .filter_map(|month| calendar.in_month(first, month))
                .collect(),
            Self::Years => {
                let year = calendar.year(first);
                let start = year - year.rem_euclid(SPAN);
                (start..start + SPAN)
                    .filter_map(|year| calendar.in_year(first, year))
                    .collect()
            }
        };
        periods.chunks(ACROSS).map(<[Date<Iso>]>::to_vec).collect()
    }

    /// Whether `date` falls in the period that starts on `period`.
    pub(crate) fn holds(self, calendar: &Calendar, period: Date<Iso>, date: Date<Iso>) -> bool {
        match self {
            Self::Months => calendar.same_month(period, date),
            Self::Years => calendar.year(period) == calendar.year(date),
        }
    }

    /// The step a key takes from the period `at`, laid out in rows of three: Page Up and Page Down turn a year of months or a span of years, and with Shift ten of them.
    pub(crate) fn step(self, calendar: &Calendar, at: Date<Iso>, step: GridStep) -> DateStep {
        let (index, by): (i32, fn(i32) -> DateStep) = match self {
            Self::Months => (i32::from(calendar.month_of_year(at)) - 1, DateStep::Months),
            Self::Years => (calendar.year(at).rem_euclid(SPAN), DateStep::Years),
        };
        let across = ACROSS as i32;
        let column = index % across;
        match step {
            GridStep::Forward => by(1),
            GridStep::Backward => by(-1),
            GridStep::Down => by(across),
            GridStep::Up => by(-across),
            GridStep::RowStart => by(-column),
            GridStep::RowEnd => by(across - 1 - column),
            GridStep::PageForward => self.turn(1),
            GridStep::PageBackward => self.turn(-1),
            GridStep::FarForward => self.turn(10),
            GridStep::FarBackward => self.turn(-10),
        }
    }

    /// What the title says over the periods laid out with `date`: its year, or the first and last years of its span.
    pub(crate) fn title(self, calendar: &Calendar, date: Date<Iso>) -> String {
        match self {
            Self::Months => calendar.year_name(date),
            Self::Years => {
                let span = self.rows(calendar, date).concat();
                match (span.first(), span.last()) {
                    (Some(start), Some(end)) => format!(
                        "{} \u{2013} {}",
                        calendar.year_name(*start),
                        calendar.year_name(*end)
                    ),
                    _ => calendar.year_name(date),
                }
            }
        }
    }

    /// What the period starting on `period` is called.
    pub(crate) fn name(self, calendar: &Calendar, period: Date<Iso>) -> String {
        match self {
            Self::Months => calendar.month_name(period),
            Self::Years => calendar.year_name(period),
        }
    }
}

/// A day as the ISO year, month and day it falls on, to tell days apart where a value must hash.
pub(crate) fn iso_key(date: Date<Iso>) -> (i32, u8, u8) {
    (
        date.year().extended_year(),
        date.month().ordinal,
        date.day_of_month().0,
    )
}

/// The day it is where the user is, `None` while the platform cannot say, as on a page written ahead of time. Reactive: read where it is followed, it moves on at midnight, as the [`DatePreset`]s worked out from it should.
pub fn today() -> Option<Date<Iso>> {
    let today = telar::use_today()?;
    Date::try_new_iso(today.year(), today.month(), today.day()).ok()
}

#[cfg(test)]
#[path = "days.test.rs"]
mod tests;
