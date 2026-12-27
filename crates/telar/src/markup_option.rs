//! What a `.rsx` call hands a prop that may be left unset (`#[props(some)]`): a value of what the prop holds, or the `Option` of one a caller already has. Markup writes `text:hint` either way, since the transpiler cannot see what `hint` holds, so the prop's `__forward_` setter takes anything that is a [`PropOption`] of it and leaves the prop as it was for `None`, as a callback prop does with an `Option<Handler>`.

use crate::__markup::PropNumber;
#[cfg(feature = "runtime")]
use crate::{IntoReactive, Reactive};

/// How a prop's own setter takes a value, which decides what else it takes as one: the derive names it, so a value that suits two of them is never ambiguous.
pub mod prop_kind {
    /// A `Reactive<T>` prop: anything that reads as a `T` ([`IntoReactive`](crate::IntoReactive)).
    pub struct Reading;
    /// An `#[props(into)]` prop: anything `Into` what it holds.
    pub struct Converted;
    /// A numeric prop: its own type or a number markup wrote ([`PropNumber`](crate::__markup::PropNumber)).
    pub struct Numeric;
    /// Any other prop: exactly what it holds.
    pub struct Exact;
}

/// Which of the two shapes a [`PropOption`] value has: one value given, or an `Option` that may hold none.
pub mod prop_shape {
    /// A value of what the prop holds, which sets it.
    pub struct Given;
    /// An `Option` of what the prop holds, `None` leaving the prop unset.
    pub struct Optional;
}

/// What an optional prop of type `T`, taken the way `Kind` says, accepts from markup: what its setter takes, or an `Option<T>`. `Shape` only keeps the two apart, and is inferred.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a value of a `{T}` prop",
    note = "an optional prop takes what its setter takes, or an `Option` of what it holds",
    note = "a prop that is an enum takes the variant that holds the value, written around it: `prop:(Enum::Variant(value.into()))`"
)]
pub trait PropOption<T, Kind, Shape> {
    /// The value, `None` for a caller that gave none.
    fn into_option(self) -> Option<T>;
}

impl<T, Kind> PropOption<T, Kind, prop_shape::Optional> for Option<T> {
    fn into_option(self) -> Option<T> {
        self
    }
}

#[cfg(feature = "runtime")]
impl<T, V: IntoReactive<T>> PropOption<Reactive<T>, prop_kind::Reading, prop_shape::Given> for V {
    fn into_option(self) -> Option<Reactive<T>> {
        Some(self.into_reactive())
    }
}

impl<T, V: Into<T>> PropOption<T, prop_kind::Converted, prop_shape::Given> for V {
    fn into_option(self) -> Option<T> {
        Some(self.into())
    }
}

impl<T, V: PropNumber<T>> PropOption<T, prop_kind::Numeric, prop_shape::Given> for V {
    fn into_option(self) -> Option<T> {
        Some(self.into_prop())
    }
}

impl<T> PropOption<T, prop_kind::Exact, prop_shape::Given> for T {
    fn into_option(self) -> Option<T> {
        Some(self)
    }
}

#[cfg(test)]
#[path = "markup_option.test.rs"]
mod tests;
