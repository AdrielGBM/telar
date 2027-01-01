[logic]
use crate::collections::table::column_header::{ColumnHeaderProps, column_header};
use crate::collections::table::list_header::{ListHeaderProps, list_header};
use crate::collections::table::table_row_line::{TableRowLineProps, table_row_line};
use crate::collections::table::table_rows::{TableRowsProps, table_rows};
use crate::collections::table::table_state::{Table, bar_lane};
use crate::shared;
use crate::shared::rows::RowKey;
use telar::{Border, NodeId, Role, ShapeStyle, Side};

/// The header of a table, one cell naming each column, held at the top of the view while the rows scroll under it, on an opaque surface they cannot show through, the rows, and the row of their totals held at the bottom the same way.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// What a reader calls it. `None` (the default) where the scroll around it is the control it names.
    #[props(some, default)]
    pub label: Option<Reactive<String>>,
}

let (table, label) = (props.table, props.label);
let columns = table.columns;
let form = memo(move || (table.is_tree(), table.as_list.get()));
let header: RwSignal<Option<NodeId>> = signal(None);
effect(move || {
    if let Some(header) = header.get() {
        table.takes_columns(header);
    }
});
let drawn = memo(move || {
    (
        table.as_list.get(),
        table.list.details.with(|details| !details.is_empty()),
        table.wraps.get(),
        table.details.get(),
        table.heading.with(|columns| !columns.is_empty()),
        table.pinned.get(),
        // Rows that open unfold as they come, and those of another page do not.
        table
            .nests
            .get()
            .then(|| table.paging.map(|paging| paging.shown.get())),
    )
});
// Painted over the cells rather than given room of its own, so the header stands as tall as a row on a surface of whole cells.
let ruled = |side: Side| {
    Handler::from(move |style: RectStyle, _: Rect| {
        let across = |at: Side| match at == side {
            true => shared::border_width(),
            false => 0.0,
        };
        let (top, bottom) = (across(Side::Above), across(Side::Below));
        style.with_border(Border::per_side(shared::border(), top, 0.0, bottom, 0.0))
    })
};
let (ruled_below, ruled_above) = (ruled(Side::Below), ruled(Side::Above));
let summed = memo(move || table.totals.with(Option::is_some));

// A stroke that chooses cells is heard on the rows alone: one begun on the header is the header's.
let area: RwSignal<Option<NodeId>> = signal(None);
let drags = move || {
    if let Some(within) = area.peek() {
        table.drag_cells(within);
    }
};
let holds = move || {
    if let Some(within) = area.peek() {
        table.hold_cells(within);
    }
};

[view]
col role:(label.map(|_| Role::Table)) a11y_label:(label.map(|label| label.get())) min_width:(table.least_width.get())
    match $form as form key *form
        (_, true)
            list_header table:table
        (is_tree, false)
            row role:(if is_tree.peek() { Role::TreeRow } else { Role::Row }) positioned:(table.header_place()) track_node_id:header sticky inset_top:0 align:center shrink:0 height:(table.row_height)
                    pad_end:(bar_lane()) fill:(shared::surface()) surface:(Some(ruled_below))
                for column in $columns key column.identity()
                    match (table.has_menu(&column.peek()), column.peek().is_movable(), table.pinned.get()) as built key *built
                        _
                            column_header table:table column:(column.peek())
    match $drawn as drawn key *drawn
        _
            if table.cells.is_some()
                col track_node_id:area on_press_within:drags on_long_press:holds
                    table_rows table:table
            else
                table_rows table:table
            if $summed
                if let Some(totals) = table.totals.peek()
                    col sticky inset_bottom:0 shrink:0 fill:(shared::surface()) surface:(Some(ruled_above))
                        table_row_line table:table row:totals
