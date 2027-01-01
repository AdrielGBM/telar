//! What the rows of a [`table`](crate::table) come to in one of its columns: a total, a middle, whatever the application works out.

use std::cmp::Ordering;
use std::rc::Rc;

use telar::SortDirection;

use crate::collections::table::content::CellValue;
use crate::collections::table::pipeline::SortValue;

/// What the cells of a column come to together, in a table that gathers its rows in [`groups`](crate::TableProps::groups) or shows their [`totals`](crate::TableProps::totals): what its [`aggregate`](crate::TableColumnProps::aggregate) is set to.
///
/// Each is worked out from what the cells hold, leaving out those that hold nothing, and where none is left holds nothing itself, except [`Count`](Self::Count), which is then zero.
#[derive(Clone)]
pub enum Aggregate {
    /// How many cells hold something.
    Count,
    /// The numbers added up, words left out.
    Sum,
    /// The one a sort in ascending order puts first.
    Min,
    /// The one a sort in ascending order puts last.
    Max,
    /// The mean of the numbers, words left out.
    Mean,
    /// The number in the middle once they are in order, or the mean of the two that are, words left out.
    Median,
    /// What the application works out of them: see [`custom`](Self::custom).
    Custom(Rc<dyn Fn(&[CellValue]) -> CellValue>),
}

impl Aggregate {
    /// What `of` works out of what the cells hold, in the order their rows stand, those that hold nothing left out. It runs again as any of them changes.
    pub fn custom(of: impl Fn(&[CellValue]) -> CellValue + 'static) -> Self {
        Self::Custom(Rc::new(of))
    }

    /// What `held` comes to.
    pub(crate) fn of(&self, held: impl IntoIterator<Item = CellValue>) -> CellValue {
        let held = held.into_iter().map(CellValue::settled);
        let held = Vec::from_iter(held.filter(|value| *value != CellValue::Empty));
        let numbers = || {
            held.iter().filter_map(|value| match value {
                CellValue::Number(number) => Some(*number),
                _ => None,
            })
        };
        let some = |of: fn(Vec<f64>) -> f64| {
            let numbers = Vec::from_iter(numbers());
            match numbers.is_empty() {
                true => CellValue::Empty,
                false => of(numbers).into(),
            }
        };
        match self {
            Self::Count => held.len().into(),
            Self::Sum => some(|numbers| numbers.iter().sum()),
            Self::Mean => some(|numbers| numbers.iter().sum::<f64>() / numbers.len() as f64),
            Self::Median => some(median),
            Self::Min => furthest(held, Ordering::Less),
            Self::Max => furthest(held, Ordering::Greater),
            Self::Custom(of) => of(&held).settled(),
        }
    }
}

fn median(mut numbers: Vec<f64>) -> f64 {
    numbers.sort_by(f64::total_cmp);
    let middle = numbers.len() / 2;
    match numbers.len() % 2 {
        0 => (numbers[middle - 1] + numbers[middle]) / 2.0,
        _ => numbers[middle],
    }
}

/// The first of `held` that stands on the `toward` side of every other as they are sorted.
fn furthest(held: Vec<CellValue>, toward: Ordering) -> CellValue {
    let sorted = held
        .into_iter()
        .map(|value| (SortValue::from(value.clone()), value));
    let furthest = sorted.reduce(|best, next| {
        match next.0.compare(&best.0, SortDirection::Ascending) == toward {
            true => next,
            false => best,
        }
    });
    furthest.map_or(CellValue::Empty, |(_, value)| value)
}

#[cfg(test)]
#[path = "aggregate.test.rs"]
mod tests;
