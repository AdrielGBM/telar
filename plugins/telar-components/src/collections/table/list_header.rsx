[logic]
use crate::collections::table::list_form::UNSEEN;
use crate::collections::table::table_state::{Sorted, Table};
use crate::shared::rows::RowKey;
use telar::Role;

/// The header of a table drawn as a list, which draws none: heard where the rows' cells are, one for each column in the order of the cells of a row, each saying whether and which way the rows are sorted by it.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
}

let table = props.table;
let columns = table.every;

[view]
row role:(if table.grid.is_some() && table.nests.peek() { Role::TreeRow } else { Role::Row }) positioned:(table.header_place()) absolute inset_top:(-UNSEEN) inset_start:0 width:(UNSEEN) height:(UNSEEN) clip
    for column in $columns key column.identity()
        box role:(Role::ColumnHeader) a11y_label:(column.peek().label()) sorted:(table.leading_sort(&column.peek().key)) described:(table.sorted_by(&column.peek().key).and_then(Sorted::described))
                absolute:fill
