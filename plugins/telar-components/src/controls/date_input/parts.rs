use std::ops::RangeInclusive;
use telar::focus::{self, FocusId};
use telar::{Binding, OwnerCell, RwSignal, decimal_digit, signal};
use telar_i18n::{Calendar, Date, DateField, DatePiece, Iso};

use crate::controls::date_picker::days::DateRange;

/// The years a date typed in parts can name.
const YEARS: RangeInclusive<i32> = 1..=9999;

/// What a date typed one part at a time holds: the text of its day, its month and its year, and the field each is typed into.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Parts([Part; 3]);

#[derive(Clone, Copy, PartialEq)]
struct Part {
    draft: RwSignal<String>,
    held: RwSignal<Option<FocusId>>,
    set_whole: OwnerCell<bool>,
}

/// What the parts typed so far make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typed {
    /// No part holds anything.
    Nothing,
    /// Some parts hold something and some nothing yet.
    Partly,
    /// Every part holds a number, and the calendar has a day so numbered.
    Date(Date<Iso>),
    /// Every part holds a number, and the calendar has no day so numbered, as February 30.
    NoSuchDate,
}

impl Parts {
    pub(crate) fn new() -> Self {
        let part = || Part {
            draft: signal(String::new()),
            held: signal(None),
            set_whole: OwnerCell::new(false),
        };
        Self([part(), part(), part()])
    }

    fn part(&self, field: DateField) -> &Part {
        &self.0[match field {
            DateField::Day => 0,
            DateField::Month => 1,
            DateField::Year => 2,
        }]
    }

    /// The text typed into `field`.
    pub(crate) fn draft(&self, field: DateField) -> RwSignal<String> {
        self.part(field).draft
    }

    /// Where the id of the field `field` is typed into is published.
    pub(crate) fn held(&self, field: DateField) -> RwSignal<Option<FocusId>> {
        self.part(field).held
    }

    /// The number typed into `field`, `None` while it holds nothing. Reactive.
    pub(crate) fn number(&self, field: DateField) -> Option<i32> {
        number_of(&self.draft(field).get())
    }

    /// What the parts typed so far make, counted in `calendar`. Reactive.
    pub(crate) fn typed(&self, calendar: &Calendar) -> Typed {
        let numbers =
            [DateField::Year, DateField::Month, DateField::Day].map(|field| self.number(field));
        match numbers {
            [None, None, None] => Typed::Nothing,
            [Some(year), Some(month), Some(day)] => {
                let date = u8::try_from(month)
                    .ok()
                    .zip(u8::try_from(day).ok())
                    .and_then(|(month, day)| calendar.date(year, month, day));
                date.map_or(Typed::NoSuchDate, Typed::Date)
            }
            _ => Typed::Partly,
        }
    }

    /// Writes `date` into the parts as `calendar` counts it, or empties them for `None`.
    pub(crate) fn write(&self, calendar: &Calendar, date: Option<Date<Iso>>) {
        for field in [DateField::Day, DateField::Month, DateField::Year] {
            let text = date.map_or_else(String::new, |date| {
                calendar.padded_number(i64::from(calendar.field(date, field)), field.digits())
            });
            self.draft(field).set(text);
        }
    }

    /// The numbers `field` can hold with what the other parts hold now: the days of the month typed, or 31 while it is not; the months of the year typed, or 12; and the years. Reactive.
    pub(crate) fn range(&self, calendar: &Calendar, field: DateField) -> RangeInclusive<i32> {
        let year = self.number(DateField::Year);
        let first_of = |month: u8| year.and_then(|year| calendar.date(year, month, 1));
        match field {
            DateField::Day => {
                let month = self
                    .number(DateField::Month)
                    .and_then(|month| u8::try_from(month).ok())
                    .and_then(first_of);
                1..=month.map_or(31, |month| i32::from(calendar.days_in_month(month)))
            }
            DateField::Month => {
                1..=first_of(1).map_or(12, |year| i32::from(calendar.months_in_year(year)))
            }
            DateField::Year => YEARS,
        }
    }

