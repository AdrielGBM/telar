use std::ops::RangeInclusive;
use telar::focus::{self, FocusId};
use telar::{OwnerCell, RwSignal, signal};
use telar_i18n::{Clock, Time, TimeField, TimePiece};

use crate::controls::date_input::parts::number_of;

/// How many digits a numeric part of a time is written with.
pub(crate) const DIGITS: usize = 2;

/// What a time typed one part at a time holds: the text of its hour, its minute and its second, the half of the day it falls in, and the field each is typed into.
#[derive(Clone, Copy)]
pub(crate) struct TimeParts {
    numbers: [Part; 3],
    afternoon: RwSignal<Option<bool>>,
    period_held: RwSignal<Option<FocusId>>,
    seconds: bool,
}

#[derive(Clone, Copy)]
struct Part {
    draft: RwSignal<String>,
    held: RwSignal<Option<FocusId>>,
    set_whole: OwnerCell<bool>,
}

/// What the parts typed so far make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypedTime {
    /// No part holds anything.
    Nothing,
    /// Some parts hold something and some nothing yet.
    Partly,
    /// Every part holds something, and the clock has a time so written.
    Time(Time),
    /// Every part holds something, and the clock has no time so written, as 13 o'clock on a clock counting twelve hours.
    NoSuchTime,
}

impl TypedTime {
    /// Whether the time is begun and not finished: something is typed and some part still holds nothing.
    pub(crate) fn unfinished(self) -> bool {
        self == Self::Partly
    }
}

impl TimeParts {
    /// Parts for a time typed with its seconds, or without them.
    pub(crate) fn new(seconds: bool) -> Self {
        let part = || Part {
            draft: signal(String::new()),
            held: signal(None),
            set_whole: OwnerCell::new(false),
        };
        Self {
            numbers: [part(), part(), part()],
            afternoon: signal(None),
            period_held: signal(None),
            seconds,
        }
    }

    fn part(&self, field: TimeField) -> &Part {
        &self.numbers[match field {
            TimeField::Hour => 0,
            TimeField::Minute => 1,
            TimeField::Second => 2,
            TimeField::Period => unreachable!("the period holds a half of the day, not a number"),
        }]
    }

    /// The text typed into the numeric part `field`.
    pub(crate) fn draft(&self, field: TimeField) -> RwSignal<String> {
        self.part(field).draft
    }

    /// Which half of the day the period holds: `None` while it holds neither, `Some(true)` for the afternoon.
    pub(crate) fn afternoon(&self) -> RwSignal<Option<bool>> {
        self.afternoon
    }

    /// Where the id of the field `field` is typed into is published.
    pub(crate) fn held(&self, field: TimeField) -> RwSignal<Option<FocusId>> {
        match field {
            TimeField::Period => self.period_held,
            field => self.part(field).held,
        }
    }

    /// The number typed into the numeric part `field`, `None` while it holds nothing. Reactive.
    pub(crate) fn number(&self, field: TimeField) -> Option<i32> {
        number_of(&self.draft(field).get())
    }

    /// The parts `clock` writes a time with, in its order.
    pub(crate) fn order(&self, clock: &Clock) -> Vec<TimeField> {
        clock
            .layout(self.seconds)
            .iter()
            .filter_map(|piece| match piece {
                TimePiece::Field(field) => Some(*field),
                TimePiece::Between(_) => None,
            })
            .collect()
    }

    /// What the parts typed so far make on `clock`. Reactive.
    pub(crate) fn typed(&self, clock: &Clock) -> TypedTime {
        let order = self.order(clock);
        let held: Vec<bool> = order
            .iter()
            .map(|field| match field {
                TimeField::Period => self.afternoon().get().is_some(),
                field => self.number(*field).is_some(),
            })
            .collect();
        if held.iter().all(|held| !held) {
            return TypedTime::Nothing;
        }
        if !held.iter().all(|held| *held) {
            return TypedTime::Partly;
        }
        let number = |field: TimeField| {
            order
                .contains(&field)
                .then(|| self.number(field))
                .flatten()
                .map_or(Some(0), |number| u8::try_from(number).ok())
        };
        let afternoon = self.afternoon().get().unwrap_or(false);
        let time = number(TimeField::Hour)
            .and_then(|hour| clock.hour(hour, afternoon))
            .zip(number(TimeField::Minute))
            .zip(number(TimeField::Second))
            .and_then(|((hour, minute), second)| Time::try_new(hour, minute, second, 0).ok())
            .filter(|time| time.second.number() < 60);
        time.map_or(TypedTime::NoSuchTime, TypedTime::Time)
    }

