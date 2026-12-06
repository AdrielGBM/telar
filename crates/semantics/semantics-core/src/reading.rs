use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::RangeInclusive;
use std::sync::Arc;

/// A numeric control's reading: where it is now, and the range that makes that number mean something.
///
/// The range runs forwards and `now` lies inside it, none of the three a NaN; a bound may be infinite, for a control with no end on that side.
///
/// Compared and hashed by the bits of its numbers, so a box carrying one can still be part of a [`Semantics`](crate::Semantics) that is compared and hashed as a whole.
#[derive(Debug, Clone, Copy)]
pub struct NumericValue {
    now: f64,
    min: f64,
    max: f64,
}

/// Why three numbers are not a [`NumericValue`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumericValueError {
    /// The range ends before it starts, or a bound is NaN.
    Range {
        /// The start of the range.
        min: f64,
        /// The end of the range.
        max: f64,
    },
    /// `now` lies outside the range, or is NaN.
    Outside {
        /// The reading.
        now: f64,
        /// The start of the range.
        min: f64,
        /// The end of the range.
        max: f64,
    },
}

impl fmt::Display for NumericValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Range { min, max } => {
                write!(
                    f,
                    "a reading's range starts at {min}, past its end at {max}"
                )
            }
            Self::Outside { now, min, max } => {
                write!(
                    f,
                    "a reading of {now} lies outside its range {min} to {max}"
                )
            }
        }
    }
}

impl std::error::Error for NumericValueError {}

impl NumericValue {
    /// The reading `now` within `range`, refusing a range that runs backwards and a `now` outside it.
    pub fn new(range: RangeInclusive<f64>, now: f64) -> Result<Self, NumericValueError> {
        let (min, max) = range.into_inner();
        if min.is_nan() || max.is_nan() || min > max {
            return Err(NumericValueError::Range { min, max });
        }
        if !(min..=max).contains(&now) {
            return Err(NumericValueError::Outside { now, min, max });
        }
        Ok(Self { now, min, max })
    }

    /// Where the control stands.
    pub fn now(self) -> f64 {
        self.now
    }

    /// The low end of the range.
    pub fn min(self) -> f64 {
        self.min
    }

    /// The high end of the range.
    pub fn max(self) -> f64 {
        self.max
    }

    fn bits(&self) -> [u64; 3] {
        [self.now.to_bits(), self.min.to_bits(), self.max.to_bits()]
    }
}

impl PartialEq for NumericValue {
    fn eq(&self, other: &Self) -> bool {
        self.bits() == other.bits()
    }
}

impl Eq for NumericValue {}

impl Hash for NumericValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bits().hash(state);
    }
}

/// What a control shows a reader as its value: where a slider stands, what a field holds, which choice a select has made.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Value {
    /// A number between bounds, and the words a reader says for it where the bare number would not say it: "Medium" for 2 of 3, "40%" for 0.4.
    Number {
        /// The number and its bounds.
        reading: NumericValue,
        /// The words a reader says for it in place of the bare number, or `None` to say the number.
        text: Option<Arc<str>>,
    },
    /// Text: what a field holds, the label of the choice a select has made.
    Text(Arc<str>),
}

impl From<NumericValue> for Value {
    fn from(reading: NumericValue) -> Self {
        Self::Number {
            reading,
            text: None,
        }
    }
}

impl Value {
    /// The number, for a value that is one.
    pub fn reading(&self) -> Option<NumericValue> {
        match self {
            Self::Number { reading, .. } => Some(*reading),
            Self::Text(_) => None,
        }
    }

    /// The words a reader says for the value, where it has any: a number's own words, or the text itself.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Number { text, .. } => text.as_deref(),
            Self::Text(text) => Some(text),
        }
    }
}

/// Which way a column sorts the rows of a grid, as ARIA's `aria-sort` says it: said only by the header of the column the rows are sorted by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SortDirection {
    /// Smallest first.
    Ascending,
    /// Largest first.
    Descending,
}

impl SortDirection {
    /// The value ARIA's `aria-sort` takes for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }

    /// The other way round: what a second press on the header of the sorted column asks for.
    pub fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[cfg(test)]
#[path = "reading.test.rs"]
mod tests;
