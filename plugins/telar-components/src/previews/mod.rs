//! The catalog's previews written in Rust, compiled only under `telar/previews`.

#[path = "../layout/list/list.preview.rs"]
mod list;
pub(crate) mod sample;

#[cfg(test)]
#[path = "previews.test.rs"]
mod tests;

use telar::preview::PreviewEntry;

pub(crate) fn previews() -> Vec<PreviewEntry> {
    let mut entries = Vec::new();
    entries.extend(list::previews());
    entries
}
