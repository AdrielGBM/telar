//! [`ControlKind`]: which control an arg is edited with.

use super::ArgValue;

/// The control an arg gets, decided by its type and refined by the props it feeds.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlKind {
    /// A switch for a `bool`.
    Toggle,
    /// A number field, or a slider when its limits give a range.
    Number(NumberControl),
    /// A text field.
    Text {
        /// Whether the field takes several lines.
        multiline: bool,
    },
    /// A color picker.
    Color,
    /// One of a fixed set of names: an enum's variants, in declaration order.
    Choice {
        /// The names offered, in declaration order.
        variants: &'static [&'static str],
    },
    /// The inner control plus a way to leave the value unset.
    Optional(&'static ControlKind),
    /// Shown, never edited: a value whose type has no control.
    ReadOnly,
}

impl ControlKind {
    /// A control for whole numbers, with no limits.
    pub const INTEGER: Self = Self::Number(NumberControl::INTEGER);
    /// A control for any number, with no limits.
    pub const FLOAT: Self = Self::Number(NumberControl::FLOAT);
    /// A single-line text field.
    pub const TEXT: Self = Self::Text { multiline: false };
    /// A multi-line text field.
    pub const MULTILINE: Self = Self::Text { multiline: true };

    /// The same control limited to `min..=max`: a number field that neither a typed value nor a drag takes past either end. Anything but a number is returned as it was.
    pub const fn range(self, min: f64, max: f64) -> Self {
        match self {
            Self::Number(number) => Self::Number(number.range(min, max)),
            other => other,
        }
    }

    /// The same control moving in increments of `step`. Anything but a number is returned as it was.
    pub const fn step(self, step: f64) -> Self {
        match self {
            Self::Number(number) => Self::Number(number.step(step)),
            other => other,
        }
    }

    /// The same control drawn as a slider across its range, for a share or a level a drag reads better than a figure; a number with no range stays a field. Anything but a number is returned as it was.
    pub const fn slider(self) -> Self {
        match self {
            Self::Number(number) => Self::Number(number.slider()),
            other => other,
        }
    }

    /// The same control with a text field grown to several lines. Anything but text is returned as it was.
    pub const fn multiline(self) -> Self {
        match self {
            Self::Text { .. } => Self::MULTILINE,
            other => other,
        }
    }

    /// Whether a choice is short enough to show every option at once, as segments rather than a menu.
    pub const fn is_segmented(&self) -> bool {
        matches!(self, Self::Choice { variants } if variants.len() <= 4)
    }

    /// Whether the value is shown without being edited.
    pub const fn is_read_only(&self) -> bool {
        matches!(self, Self::ReadOnly)
    }

    /// The values this control picks among, in [`ArgValue`]'s text form, when it picks from a fixed set: a toggle's `false` and `true`, a choice's variants. What a matrix varies an arg across.
    pub const fn fixed_values(&self) -> Option<&'static [&'static str]> {
        match self {
            Self::Toggle => Some(&["false", "true"]),
            Self::Choice { variants } if !variants.is_empty() => Some(variants),
            _ => None,
        }
    }

    /// Whether `other` edits the same kind of value, whatever its limits: two number fields of one sort, or two choices of the same variants.
    pub fn is_same_kind(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.integer == b.integer,
            (Self::Choice { variants: a }, Self::Choice { variants: b }) => a == b,
            (Self::Optional(a), Self::Optional(b)) => a.is_same_kind(b),
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        }
    }

    /// Whether this control can show `value`.
    pub fn admits(&self, value: &ArgValue) -> bool {
        match (self, value) {
            (Self::Toggle, ArgValue::Bool(_)) => true,
            (Self::Number(_), ArgValue::Int(_)) => true,
            (Self::Number(number), ArgValue::Float(value)) => {
                !number.integer || value.fract() == 0.0
            }
            (Self::Text { .. }, ArgValue::Text(_)) | (Self::Color, ArgValue::Color(_)) => true,
            (Self::Choice { variants }, ArgValue::Choice(name)) => {
                variants.contains(&name.as_str())
            }
            (Self::Optional(_), ArgValue::Unset) => true,
            (Self::Optional(inner), value) => inner.admits(value),
            _ => false,
        }
    }
}

/// A number control's limits.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberControl {
    /// Whole numbers only.
    pub integer: bool,
    /// `(min, max)`, inclusive, which no value set through the control passes.
    pub range: Option<(f64, f64)>,
    /// The increment a change moves by, when one is set.
    pub step: Option<f64>,
    /// Drawn as a slider across its range rather than as a field, where it has one.
    pub slider: bool,
}

impl NumberControl {
    /// Whole numbers, with no range and no step.
    pub const INTEGER: Self = Self {
        integer: true,
        range: None,
        step: None,
        slider: false,
    };
    /// Any number, with no range and no step.
    pub const FLOAT: Self = Self {
        integer: false,
        range: None,
        step: None,
        slider: false,
    };

    /// This control limited to `min..=max`.
    pub const fn range(self, min: f64, max: f64) -> Self {
        Self {
            range: Some((min, max)),
            ..self
        }
    }

    /// This control moving in increments of `step`.
    pub const fn step(self, step: f64) -> Self {
        Self {
            step: Some(step),
            ..self
        }
    }

    /// This control drawn as a slider across its range.
    pub const fn slider(self) -> Self {
        Self {
            slider: true,
            ..self
        }
    }
}