    /// Writes `time` into the parts as `clock` writes it, or empties them for `None`.
    pub(crate) fn write(&self, clock: &Clock, time: Option<Time>) {
        let written = |number: Option<u8>| {
            number.map_or_else(String::new, |number| {
                clock.padded_number(i64::from(number), DIGITS)
            })
        };
        let hour = time.map(|time| time.hour.number());
        self.draft(TimeField::Hour)
            .set(written(hour.map(|hour| clock.written_hour(hour))));
        self.draft(TimeField::Minute)
            .set(written(time.map(|time| time.minute.number())));
        self.draft(TimeField::Second)
            .set(written(time.map(|time| time.second.number())));
        self.afternoon().set(hour.map(|hour| hour >= 12));
    }

    /// The numbers the numeric part `field` can hold on `clock`: the hours it counts, or the minutes or seconds of 0 to 59.
    pub(crate) fn range(clock: &Clock, field: TimeField) -> RangeInclusive<i32> {
        match field {
            TimeField::Hour => {
                let hours = clock.hours();
                i32::from(*hours.start())..=i32::from(*hours.end())
            }
            _ => 0..=59,
        }
    }

    /// Steps `field` `by` one way or the other round its range, or the period to the other half of the day, or, while it holds nothing, sets it to `from`'s, or else to the start of its range stepping up and its end stepping down. Answers whether it moved.
    pub(crate) fn step(
        &self,
        clock: &Clock,
        field: TimeField,
        by: i32,
        from: Option<Time>,
    ) -> bool {
        if field == TimeField::Period {
            let next = match self.afternoon().peek() {
                Some(afternoon) => !afternoon,
                None => from.map_or(by < 0, |from| from.hour.number() >= 12),
            };
            self.afternoon().set(Some(next));
            return true;
        }
        let range = Self::range(clock, field);
        let next = match self.number_untracked(field) {
            Some(now) => {
                let span = range.end() - range.start() + 1;
                range.start() + (now - range.start() + by).rem_euclid(span)
            }
            None => match from {
                Some(from) => Self::field_of(clock, from, field),
                None if by < 0 => *range.end(),
                None => *range.start(),
            },
        };
        if self.number_untracked(field) == Some(next) {
            return false;
        }
        self.set(clock, field, next)
    }

    fn number_untracked(&self, field: TimeField) -> Option<i32> {
        number_of(&self.draft(field).peek())
    }

    /// The numeric part `field` of `time` as `clock` writes it.
    fn field_of(clock: &Clock, time: Time, field: TimeField) -> i32 {
        i32::from(match field {
            TimeField::Hour => clock.written_hour(time.hour.number()),
            TimeField::Minute => time.minute.number(),
            _ => time.second.number(),
        })
    }

    /// Sets the numeric part `field` to `number`, where its range takes it. Answers whether it did.
    pub(crate) fn set(&self, clock: &Clock, field: TimeField, number: i32) -> bool {
        if !Self::range(clock, field).contains(&number) {
            return false;
        }
        let part = self.part(field);
        part.set_whole.update(|whole| *whole = true);
        part.draft
            .set(clock.padded_number(i64::from(number), DIGITS));
        true
    }

    /// Whether the last change to the numeric part `field` was set rather than typed, clearing what it says: a part set whole stays where it is, where one typed full moves on to the next.
    pub(crate) fn take_set(&self, field: TimeField) -> bool {
        let part = self.part(field);
        let set = part.set_whole.get();
        part.set_whole.update(|whole| *whole = false);
        set
    }

    /// The field `by` places on from `field` in the order `clock` writes a time, `None` past either end.
    pub(crate) fn beside(&self, clock: &Clock, field: TimeField, by: isize) -> Option<FocusId> {
        let order = self.order(clock);
        let at = order.iter().position(|part| *part == field)?;
        let next = order.get(at.checked_add_signed(by)?)?;
        self.held(*next).peek()
    }

    /// Hands the keyboard to the field [`beside`](Self::beside) answers, answering whether there was one.
    pub(crate) fn walk(&self, clock: &Clock, field: TimeField, by: isize) -> bool {
        self.beside(clock, field, by)
            .inspect(|next| focus::request(*next))
            .is_some()
    }

    /// The field whose focus the frame around the parts shows: the one holding the keyboard, or the first, which a tap on the frame reaches. Reactive.
    pub(crate) fn framed(&self, clock: &Clock) -> Option<FocusId> {
        let held: Vec<FocusId> = self
            .order(clock)
            .iter()
            .filter_map(|field| self.held(*field).get())
            .collect();
        let focused = focus::current();
        held.iter()
            .copied()
            .find(|id| Some(*id) == focused)
            .or(held.first().copied())
    }
}
