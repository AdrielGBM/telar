//! What `#[derive(Route)]` and `#[derive(RouteParams)]` build and read an address with.

use crate::route_params::RouteField;
use crate::{Location, RouteParams, RouteValue};

/// Writes `value` under `key`, unless an address would write `default` the same way.
pub fn write_field<T: RouteField>(
    params: &mut Vec<(String, String)>,
    key: &str,
    value: &T,
    default: &T,
) {
    let texts = value.to_texts();
    if texts != default.to_texts() {
        params.extend(texts.into_iter().map(|text| (key.to_owned(), text)));
    }
}

/// The value `params` writes under `key`, or `None` where it writes none that can be read.
pub fn read_field<T: RouteField>(params: &[(String, String)], key: &str) -> Option<T> {
    let texts: Vec<&str> = params
        .iter()
        .filter(|(name, _)| name == key)
        .map(|(_, text)| text.as_str())
        .collect();
    (!texts.is_empty()).then(|| T::from_texts(&texts)).flatten()
}

/// `location` with a segment for each of `values`.
pub fn with_rest<T: RouteValue>(location: Location, values: &[T]) -> Location {
    values.iter().fold(location, |location, value| {
        location.segment(value.to_text())
    })
}

/// The values the rest of a path writes, or `None` where one cannot be read.
pub fn read_rest<T: RouteValue>(segments: &[String]) -> Option<Vec<T>> {
    segments.iter().map(|text| T::from_text(text)).collect()
}

/// `location` with the parameters `params` writes.
pub fn with_params<P: RouteParams>(location: Location, params: &P) -> Location {
    append_params(location, params.to_params())
}

/// The place `inner` names under `prefix`.
pub fn under(prefix: Location, inner: &Location) -> Location {
    append_params(
        with_rest(prefix, inner.segments()),
        inner.params().iter().cloned(),
    )
}

/// `location` as the route nested past its first `depth` segments reads it.
pub fn below(location: &Location, depth: usize) -> Location {
    append_params(
        Location::from_segments(location.segments().iter().skip(depth).cloned()),
        location.params().iter().cloned(),
    )
}

fn append_params(
    location: Location,
    params: impl IntoIterator<Item = (String, String)>,
) -> Location {
    params.into_iter().fold(location, |location, (key, value)| {
        location.with_param(key, value)
    })
}
