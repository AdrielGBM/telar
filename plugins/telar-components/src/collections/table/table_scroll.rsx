[logic]
use crate::EmptyContent;
use crate::collections::table::content::Declared;
use crate::collections::table::sorting::{Order, sorted_column};
use crate::collections::table::table_lines::{TableLinesProps, table_lines};
use crate::collections::table::table_state::{Setup, Table, TableTokens, grid_keys};
use crate::feedback::empty_state::rows_or_empty::{RowsOrEmptyProps, rows_or_empty};
use crate::shared::collection::{CollectionState, KeyboardOn};
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::selection::RowSelection;
use telar::focus::FocusId;
use telar::{Direction, Key, NodeId, OwnerCell, ScrollViewport, untrack, use_direction_at};

/// A [`table`](crate::table) as its columns make it, built again as they change: the scroll its header and its rows stand in, a control where the table is a grid, and what it says while it has none.
pub(crate) struct Props<K: RowKey> {
    /// What the table keeps between its builds.
    pub setup: Setup<K>,
    /// What the markup declares.
    pub listed: Reactive<Declared<K>>,
    /// What the table shows while it has no rows.
    pub empty: EmptyContent,
}

let (setup, listed) = (props.setup, props.listed);
let columns = untrack(|| listed.get()).columns;
let ordered = {
    let columns = columns.clone();
    let order = memo(move || {
        let sort = setup.sort_rows.then(|| setup.sort.get()).flatten();
        Order::of(listed.get().rows, sorted_column(&columns, sort.as_ref()))
    });
    memo(move || order.with(Order::sorted))
};
let labels = memo(move || {
    let columns = listed.get().columns;
    Vec::from_iter(columns.iter().map(|column| column.label.get()))
});
let size = setup.size;
let row_height = TableTokens::current().row_height(size);
let wraps = columns.iter().any(|column| column.wrap);
let view: RwSignal<Option<ScrollViewport>> = signal(None);
let places = RowPlaces::new(view, size, row_height, wraps).under_header(row_height);
let grid = setup.grid.map(|walked| {
    CollectionState::new(
        move || ordered.get(),
        RowSelection::new(walked.selection),
        |_| true,
        places,
        walked.on_activate,
    )
});
let host: RwSignal<Option<NodeId>> = signal(None);
let direction = memo(move || host.get().map_or(Direction::Ltr, use_direction_at));
let columns = OwnerCell::new(columns);
let table = Table {
    columns,
    cells: Table::<K>::cells_of(columns, setup.widths, size),
    labels,
    rows: ordered,
    places,
    grid,
    sort: setup.sort,
    on_sort_change: setup.on_sort_change,
    widths: setup.widths,
    row_height,
    direction,
};
places.led_by(setup.handle, move |key| table.sought(key));
let list: RwSignal<Option<FocusId>> = signal(None);
if let Some(grid) = grid {
    effect(move || grid.set_keyboard(list.get().map(KeyboardOn::Rows)));
}
let on_key = move |key: &Key| table.on_key(key, direction.peek());
let nothing = Reactive::of(move || ordered.with(|rows| rows.is_empty()));
let label = setup.label;

[view]
rows_or_empty size:size nothing:nothing kept:row_height empty:(props.empty.clone()) track_node_id:host
    if let Some(grid) = grid
        scroll grow:1 role:grid reserve_bar multiselectable:(grid.selection().is_multiple()) a11y_label:$label
                consumes_keys:(grid_keys(grid.selection().is_multiple())) on_key:(move |key: &Key| on_key(key)) on_focus:(move |now: bool| if now { grid.seed_cursor() })
                focus_ring:(None) active_descendant:(grid.cursor_control())
                track_viewport:view track_focus_id:list
            table_lines table:table
    else
        scroll grow:1 reserve_bar a11y_label:$label track_viewport:view
            table_lines table:table label:label
