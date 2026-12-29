[logic]
use crate::collections::table::table_row_line::{TableRowLineProps, table_row_line};
use crate::collections::table::table_state::Table;
use crate::shared::rows::RowKey;

/// The rows of a table: in a grid only those on screen and the one the keys act on, and in a table every one of them, since its reader walks only the rows that exist. Built again only as a first column wraps, which makes rows of one height into rows measured each, and as the first column that names the rows comes or the last one goes.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
}

let table = props.table;
let places = table.places;
if table.wraps.peek() {
    places.wrap();
}
let listed = Reactive::of(move || table.rows.with(|rows| rows.to_vec()));
let overscan = match table.grid {
    Some(_) => places.overscan(),
    None => 0.0,
};

[view]
for row in $listed key row.built_under() virtual over:(places.keyed()) overscan:(overscan) keep:(table.kept_rows())
    table_row_line table:table row:(row.peek())
