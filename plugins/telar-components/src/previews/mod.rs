//! The catalog's previews written in Rust, compiled only under `telar/previews`.

#[path = "../layout/list/list.preview.rs"]
mod list;
#[path = "../shared/marks.preview.rs"]
mod marks;
pub(crate) mod sample;

#[cfg(test)]
#[path = "previews.test.rs"]
mod tests;

use telar::preview::PreviewEntry;

pub(crate) fn previews() -> Vec<PreviewEntry> {
    let mut entries = Vec::new();
    entries.extend(list::previews());
    entries.extend(marks::previews());
    entries
}
