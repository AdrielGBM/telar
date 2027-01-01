[logic]
use crate::collections::table::column_header::{ColumnHeaderProps, column_header};
use crate::collections::table::table_rows::{TableRowsProps, table_rows};
use crate::collections::table::table_state::{Table, line_place};
use crate::shared;
use crate::shared::rows::RowKey;
use telar::{Border, Role, ShapeStyle, untrack};

/// The header of a table, one cell naming each column, held at the top of the view while the rows scroll under it, on an opaque surface they cannot show through, and the rows.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// What a reader calls it. `None` (the default) where the scroll around it is the control it names.
    #[props(some, default)]
    pub label: Option<Reactive<String>>,
}

let (table, label) = (props.table, props.label);
let (columns, is_tree) = (table.columns, untrack(|| table.is_tree()));
// Its rows say how deep they are and where among those beside them, which the header is neither.
let placed =
    move || (!is_tree).then(|| line_place(0, table.counted.with(|counted| counted.total)));
let drawn = memo(move || {
    (
        table.wraps.get(),
        table.heading.with(|columns| !columns.is_empty()),
        // Rows that open unfold as they come, and those of another page do not.
        table
            .nests
            .get()
            .then(|| table.paging.map(|paging| paging.shown.get())),
    )
});
// Painted over the cells rather than given room of its own, so the header stands as tall as a row on a surface of whole cells.
let ruled = Handler::from(|style: RectStyle, _: Rect| {
    style.with_border(Border::per_side(
        shared::border(),
        0.0,
        0.0,
        shared::border_width(),
        0.0,
    ))
});

[view]
col role:(label.map(|_| Role::Table)) a11y_label:(label.map(|label| label.get())) min_width:(table.least_width.get())
    row role:(if is_tree { Role::TreeRow } else { Role::Row }) positioned:(placed()) sticky inset_top:0 align:center shrink:0 height:(table.row_height)
            pad_start:(table.bar_lane().start) pad_end:(table.bar_lane().end) fill:(shared::surface()) surface:(Some(ruled))
        for column in $columns key column.identity()
            match table.has_menu(&column.peek()) as has_menu key *has_menu
                _
                    column_header table:table column:(column.peek())
    match $drawn as drawn key *drawn
        _
            table_rows table:table