    /// Steps `field` `by` one way or the other, round its range for a day or a month and to its ends for a year, or, while it holds nothing, sets it to what `around` holds there. Answers whether it moved.
    pub(crate) fn step(
        &self,
        calendar: &Calendar,
        field: DateField,
        by: i32,
        around: Date<Iso>,
    ) -> bool {
        let range = self.range(calendar, field);
        let next = match (self.number(field), field) {
            (None, _) => calendar.field(around, field),
            (Some(now), DateField::Year) => (now + by).clamp(*range.start(), *range.end()),
            (Some(now), DateField::Day | DateField::Month) => {
                let span = range.end() - range.start() + 1;
                range.start() + (now - range.start() + by).rem_euclid(span)
            }
        };
        if self.number(field) == Some(next) {
            return false;
        }
        self.set(calendar, field, next)
    }

    /// Sets `field` to `number`, where its range takes it. Answers whether it did.
    pub(crate) fn set(&self, calendar: &Calendar, field: DateField, number: i32) -> bool {
        if !self.range(calendar, field).contains(&number) {
            return false;
        }
        let part = self.part(field);
        part.set_whole.update(|whole| *whole = true);
        part.draft
            .set(calendar.padded_number(i64::from(number), field.digits()));
        true
    }

    /// Whether the last change to `field` was set rather than typed, clearing what it says: a part set whole stays where it is, where one typed full moves on to the next.
    pub(crate) fn take_set(&self, field: DateField) -> bool {
        let part = self.part(field);
        let set = part.set_whole.get();
        part.set_whole.update(|whole| *whole = false);
        set
    }

    /// The parts in the order `calendar` writes a date in numbers.
    pub(crate) fn order(calendar: &Calendar) -> Vec<DateField> {
        calendar
            .numeric_layout()
            .iter()
            .filter_map(|piece| match piece {
                DatePiece::Field(field) => Some(*field),
                DatePiece::Between(_) => None,
            })
            .collect()
    }

    /// The field `by` places on from `field` of `from` through the dates `dates` holds in turn, each in the order `calendar` writes a date in: the parts of one date, or those of a range's first and then its last. `None` past either end.
    pub(crate) fn beside(
        calendar: &Calendar,
        dates: &[Parts],
        from: Parts,
        field: DateField,
        by: isize,
    ) -> Option<FocusId> {
        let order = Self::order(calendar);
        let fields: Vec<(&Parts, DateField)> = dates
            .iter()
            .flat_map(|date| order.iter().map(move |field| (date, *field)))
            .collect();
        let at = fields
            .iter()
            .position(|(date, part)| **date == from && *part == field)?;
        let (date, part) = fields.get(at.checked_add_signed(by)?)?;
        date.held(*part).peek()
    }

    /// Hands the keyboard to the field [`beside`](Self::beside) answers, answering whether there was one.
    pub(crate) fn walk(
        calendar: &Calendar,
        dates: &[Parts],
        from: Parts,
        field: DateField,
        by: isize,
    ) -> bool {
        Self::beside(calendar, dates, from, field, by)
            .inspect(|next| focus::request(*next))
            .is_some()
    }

    /// The field among those of `dates` whose focus the frame around them shows: the one holding the keyboard, or the first, which a tap on the frame reaches. Reactive.
    pub(crate) fn framed(calendar: &Calendar, dates: &[Parts]) -> Option<FocusId> {
        let order = Self::order(calendar);
        let held: Vec<FocusId> = dates
            .iter()
            .flat_map(|date| order.iter().filter_map(|field| date.held(*field).get()))
            .collect();
        let focused = focus::current();
        held.iter()
            .copied()
            .find(|id| Some(*id) == focused)
            .or(held.first().copied())
    }
}

/// Why a date typed whole is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The calendar has no day so numbered.
    NoSuchDate,
    /// It falls before the first day or after the last that can be typed.
    OutsideLimits,
    /// It is one of the days that cannot be picked.
    Unavailable,
    /// It ends a range before the range starts.
    BeforeStart,
}

