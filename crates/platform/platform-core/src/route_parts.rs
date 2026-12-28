//! What `#[derive(RouteParams)]` builds and reads an address with.

use crate::route_params::RouteField;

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
