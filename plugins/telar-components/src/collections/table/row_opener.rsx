[logic]
use std::rc::Rc;

use crate::collections::table::content::TableLine;
use crate::collections::table::table_state::{Table, TableTokens};
use crate::shared;
use crate::shared::disclosure_chevron::row_mark;
use crate::shared::rows::RowKey;
use telar::Press;

/// What stands before the first cell's words in a table whose rows open: as much room as the row is deep, then the mark a press opens or shuts it with, or the room of one where it does not open, so its words line up with those of the rows beside it. The mark is a button of its own in a table that is read, named as its row is, and in a grid, whose row says it is open and whose keys open it, is no part of what a reader hears.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The row as it was declared.
    pub row: Rc<TableLine<K, C>>,
}

let (table, row) = (props.table, props.row);
let (size, line) = (table.size(), table.places.line_height());
let (icon, gap) = (shared::icon_size(size), shared::gap_sm(size));
let level = table.level_of(row.id.clone());
let indent = TableTokens::current().indent(size);
let opens = {
    let row = Rc::clone(&row);
    Reactive::of(move || row.opens())
};
let open = {
    let id = row.id.clone();
    Reactive::of(move || table.is_open(&id))
};
let toggle = {
    let id = row.id.clone();
    move |_: Press| table.toggle(&id)
};
let name = move || {
    let heading = table.heading.with(|columns| row.said_in(columns));
    heading.unwrap_or_else(|| row.first_text())
};
let mark = row_mark(size, open);

[view]
row shrink:0 align:center pad_start:(level.get().saturating_sub(1) as f32 * indent) pad_end:(gap)
    if !$opens
        row width:(icon) height:(line) shrink:0
    else if table.grid.is_some()
        row role:group a11y:hidden on_press:(toggle.clone()) width:(icon) height:(line) shrink:0 align:center justify:center
            children mark
    else
        row role:button a11y_label:(name()) expanded:open on_press:(toggle.clone()) width:(icon) height:(line) shrink:0 align:center justify:center
            children mark