/// What a [`date_input`](crate::date_input) keeps: one date, or a range typed as its first and its last.
#[derive(Clone)]
pub(crate) enum Held {
    /// One date.
    Date(Binding<Option<Date<Iso>>>),
    /// A range of days.
    Range(Binding<Option<DateRange>>),
}

impl Held {
    /// How many dates are typed for it.
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Date(_) => 1,
            Self::Range(_) => 2,
        }
    }

    /// The dates it holds, in order, `None` while it holds none. Reactive.
    pub(crate) fn dates(&self) -> Option<Vec<Date<Iso>>> {
        match self {
            Self::Date(date) => date.get().map(|date| vec![date]),
            Self::Range(range) => range.get().map(|range| vec![range.start(), range.end()]),
        }
    }

    /// [`dates`](Self::dates), read without following it.
    pub(crate) fn peek(&self) -> Option<Vec<Date<Iso>>> {
        telar::untrack(|| self.dates())
    }

    /// Keeps `dates`, as many as it holds and in order, or nothing.
    pub(crate) fn set(&self, dates: Option<Vec<Date<Iso>>>) {
        match self {
            Self::Date(date) => date.set(dates.and_then(|dates| dates.first().copied())),
            Self::Range(range) => range
                .set(dates.and_then(|dates| Some(DateRange::new(*dates.first()?, *dates.last()?)))),
        }
    }

    /// The dates `typed` make where each is whole and none is [`refused`](Self::refused): what it then holds.
    pub(crate) fn made(
        typed: &[Typed],
        refuses: &dyn Fn(Date<Iso>) -> Option<Refused>,
    ) -> Option<Vec<Date<Iso>>> {
        typed
            .iter()
            .enumerate()
            .map(|(at, date)| match date {
                Typed::Date(date) if Self::refused(typed, at, refuses).is_none() => Some(*date),
                _ => None,
            })
            .collect()
    }

    /// Whether `typed` is begun and not finished: something is typed, and some date still has a part holding nothing.
    pub(crate) fn unfinished(typed: &[Typed]) -> bool {
        typed.iter().any(|date| *date != Typed::Nothing)
            && typed
                .iter()
                .any(|date| matches!(date, Typed::Nothing | Typed::Partly))
    }

    /// Why the date typed at `at` among `typed` is refused, `None` while it is not or is not typed whole: the calendar does not have it, `refuses` says why, or it comes before the date typed ahead of it.
    pub(crate) fn refused(
        typed: &[Typed],
        at: usize,
        refuses: &dyn Fn(Date<Iso>) -> Option<Refused>,
    ) -> Option<Refused> {
        let before = at.checked_sub(1).and_then(|before| typed.get(before));
        match typed.get(at)? {
            Typed::Nothing | Typed::Partly => None,
            Typed::NoSuchDate => Some(Refused::NoSuchDate),
            Typed::Date(date) => refuses(*date).or(match before {
                Some(Typed::Date(start)) if date < start => Some(Refused::BeforeStart),
                _ => None,
            }),
        }
    }
}

/// The number `text` writes in the digits of any script, `None` for nothing or anything but digits.
pub(crate) fn number_of(text: &str) -> Option<i32> {
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0i32, |number, c| {
        let digit = decimal_digit(c)?;
        number.checked_mul(10)?.checked_add(i32::from(digit))
    })
}

/// `text`, digits of any script, each written as `written` writes a digit: in the digits of the locale's calendar or clock.
pub(crate) fn localized(text: &str, written: impl Fn(i64) -> String) -> String {
    text.chars()
        .filter_map(decimal_digit)
        .map(|digit| written(i64::from(digit)))
        .collect()
}

/// Whether `text` typed into a part taking `digits` digits says all it can, so the keyboard moves on: as many digits as the part takes, or a number no digit more could keep within `range`, as a 4 typed for a month is.
pub(crate) fn says_all(digits: usize, text: &str, range: &RangeInclusive<i32>) -> bool {
    let typed = text.chars().count();
    typed >= digits
        || number_of(text).is_some_and(|number| number > 0 && number * 10 > *range.end())
}

#[cfg(test)]
#[path = "parts.test.rs"]
mod tests;
