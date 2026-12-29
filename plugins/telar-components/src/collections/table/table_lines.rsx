[logic]
use crate::collections::table::column_header::{ColumnHeaderProps, column_header};
use crate::collections::table::table_row_line::{TableRowLineProps, table_row_line};
use crate::collections::table::table_state::{Table, line_place};
use crate::shared;
use crate::shared::rows::RowKey;
use telar::{Border, Role, ShapeStyle};

/// The header of a table, one cell naming each column, held at the top of the view while the rows scroll under it, on an opaque surface they cannot show through, and the rows: in a grid only those on screen and the one the keys act on, and in a table every one of them, since its reader walks only the rows that exist.
pub(crate) struct Props<K: RowKey> {
    /// The table.
    pub table: Table<K>,
    /// What a reader calls it. `None` (the default) where the scroll around it is the control it names.
    #[props(some, default)]
    pub label: Option<Reactive<String>>,
}

let (table, label) = (props.table, props.label);
let places = table.places;
let listed = Reactive::of(move || table.rows.with(|rows| rows.to_vec()));
let overscan = match table.grid {
    Some(_) => places.overscan(),
    None => 0.0,
};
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
col role:(label.map(|_| Role::Table)) a11y_label:(label.map(|label| label.get()))
    row role:row positioned:(line_place(0, table.rows.with(|rows| rows.len()))) sticky inset_top:0 align:center shrink:0 height:(table.row_height)
            pad_start:(table.bar_lane().start) pad_end:(table.bar_lane().end) fill:(shared::surface()) surface:(Some(ruled))
        for column in 0..table.width()
            column_header table:table column:column
    for row in $listed key row.built_under() virtual over:(places.keyed()) overscan:(overscan) keep:(table.kept_rows())
        table_row_line table:table row:(row.peek())
