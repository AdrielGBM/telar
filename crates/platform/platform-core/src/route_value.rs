//! [`RouteValue`]: one value as the text an address holds.

use semantics_core::LocaleTag;

use crate::{Location, LocationFormat};

/// One value as text, for an address to hold: a segment of a path, or a parameter.
///
/// Numbers, `bool`, `char`, `String`, a [`LocaleTag`] and a [`Location`] are values. An enum of the app's own whose variants have no fields becomes one with `#[derive(RouteValue)]`, each variant written as its name in kebab case (`ByPrice` as `by-price`). Any other type says how it is written by implementing this, since what an address holds is read back by links older than the code.
///
/// A segment of a path cannot be empty, so a value whose text may be stands in a parameter instead.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be written in an address",
    label = "not a `RouteValue`",
    note = "add `#[derive(RouteValue)]` to an enum whose variants have no fields, or implement `telar::RouteValue` to say how it is written and read"
)]
pub trait RouteValue: Sized {
    /// The value as an address writes it, not yet percent-encoded.
    fn to_text(&self) -> String;

    /// The value `text` writes, or `None` where it writes none.
    fn from_text(text: &str) -> Option<Self>;
}

macro_rules! parsed {
    ($($ty:ty),*) => {$(
        impl RouteValue for $ty {
            fn to_text(&self) -> String {
                self.to_string()
            }

            fn from_text(text: &str) -> Option<Self> {
                text.parse().ok()
            }
        }
    )*};
}

parsed!(
    String, bool, char, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

macro_rules! floats {
    ($($ty:ty),*) => {$(
        impl RouteValue for $ty {
            fn to_text(&self) -> String {
                self.to_string()
            }

            // A value that is not equal to itself would make every comparison of its route a move.
            fn from_text(text: &str) -> Option<Self> {
                text.parse().ok().filter(|value: &$ty| !value.is_nan())
            }
        }
    )*};
}

floats!(f32, f64);

impl RouteValue for LocaleTag {
    fn to_text(&self) -> String {
        self.to_string()
    }

    fn from_text(text: &str) -> Option<Self> {
        LocaleTag::parse(text).ok()
    }
}

/// A place in the app, such as where a sign-in page goes next, written as its address (`/account?tab=orders`). It names no locale, as no route does, and an address with a scheme or a host is read without them, so what a link carries never leads outside the app.
impl RouteValue for Location {
    fn to_text(&self) -> String {
        LocationFormat::root().format(&self.clone().without_locale())
    }

    fn from_text(text: &str) -> Option<Self> {
        LocationFormat::root().parse(text)
    }
}

#[cfg(test)]
#[path = "route_value.test.rs"]
mod tests;
