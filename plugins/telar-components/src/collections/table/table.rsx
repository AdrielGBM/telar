[logic]
use crate::EmptyContent;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::table::content::TableContent;
use crate::collections::table::header_menu::{HeaderMenuProps, header_menu};
use crate::collections::table::paging::Paging;
use crate::collections::table::pipeline::{expanded, ordered};
use crate::collections::table::table_lines::{TableLinesProps, table_lines};
use crate::collections::table::table_state::{
    ColumnWidths, Counted, Table, TableSort, TableTokens, columns_of, follow_a_removed_column,
    follow_the_page, heading_of, latched, least_width, sort_words,
};
use crate::feedback::empty_state::rows_or_empty::{RowsOrEmptyProps, rows_or_empty};
use crate::overlays::menu::asked_menu::AskedMenu;
use crate::shared;
use crate::shared::collection::{CollectionState, KeyboardOn};
use crate::shared::row_cells::HeldControls;
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::selection::{RowSelection, Selection};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use telar::focus::FocusId;
use telar::{
    Announcement, Binding, ControlSize, Direction, Key, NodeId, Role, ScrollViewport,
    use_direction_at,
};

/// Rows of data under a header of columns, declared in its markup: [`table_column`](crate::table_column)s, then [`table_row`](crate::table_row)s written by hand or in a `for … key` loop, each holding [`cell`](crate::cell)s.
///
/// `C` names the columns, an enum of them as a rule: each column takes one as its [`key`](crate::TableColumnProps::key), and each cell says which it stands in, whatever order the row writes them in. A column under an `if` comes and goes with its cells, which stay under their own header; a column no cell of a row names is blank there. The view, the cursor and what the other columns' cells hold stay as they were while columns change.
///
/// It fills the height its parent gives it and scrolls within it, header held at the top. A [sortable](crate::TableColumnProps::sortable) column's header sorts the rows by it, then the other way, then leaves them as they were listed; with Shift it does so after the columns they are sorted by already, which order them first, and each such header shows its place. The context-menu key, Shift+F10, a secondary press or a long press on that header opens a menu of each way to sort, which also adds the column to those the rows are sorted by and stops sorting by it; a [`context_menu`](crate::context_menu) around the table goes on answering everywhere else. A reader is told what the rows are sorted by as it changes. A [resizable](crate::TableColumnProps::resizable) one holds a splitter on its inline-end edge, the [`resize_handle`](crate::resize_handle) a reader hears as "Resize Name column" with the column's width as its value: dragged, or focused with Tab and stepped with the arrow keys, Home taking it to its narrowest and Escape putting a drag back. A column resized keeps the width it was given in [`widths`](Self::widths) as though it were fixed, so the flexible columns left share what the fixed ones leave, and columns that add up to more than the table scroll it sideways.
///
/// What it is to a reader follows what the caller hands it:
///
/// - **A table**, read with a reader's own table commands, while it takes none of [`selection`](Self::selection), [`on_change`](Self::on_change) and [`on_activate`](Self::on_activate). Every row is built, since those commands walk only rows that exist and a reader moving through a table tells the application nothing, so it suits rows of a modest number. A sortable header holds a button that sorts by it, a Tab stop of its own.
/// - **A grid**, one Tab stop walked cell by cell, once it takes any of them. It builds only the rows on screen and the row of the keyboard's cursor, so thousands of rows cost what a screenful does. The arrows, Home and End move along a row, Ctrl with them to the table's corners, Page Up and Page Down by a screenful; Enter, Space or a press on a row's cell chooses the row, and on a sortable column's header sorts by it, after the others with Shift. Bound to a [`Selection::Many`], the grid says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter on a row, or a second press on it soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
///
/// A [`table_row`](crate::table_row) that holds more of them after its cells opens to show them and shuts again, as [`expanded`](Self::expanded) says, with a mark at the start of its first cell: a press there opens or shuts it, and in a grid, which a reader then hears as a tree of rows saying how deep each is, so does the arrow toward the end on the first cell, and the one toward the start shuts it or goes up to the row it is inside. In a table that is read the mark is a button, a Tab stop that says whether the row is open. The rows inside another are sorted among themselves, counted in the page they are shown on, and chosen apart from it.
///
/// Every row stands at [`TableTokens::row_height`](crate::TableTokens::row_height), unless a column [wraps](crate::TableColumnProps::wrap): then each row is as tall as its tallest cell.
///
/// Its content is refused where it breaks what a table holds, as the markup's author is told: two columns or two rows sharing a key, and two cells of a row in one column. Content that comes to break it later leaves the table as it was, and the log says why.
#[props(former(columns = "write a `table_column` for each", rows = "write a `table_row` for each, in a `for` with a `key`", on_sort = on_sort_change, selection_mode = "bind `selection:` to a `Selection::One` or a `Selection::Many`", selected = selection, selected_rows = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", on_selection_change = on_change, empty_label = "write an `empty_state slot:\"empty\"`", color = "the theme decides it"))]
pub struct Props<K: RowKey, C: RowKey> {
    /// The columns and the rows.
    #[props(default)]
    pub children: TableContent<K, C>,
    /// How large the rows and the header are drawn: their height, padding, text and sort marks, and the message shown while there are no rows, as [`ControlSize`] works them out. What a [`cell`](crate::cell) draws of its own is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// The columns the rows are sorted by, the first before the rest, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a header sets. Rows alike in all of them stay as they were listed, and so do all while it is empty. `None` (the default) is a table that keeps its own, starting unsorted. Rows stay sorted by a column that is no longer shown.
    #[props(some, into, default)]
    pub sort: Option<Binding<Vec<TableSort<C>>>>,
    /// Fired with the sort a header asked for, empty where it asked for none.
    #[props(some, default)]
    pub on_sort_change: Option<Handler<fn(Vec<TableSort<C>>)>>,
    /// Whether the table orders its rows by the sort itself. On by default; off for rows the application orders as it hears [`on_sort_change`](Self::on_sort_change), rows fetched sorted, which the table then shows as given.
    #[props(default = true)]
    pub sort_rows: bool,
    /// How many rows are shown at a time, one at least, the rest on pages of their own, turned to by [`page`](Self::page). The rows are sorted before they are parted, choosing them all or from one to another reaches every page, and a reader hears each row's place among them all. `None` (the default) shows every row.
    #[props(some, into, default)]
    pub page_size: Option<Reactive<usize>>,
    /// The page shown, counted from 1, a signal or a part of a value one holds, which a [`pagination`](crate::pagination) handed the same one turns; needs [`page_size`](Self::page_size). A page past the last shows the last, and the value is left as it is. A page turned to shows from its top, the keyboard's cursor on its first row. `None` (the default) is the first.
    #[props(some, into, default)]
    pub page: Option<Binding<usize>>,
    /// Keeps the signal at how many pages the rows take, one at least, what a `pagination` takes as its `pages`.
    #[props(some, default)]
    pub track_pages: Option<RwSignal<usize>>,
    /// How many rows come before those the table holds, for a page of rows a server sends: a reader hears each row's place among them all. 0 (the default) for a table that holds the first.
    #[props(some, into, default, excludes(page_size))]
    pub rows_before: Option<Reactive<usize>>,
    /// How many rows there are in all, for a table that holds a part of them. `None` (the default) is what the table holds, or, with [`rows_before`](Self::rows_before), a number nobody knows, as where a server only says whether there are more, which a reader is told as one.
    #[props(some, into, default, excludes(page_size))]
    pub rows_total: Option<Reactive<usize>>,
    /// The rows open, by key, of those that hold rows: a signal or a part of a value one holds, which a press or a key on such a row sets. A row shut takes those open inside it with it, and a key no row has opens nothing. `None` (the default) is a table that keeps its own, starting with every row shut.
    #[props(some, into, default)]
    pub expanded: Option<Binding<HashSet<K>>>,
    /// Runs with the keys of the rows open each time the person opens or shuts one. A change written through `expanded` by the app does not run it.
    #[props(some, default)]
    pub on_expanded_change: Option<Handler<fn(HashSet<K>)>>,
    /// The widths of the columns resized, a signal or a part of a value one holds, which a drag or a key on a splitter sets. `None` (the default) is a table that keeps its own, starting with every column at its own width.
    #[props(some, into, default)]
    pub widths: Option<Binding<ColumnWidths<C>>>,
    /// Runs with the widths of the columns resized, by the column's key, each time the person resizes one: whenever a splitter's drag or key step moves it, and again with the widths before a drag when Escape puts it back. A change written through `widths` by the app does not run it.
    #[props(some, default)]
    pub on_widths_change: Option<Handler<fn(ColumnWidths<C>)>>,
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
if props.page_size.is_none() && (props.page.is_some() || props.track_pages.is_some()) {
    return Err(LayoutError::Engine(
        "a `table` that shows a `page` is told how many rows one holds, its `page_size`".into(),
    ));
}
let listed = props.children.declared()?;
let (selection, on_change, on_activate) = (props.selection, props.on_change, props.on_activate);
let walked = selection.is_some() || on_change.is_some() || on_activate.is_some();
let (size, sort_rows) = (props.size, props.sort_rows);
let sort = shared::heard(
    props.sort.unwrap_or_else(|| signal(Vec::new()).into()),
    props.on_sort_change,
);
let said = signal(Announcement::default());
let widths = shared::heard(
    props
        .widths
        .unwrap_or_else(|| signal(ColumnWidths::<C>::new()).into()),
    props.on_widths_change,
);
let columns = columns_of(listed, widths, size);
let sort = sort.on_set(move |sort| said.update(|said| said.say(sort_words(columns, &sort))));
let sorts = move || match sort_rows {
    true => sort.get(),
    false => Vec::new(),
};
let top = ordered(listed, sorts);
let nests = latched(move || listed.with(|listed| listed.rows.iter().any(|row| row.opens())));
let open = shared::heard(
    props
        .expanded
        .unwrap_or_else(|| signal(HashSet::new()).into()),
    props.on_expanded_change,
);
let all = expanded(listed, top, sorts, nests, open)?;
let paging = props
    .page_size
    .map(|size| Paging::new(props.page, size, all));
let rows = paging.map_or(all, |paging| paging.rows(all));
if let Some((pages, paging)) = props.track_pages.zip(paging) {
    effect(move || pages.set(paging.pages.get()));
}
let (rows_before, rows_total) = (props.rows_before, props.rows_total);
let counted = memo(move || {
    let rows = rows.get();
    let by_level = walked && nests.get();
    let held = match (paging, by_level) {
        (_, true) => top.with(|rows| rows.len()),
        (Some(_), false) => all.with(|rows| rows.len()),
        (None, false) => rows.len(),
    };
    let before = match (paging, rows_before) {
        (Some(_), _) if by_level => 0,
        (Some(paging), _) => paging.before(),
        (None, Some(before)) => before.get(),
        (None, None) => 0,
    };
    let total = match (paging, rows_total) {
        (Some(_), _) => Some(held),
        (None, Some(total)) => Some(total.get().max(before + held)),
        (None, None) => rows_before.is_none().then_some(held),
    };
    Counted {
        rows,
        before,
        total,
    }
});
let wraps = latched(move || columns.with(|columns| columns.iter().any(|column| column.wraps)));
let row_height = TableTokens::current().row_height(size);
let view: RwSignal<Option<ScrollViewport>> = signal(None);
let places = RowPlaces::fixed(view, size, row_height).under_header(row_height);
if wraps.peek() {
    places.wrap();
}
let grid = walked.then(|| {
    CollectionState::starting(
        move || rows.get(),
        RowSelection::new(Selection::heard(selection, on_change)),
        |_| true,
        places,
        on_activate,
        move || columns.with(|columns| columns.first().map(|column| column.key.clone())),
    )
    .part_of(move || all.get())
});
let host: RwSignal<Option<NodeId>> = signal(None);
let direction = memo(move || host.get().map_or(Direction::Ltr, use_direction_at));
let table = Table {
    listed,
    columns,
    counted,
    heading: heading_of(columns),
    least_width: least_width(columns),
    rows,
    all,
    expanded: open,
    nests,
    paging,
    wraps,
    places,
    grid,
    controls: HeldControls::new(),
    sort,
    header_menu: AskedMenu::new(None, None),
    asked_about: signal(None),
    widths,
    row_height,
    direction,
};
follow_the_page(table);
places.led_by(props.handle, move |key| table.sought(key));
let list: RwSignal<Option<FocusId>> = signal(None);
let drawn_as_tree = signal(table.is_tree());
let handed_over = Rc::new(Cell::new(false));
effect({
    let handed_over = Rc::clone(&handed_over);
    move || {
        if !table.is_tree() || drawn_as_tree.peek() {
            return;
        }
        // A scroll is the control it was built as, so a grid whose rows come to open is built anew where it stood.
        handed_over.set(table.grid().holds_focus());
        let stood = places.viewport().peek_offset();
        drawn_as_tree.set(true);
        places.viewport().scroll_to(stood.0, stood.1);
    }
});
if let Some(grid) = grid {
    follow_a_removed_column(columns, grid);
    effect(move || {
        let list = list.get();
        grid.set_keyboard(list.map(KeyboardOn::Rows));
        if list.is_some() && handed_over.replace(false) {
            grid.take_focus();
        }
    });
}
let on_key = move |key: &Key| table.on_key(key, direction.peek());
let nothing = Reactive::of(move || rows.with(|rows| rows.is_empty()));
let label = props.label;

[view]
rows_or_empty size:size nothing:nothing kept:row_height empty:(props.empty.clone()) commands:(table.commands()) track_node_id:host
    if let Some(grid) = grid
        match $drawn_as_tree as is_tree key *is_tree
            is_tree
                scroll grow:1 role:(if is_tree.peek() { Role::TreeGrid } else { Role::Grid }) reserve_bar multiselectable:(grid.selection().is_multiple()) a11y_label:$label
                        consumes_keys:(table.keys()) on_key:(move |key: &Key| on_key(key)) on_focus:(move |now: bool| if now { grid.seed_cursor() })
                        focus_ring:(None) active_descendant:(grid.cursor_control())
                        track_viewport:view track_focus_id:list
                    table_lines table:table
    else
        scroll grow:1 reserve_bar a11y_label:$label track_viewport:view
            table_lines table:table label:label
    header_menu table:table host:host
    box role:status absolute announces:$said
