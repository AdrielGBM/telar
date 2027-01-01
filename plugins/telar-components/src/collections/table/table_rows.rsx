[logic]
use crate::collections::table::table_panel_line::{TablePanelLineProps, table_panel_line};
use crate::collections::table::table_row_line::{TableRowLineProps, table_row_line};
use crate::collections::table::table_state::Table;
use crate::shared::rows::RowKey;
use telar::RunMotion;

/// The rows of a table: in a grid only those on screen and the one the keys act on, and in a table every one of them, since its reader walks only the rows that exist. Built again only as a first column wraps, which makes rows of one height into rows measured each, as what a first row shows under it does, as a first row opens, which gives each a place for the mark that opens it, as a first column is pinned, whose cells then stand on a ground of their own, and as the first column that names the rows comes or the last one goes.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
}

let table = props.table;
let places = table.places;
if table.wraps.peek() {
    places.wrap();
}
if table.details.peek() {
    places.measure();
}
let runs = match table.nests.peek() {
    true => places.unfolding().runs(),
    false => RunMotion::Instant,
};
let is_tree = telar::untrack(|| table.is_tree());
let listed = Reactive::of(move || table.rows.with(|rows| rows.to_vec()));
let overscan = match table.grid {
    Some(_) => places.overscan(),
    None => 0.0,
};

[view]
for row in $listed key row.built_under() virtual over:(places.keyed()) overscan:(overscan) keep:(table.kept_rows()) motion:(runs)
    if row.peek().shown_under().is_some()
        table_panel_line table:table row:(row.peek())
    else if is_tree
        match row.peek().opens() as opens key *opens
            _
                table_row_line table:table row:(row.peek())
    else
        table_row_line table:table row:(row.peek())
