[logic]
use crate::EmptyContent;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::table::content::TableContent;
use crate::collections::table::table_scroll::{TableScrollProps, table_scroll};
use crate::collections::table::table_state::{
    ColumnShape, ColumnWidths, Setup, TableSort, Walked,
};
use crate::shared;
use crate::shared::rows::RowKey;
use crate::shared::selection::Selection;
use telar::{Binding, ControlSize, LayoutError, untrack};

/// Rows of data under a header of columns, declared in its markup: [`table_column`](crate::table_column)s, then [`table_row`](crate::table_row)s written by hand or in a `for … key` loop, each holding a [`cell`](crate::cell) per column.
///
/// It fills the height its parent gives it and scrolls within it, header held at the top. A [sortable](crate::TableColumnProps::sortable) column's header sorts the rows by it, and again the other way; a [resizable](crate::TableColumnProps::resizable) one holds a splitter on its inline-end edge, the [`resize_handle`](crate::resize_handle) a reader hears as "Resize Name column" with the column's width as its value: dragged, or focused with Tab and stepped with the arrow keys, Home taking it to its narrowest and Escape putting a drag back. A column resized keeps the width it was given in [`widths`](Self::widths) as though it were fixed, so the flexible columns left share what the fixed ones leave, and columns that add up to more than the table scroll it sideways.
///
/// What it is to a reader follows what the caller hands it:
///
/// - **A table**, read with a reader's own table commands, while it takes none of [`selection`](Self::selection), [`on_change`](Self::on_change) and [`on_activate`](Self::on_activate). Every row is built, since those commands walk only rows that exist and a reader moving through a table tells the application nothing, so it suits rows of a modest number. A sortable header holds a button that sorts by it, a Tab stop of its own.
/// - **A grid**, one Tab stop walked cell by cell, once it takes any of them. It builds only the rows on screen and the row of the keyboard's cursor, so thousands of rows cost what a screenful does. The arrows, Home and End move along a row, Ctrl with them to the table's corners, Page Up and Page Down by a screenful; Enter, Space or a press on a row's cell chooses the row, and on a sortable column's header sorts by it. Bound to a [`Selection::Many`], the grid says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter on a row, or a second press on it soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
///
/// Every row stands at [`TableTokens::row_height`](crate::TableTokens::row_height), unless a column [wraps](crate::TableColumnProps::wrap): then each row is as tall as its tallest cell.
///
/// Its content is refused where it breaks what a table holds, as the markup's author is told: two columns or two rows sharing a key, and a row with more cells than there are columns.
#[props(former(columns = "write a `table_column` for each", rows = "write a `table_row` for each, in a `for` with a `key`", on_sort = on_sort_change, selection_mode = "bind `selection:` to a `Selection::One` or a `Selection::Many`", selected = selection, selected_rows = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", on_selection_change = on_change, empty_label = "write an `empty_state slot:\"empty\"`", color = "the theme decides it"))]
pub struct Props<K: RowKey> {
    /// The columns and the rows.
    #[props(default)]
    pub children: TableContent<K>,
    /// How large the rows and the header are drawn: their height, padding, text and sort marks, and the message shown while there are no rows, as [`ControlSize`] works them out. What a [`cell`](crate::cell) draws of its own is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// The sort, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a header sets. `None` (the default) is a table that keeps its own, starting unsorted.
    #[props(some, into, default)]
    pub sort: Option<Binding<Option<TableSort>>>,
    /// Fired with the sort a header asked for.
    #[props(some, default)]
    pub on_sort_change: Option<Handler<fn(TableSort)>>,
    /// Whether the table orders its rows by the sort itself. On by default; off for rows the application orders as it hears [`on_sort_change`](Self::on_sort_change), rows fetched sorted, which the table then shows as given.
    #[props(default = true)]
    pub sort_rows: bool,
    /// The widths of the columns resized, a signal or a part of a value one holds, which a drag or a key on a splitter sets. `None` (the default) is a table that keeps its own, starting with every column at its own width.
    #[props(some, into, default)]
    pub widths: Option<Binding<ColumnWidths>>,
    /// Runs with the widths of the columns resized, by column id, each time the person resizes one: whenever a splitter's drag or key step moves it, and again with the widths before a drag when Escape puts it back. A change written through `widths` by the app does not run it.
    #[props(some, default)]
    pub on_widths_change: Option<Handler<fn(ColumnWidths)>>,
    /// The rows chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). Makes the table a grid. `None` (the default) chooses none, unless [`on_change`](Self::on_change) or [`on_activate`](Self::on_activate) is handed, which chooses one row at a time, kept by the table itself.
    #[props(some, into, default)]
    pub selection: Option<Selection<K>>,
    /// Runs with the rows chosen, by key, each time the person changes which are: one at most in a [`Selection::One`], in the order they were chosen in a [`Selection::Many`]. A change written through `selection` by the app does not run it. Makes the table a grid.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Vec<K>)>>,
    /// Fired with the key of a row acted on: Enter on one of its cells, or a second press on it soon after a first, each choosing it alone. Makes the table a grid. The header is never activated: Enter or a press there sorts.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What the application brings a row into view with, by its key, built or not, moving neither the focus nor the selection: see [`RowsHandle`]. `None` (the default) leaves the view to the person and the keyboard.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// What a reader calls the table: "Assets", "Version history".
    #[props(into)]
    pub label: Reactive<String>,
    /// What the table shows under its header while it has no rows: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as the last row goes. Nothing written (the default) shows one titled by the localized `telar_components.nothing_to_show` message.
    #[props(default)]
    pub empty: EmptyContent,
}

props.empty.check()?;
let declared = props.children.declared();
untrack(|| declared.get())?;
let listed = Reactive::of(move || {
    declared
        .get()
        .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
});
let (selection, on_change, on_activate) = (props.selection, props.on_change, props.on_activate);
let walked = selection.is_some() || on_change.is_some() || on_activate.is_some();
let setup = Setup {
    size: props.size,
    sort: props.sort.unwrap_or_else(|| signal(None).into()),
    on_sort_change: props.on_sort_change,
    sort_rows: props.sort_rows,
    widths: shared::heard(
        props
            .widths
            .unwrap_or_else(|| signal(ColumnWidths::new()).into()),
        props.on_widths_change,
    ),
    grid: walked.then(|| Walked {
        selection: Selection::heard(selection, on_change),
        on_activate,
    }),
    handle: props.handle,
    label: props.label,
};
let shape = memo(move || {
    let columns = listed.get().columns;
    Vec::from_iter(columns.iter().map(|column| ColumnShape::of(column)))
});

[view]
col grow:1 min_height:0
    match $shape as shape key shape.clone()
        _
            table_scroll setup:setup listed:listed empty:(props.empty.clone())
