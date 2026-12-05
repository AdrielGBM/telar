//! The catalog's previews written in Rust, compiled only under `telar/previews`.

#[path = "../display/data_table/data_table.preview.rs"]
mod data_table;
#[path = "../workbench/line_gutter/line_gutter.preview.rs"]
mod line_gutter;
#[path = "../layout/list/list.preview.rs"]
mod list;
#[path = "../shared/marks.preview.rs"]
mod marks;
#[path = "../layout/reorder_zones/reorder_zones.preview.rs"]
mod reorder_zones;
#[path = "../layout/reorderable/reorderable.preview.rs"]
mod reorderable;
pub(crate) mod sample;

#[cfg(test)]
#[path = "previews.test.rs"]
mod tests;

use telar::preview::PreviewEntry;

pub(crate) fn previews() -> Vec<PreviewEntry> {
    let mut entries = Vec::new();
    entries.extend(list::previews());
    entries.extend(data_table::previews());
    entries.extend(reorderable::previews());
    entries.extend(reorder_zones::previews());
    entries.extend(line_gutter::previews());
    entries.extend(marks::previews());
    entries
}
