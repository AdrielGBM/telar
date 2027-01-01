[logic]
use crate::EmptyContent;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::table::cell_choice::CellChoice;
use crate::collections::table::cell_ranges::CellRanges;
use crate::collections::table::column_order::{HeaderDrag, arranged};
use crate::collections::table::column_pins::{ColumnPins, Held};
use crate::collections::table::content::{TableContent, TableLine};
use crate::collections::table::groups::{GroupPath, grouped};
use crate::collections::table::header_menu::{HeaderMenuProps, header_menu};
use crate::collections::table::list_bar::{ListBarProps, list_bar};
use crate::collections::table::list_form::{ListColumns, drawn_as_list, keep_the_keyboard};
use crate::collections::table::paging::Paging;
use crate::collections::table::pipeline::{Opening, ended_by, expanded, ordered};
use crate::collections::table::table_lines::{TableLinesProps, table_lines};
use crate::collections::table::table_state::{
    ColumnWidths, Counted, Table, TableSort, TableTokens, columns_of, follow_a_removed_column,
    follow_the_page, heading_of, latched, least_width, shown_of, sort_words,
};
use crate::feedback::empty_state::rows_or_empty::{RowsOrEmptyProps, rows_or_empty};
use crate::overlays::menu::asked_menu::AskedMenu;
use crate::shared;
use crate::shared::collection::{CollectionState, KeyboardOn};
use crate::shared::drag_label::{DragLabelProps, drag_label};
use crate::shared::row_cells::HeldControls;
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::selection::{RowSelection, Selection};
use std::collections::HashSet;
use std::rc::Rc;
use telar::focus::FocusId;
use telar::{
    Announcement, Binding, ControlSize, Direction, Key, NodeId, OwnerCell, Role,
    ScrollViewport, use_direction_at,
};

/// Rows of data under a header of columns, declared in its markup: [`table_column`](crate::table_column)s, then [`table_row`](crate::table_row)s written by hand or in a `for … key` loop, each holding [`cell`](crate::cell)s.
///
/// `C` names the columns, an enum of them as a rule: each column takes one as its [`key`](crate::TableColumnProps::key), and each cell says which it stands in, whatever order the row writes them in. A column under an `if` comes and goes with its cells, which stay under their own header; a column no cell of a row names is blank there. The view, the cursor and what the other columns' cells hold stay as they were while columns change.
///
/// It fills the height its parent gives it and scrolls within it, header held at the top. A [sortable](crate::TableColumnProps::sortable) column's header sorts the rows by it, then the other way, then leaves them as they were listed; with Shift it does so after the columns they are sorted by already, which order them first, and each such header shows its place. The context-menu key, Shift+F10, a secondary press or a long press on that header opens a menu of each way to sort, which also adds the column to those the rows are sorted by and stops sorting by it; a [`context_menu`](crate::context_menu) around the table goes on answering everywhere else. A reader is told what the rows are sorted by as it changes. A [resizable](crate::TableColumnProps::resizable) one holds a splitter on its inline-end edge, the [`resize_handle`](crate::resize_handle) a reader hears as "Resize Name column" with the column's width as its value: dragged, or focused with Tab and stepped with the arrow keys, Home taking it to its narrowest and Escape putting a drag back. A column resized keeps the width it was given in [`widths`](Self::widths) as though it were fixed, so the flexible columns left share what the fixed ones leave, and columns that add up to more than the table scroll it sideways. A [movable](crate::TableColumnProps::movable) one is dragged by its header, by the mouse or a finger, along the others to the line that says where it lands, and its menu moves it past the one before it or the one after; its cells go with it, a cursor on it stays on it, and a reader is told where it stands then. A [pinnable](crate::TableColumnProps::pinnable) one is pinned at either edge of the table and let go of from that menu: it stays there, as [`pinned`](Self::pinned) says, while the others scroll sideways under it, and what the keyboard goes to stops clear of it. Where the columns pinned would take more than half the table's width, the innermost scroll with the others until it is wider.
///
/// What it is to a reader follows what the caller hands it:
///
/// - **A table**, read with a reader's own table commands, while it takes none of [`selection`](Self::selection), [`on_change`](Self::on_change), [`cell_selection`](Self::cell_selection), [`on_cell_selection_change`](Self::on_cell_selection_change) and [`on_activate`](Self::on_activate). Every row is built, since those commands walk only rows that exist and a reader moving through a table tells the application nothing, so it suits rows of a modest number. A sortable header holds a button that sorts by it, a Tab stop of its own.
/// - **A grid**, one Tab stop walked cell by cell, once it takes any of them. It builds only the rows on screen and the row of the keyboard's cursor, so thousands of rows cost what a screenful does. The arrows, Home and End move along a row, Ctrl with them to the table's corners, Page Up and Page Down by a screenful; Enter, Space or a press on a row's cell chooses the row, and on a sortable column's header sorts by it, after the others with Shift. Bound to a [`Selection::Many`], the grid says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter on a row, or a second press on it soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
///
/// A grid handed [`cell_selection`](Self::cell_selection) or [`on_cell_selection_change`](Self::on_cell_selection_change) chooses cells rather than rows, in ranges. A press chooses the cell under it, one dragged by the mouse every cell from there to the pointer, scrolling as it goes past an edge; Shift with a press stretches the last range to it, and Ctrl (Command on a Mac) adds the cell, or the range dragged from it, or takes it away where it was chosen. A finger held on a cell starts a range that dragging it stretches, while one that moves at once scrolls; lifted without moving, it asks for the [`context_menu`](crate::context_menu) around the table. The arrows choose the cell they reach, and with Shift, as Home, End, Page Up and Page Down do with it, stretch the range, with Ctrl too to the first or the last row or column; Ctrl+A chooses every cell, Ctrl+Space the column, Shift+Space the row, and Escape leaves the cursor's cell alone. The menu of every header chooses its column. Copied, the way a field's text is or by a menu's [`EditCommand::Copy`](telar::EditCommand), they go to the clipboard as spreadsheets take them: the [`text`](crate::CellProps::text) of each, whether or not its row is in view, a tab between one and the next and a row to a line, in the order both are shown; quoted where that text holds a tab, a line break or a quote, and with a blank line between one range and the next. While none is chosen, the cursor's cell is copied. The text is copied as it is written: a spreadsheet takes one that begins with `=`, `+`, `-` or `@` for a formula, so a table that shows what strangers wrote decides what such a cell says. Each cell says whether it is chosen, and a reader hears how many rows and columns a range takes once it settles.
///
/// Its rows are gathered under what they hold in the columns [`groups`](Self::groups) names, each group under a row that says what its rows hold, how many they are and what their cells come to in every column with an [`aggregate`](crate::TableColumnProps::aggregate), worked out again as they change: a press, Enter or Space on that row, or the arrows along the line, shut and open it, a row whose value changes goes to its new group with the cursor on it, and a shut group is opened for a row in it to be brought into view. The menu of a [groupable](crate::TableColumnProps::groupable) column's header groups them by it too, inside the groups there are, or stops, the cursor staying on that header and a reader told which. A group's row is never chosen, by a range of cells neither, nor activated, and counts as one of a page's.
///
/// [`totals`](Self::totals) adds a last row that says what every row comes to in those columns, at the bottom of the view while the others scroll under it.
///
/// A [`table_row`](crate::table_row) that holds more of them after its cells, or a [`table_row_panel`](crate::table_row_panel) with a text, a form or a chart of its own, opens to show them under it and shuts again, as [`expanded`](Self::expanded) says, with a mark at the start of its first cell: a press there opens or shuts it, and in a grid, which a reader then hears as a tree of rows saying how deep each is, so does the arrow toward the end on the first cell, and the one toward the start shuts it or goes up to the row it is inside. In a table that is read the mark is a button, a Tab stop that says whether the row is open. The rows inside another are sorted among themselves, counted in the page they are shown on, and chosen apart from it, and a panel goes wherever its row does.
///
/// Every row stands at [`TableTokens::row_height`](crate::TableTokens::row_height), unless a column [wraps](crate::TableColumnProps::wrap): then each row is as tall as its tallest cell.
///
/// Its content is refused where it breaks what a table holds, as the markup's author is told: two columns or two rows sharing a key, and two cells of a row in one column. Content that comes to break it later leaves the table as it was, and the log says why.
///
/// # On a narrow surface
///
/// On a surface narrower than the theme's `breakpoint_narrow`, its columns do not all fit and the table scrolls sideways. One whose columns say where they stand there, with [`narrow`](crate::TableColumnProps::narrow), is drawn as a list instead: each row says what it is in strong text, over its details on one line, those that say nothing left out, with one value at its end and a rule under it. The columns given no place are not drawn, and nor is the header.
///
/// ```text
/// table_column key:FileColumn::Name label:"Name" sortable narrow:(NarrowPlace::Main)
/// table_column key:FileColumn::Kind label:"Kind" sortable narrow:(NarrowPlace::Details)
/// table_column key:FileColumn::Size label:"Size" sortable narrow:(NarrowPlace::End)
/// table_column key:FileColumn::Owner label:"Owner"
/// ```
///
/// A row that holds a [`narrow`](crate::TableRowProps::narrow) slot draws itself there instead, edge to edge: a card, say. Its columns then say no places, and a row without the slot shows its first column alone.
///
/// Over the rows, where a column can be sorted or grouped by, stand the table's label, unless it is hidden with `label_hidden`, and a button that says what the rows are sorted by and which way. It opens a menu of those columns, drawn in the rows or not, each holding what its header's menu does.
///
/// It is the same table, and its rows are chosen, opened, grouped, paged, summed up and activated as they are on a wide surface. Going from one to the other keeps what is chosen and open, the row at the top of the view or the one the keyboard is on, and the keyboard itself. In a grid the arrows across walk the cells a row draws, and those up and down go from the last row to the first with no header between. To a reader every row still has a cell for each column, in the order they are drawn and then those that are not, under headers that say which way they are sorted. What needs a header to hold has no place there: resizing, moving and pinning columns, whose widths, order and pins are as they were once the surface is wide again.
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
    /// The rows open, by key, of those that hold rows or a panel: a signal or a part of a value one holds, which a press or a key on such a row sets. A row shut takes those open inside it with it, and a key no row has opens nothing. `None` (the default) is a table that keeps its own, starting with every row shut.
    #[props(some, into, default)]
    pub expanded: Option<Binding<HashSet<K>>>,
    /// Runs with the keys of the rows open each time the person opens or shuts one. A change written through `expanded` by the app does not run it.
    #[props(some, default)]
    pub on_expanded_change: Option<Handler<fn(HashSet<K>)>>,
    /// The columns the rows are gathered by, by key, the outermost first, a signal or a part of a value one holds, which the menu of a [groupable](crate::TableColumnProps::groupable) one's header sets, adding it as the innermost or taking it out from among them: the rows that hold one value in the first stand under a row of their own that says it and how many they are, inside it those that hold one value in the second, and so on. What a cell holds is its [`value`](crate::CellProps::value), and a column need not be shown to group by it; the rows that hold nothing in it are one group, the last. The others stand in the order their first rows are listed, or as the rows are [sorted](Self::sort): by what they hold, where it is by the column they are groups of, and by what its [`aggregate`](crate::TableColumnProps::aggregate) comes to in each where it is by another. Empty groups nothing. `None` (the default) is a table that keeps its own, starting with none.
    #[props(some, into, default)]
    pub groups: Option<Binding<Vec<C>>>,
    /// Runs with the columns the rows are grouped by, the outermost first, each time the person groups them by one or stops. A change written through `groups` by the app does not run it.
    #[props(some, default)]
    pub on_groups_change: Option<Handler<fn(Vec<C>)>>,
    /// The groups shut, by what their rows hold: a signal or a part of a value one holds, which a press or a key on a group's row sets. One no group is now is kept for when it is again. `None` (the default) is a table that keeps its own, starting with every group open.
    #[props(some, into, default)]
    pub collapsed_groups: Option<Binding<HashSet<GroupPath<C>>>>,
    /// Runs with the groups shut each time the person opens or shuts one. A change written through `collapsed_groups` by the app does not run it.
    #[props(some, default)]
    pub on_collapsed_groups_change: Option<Handler<fn(HashSet<GroupPath<C>>)>>,
    /// Whether a last row says what every row comes to in each column with an [`aggregate`](crate::TableColumnProps::aggregate), followed as they change: all the table lists, those of other pages and of groups shut among them, and none of those inside another, which the one over them is taken to answer for. It stays at the bottom of the view while the rows scroll, the last however they are sorted, and is walked to as they are, with the cell under the cursor copied, but never chosen, by a range of cells neither, nor activated. Not shown while the table has no rows. Off by default.
    #[props(default)]
    pub totals: bool,
    /// The order the columns stand in, by key, a signal or a part of a value one holds, which moving a [movable](crate::TableColumnProps::movable) one sets. Columns it leaves out stand after those it names, as they are declared, and a key no column shown has is passed over, and kept where it is as others move, so an order saved before a column was added or taken away still holds. `None` (the default) is a table that keeps its own, starting with the columns as they are declared.
    #[props(some, into, default)]
    pub order: Option<Binding<Vec<C>>>,
    /// Runs with every column in order, by key, each time the person moves one. A change written through `order` by the app does not run it.
    #[props(some, default)]
    pub on_order_change: Option<Handler<fn(Vec<C>)>>,
    /// The columns held at the edges of the view while the others scroll between them, by key, a signal or a part of a value one holds, which the menu of a [pinnable](crate::TableColumnProps::pinnable) one's header sets. They stand at that end of the columns, whatever the [`order`](Self::order), which a column let go of goes back to, and a key no column shown has is passed over and kept. `None` (the default) is a table that keeps its own, starting with none.
    #[props(some, into, default)]
    pub pinned: Option<Binding<ColumnPins<C>>>,
    /// Runs with the columns pinned each time the person pins one, lets go of one or moves one among them. A change written through `pinned` by the app does not run it.
    #[props(some, default)]
    pub on_pinned_change: Option<Handler<fn(ColumnPins<C>)>>,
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
    /// The cells chosen, in ranges that stay on the rows and the columns at their corners wherever those move: a signal or a part of a value one holds. Makes the table a grid whose cells are chosen rather than its rows, so it is not written beside [`selection`](Self::selection) or [`on_change`](Self::on_change). `None` (the default) chooses rows, unless [`on_cell_selection_change`](Self::on_cell_selection_change) is handed, which chooses cells the table keeps itself.
    #[props(some, into, default, excludes(selection, on_change))]
    pub cell_selection: Option<Binding<CellRanges<K, C>>>,
    /// Runs with the cells chosen each time the person changes which are, as a range is stretched too. A change written through `cell_selection` by the app does not run it. Makes the table a grid whose cells are chosen.
    #[props(some, default, excludes(selection, on_change))]
    pub on_cell_selection_change: Option<Handler<fn(CellRanges<K, C>)>>,
    /// Fired with the key of a row acted on: Enter on one of its cells, or a second press on it soon after a first, each choosing it alone. Makes the table a grid. The header is never activated: Enter or a press there sorts.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What the application brings a row into view with, by its key, built or not, moving neither the focus nor the selection: see [`RowsHandle`]. `None` (the default) leaves the view to the person and the keyboard.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// What a reader calls the table: "Assets", "Version history". It is drawn only over a list on a [narrow surface](#on-a-narrow-surface), beside the button that orders the rows; with `label_hidden` it is not drawn there either and still names the table.
    #[props(into)]
    pub label: Reactive<String>,
    /// See [`label_hidden`](crate::TextInputProps::label_hidden): for a table under a heading of the application's that already says it.
    #[props(default)]
    pub label_hidden: bool,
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
let (cell_selection, on_cells) = (props.cell_selection, props.on_cell_selection_change);
let chooses_cells = cell_selection.is_some() || on_cells.is_some();
let walked =
    chooses_cells || selection.is_some() || on_change.is_some() || on_activate.is_some();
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
let order = shared::heard(
    props.order.unwrap_or_else(|| signal(Vec::new()).into()),
    props.on_order_change,
);
let pins = shared::heard(
    props
        .pinned
        .unwrap_or_else(|| signal(ColumnPins::default()).into()),
    props.on_pinned_change,
);
let as_list = drawn_as_list(listed);
let arranged = arranged(listed, order, pins, as_list);
let row_height = TableTokens::current().row_height(size);
let view: RwSignal<Option<ScrollViewport>> = signal(None);
let places = RowPlaces::fixed(view, size, row_height);
let host: RwSignal<Option<NodeId>> = signal(None);
let direction = memo(move || host.get().map_or(Direction::Ltr, use_direction_at));
let held = Held::of(arranged, widths, places);
let every = columns_of(arranged, widths, size, held);
let columns = shown_of(every, arranged);
let pinned = latched(move || held.get() != Held::default());
let sort = sort.on_set(move |sort| said.update(|said| said.say(sort_words(every, &sort))));
let sorts = move || match sort_rows {
    true => sort.get(),
    false => Vec::new(),
};
let top = ordered(listed, sorts);
let grouped_by = shared::heard(
    props.groups.unwrap_or_else(|| signal(Vec::new()).into()),
    props.on_groups_change,
);
let groups = grouped(listed, top, move || grouped_by.get(), sorts);
let nests = latched(move || {
    groups.with(|groups| groups.top().is_some())
        || listed.with(|listed| listed.rows.iter().any(|row| row.opens()))
});
let open = shared::heard(
    props
        .expanded
        .unwrap_or_else(|| signal(HashSet::new()).into()),
    props.on_expanded_change,
);
let collapsed = shared::heard(
    props
        .collapsed_groups
        .unwrap_or_else(|| signal(HashSet::new()).into()),
    props.on_collapsed_groups_change,
);
let opening = Opening {
    rows: open,
    collapsed,
};
let all = expanded(listed, top, groups, sorts, nests, opening)?;
let details =
    latched(move || nests.get() && all.with(|lines| lines.iter().any(|line| line.has_panel())));
let paging = props
    .page_size
    .map(|size| Paging::new(props.page, size, all, details));
let rows = paging.map_or(all, |paging| paging.rows(all));
if let Some((pages, paging)) = props.track_pages.zip(paging) {
    effect(move || pages.set(paging.pages.get()));
}
let sums_up = props.totals;
let totals = memo(move || {
    listed.with(|listed| {
        let some = sums_up && !listed.rows.is_empty();
        some.then(|| Rc::new(TableLine::totals(listed.rows.iter().cloned().collect())))
    })
});
let lines = match sums_up {
    true => memo(move || ended_by(rows.get(), totals.get())),
    false => rows,
};
let (rows_before, rows_total) = (props.rows_before, props.rows_total);
let counted = memo(move || {
    let (rows, last) = (lines.get(), usize::from(totals.with(Option::is_some)));
    let by_level = walked && nests.get();
    let held = match (paging, by_level) {
        (_, true) => groups.with(|groups| match groups.top() {
            Some(groups) => groups.len(),
            None => top.with(|rows| rows.len()),
        }),
        (Some(_), false) => all.with(|rows| rows.len()),
        (None, false) => rows.len() - last,
    };
    let before = match (paging, rows_before) {
        (Some(_), _) if by_level => 0,
        (Some(paging), _) => paging.before.get(),
        (None, Some(before)) => before.get(),
        (None, None) => 0,
    };
    let total = match (paging, rows_total) {
        (Some(_), _) => Some(held),
        (None, Some(total)) => Some(total.get().max(before + held)),
        (None, None) => rows_before.is_none().then_some(held),
    };
    let total = total.map(|total| total + last);
    Counted {
        rows,
        before,
        total,
    }
});
let wraps = latched(move || every.with(|every| every.iter().any(|column| column.wraps)));
let grid = walked.then(|| {
    CollectionState::starting(
        move || lines.get(),
        RowSelection::new(Selection::heard(selection, on_change)),
        |line: &Rc<TableLine<K, C>>| line.row_key().is_some(),
        places,
        on_activate,
        move || columns.with(|columns| columns.first().map(|column| column.key.clone())),
    )
    .part_of(move || all.get())
});
let cells = chooses_cells.then(|| {
    let ranges = cell_selection.unwrap_or_else(|| signal(CellRanges::default()).into());
    CellChoice::new(shared::heard(ranges, on_cells), all, columns, said)
});
let table = Table {
    listed,
    columns,
    every,
    as_list,
    list: ListColumns::of(every, arranged),
    counted,
    heading: heading_of(every),
    least_width: least_width(columns),
    rows,
    all,
    expanded: open,
    grouped_by,
    groups,
    collapsed,
    sums_up,
    totals,
    nests,
    paging,
    wraps,
    details,
    places,
    grid,
    order,
    pins,
    pinned,
    arranged,
    header_drag: OwnerCell::new(HeaderDrag::new()),
    said,
    cells,
    controls: HeldControls::new(),
    sort,
    header_menu: AskedMenu::new(None, None),
    asked_about: signal(None),
    widths,
    row_height,
    direction,
};
// Before the scroll is built, so a row asked for meanwhile is sought among rows that already stand so.
table.stand_rows();
follow_the_page(table);
keep_the_keyboard(table, host);
places.led_by(props.handle, move |key| table.sought(key));
let list: RwSignal<Option<FocusId>> = signal(None);
if let Some(grid) = grid {
    follow_a_removed_column(columns, grid);
    effect(move || grid.set_keyboard(list.get().map(KeyboardOn::Rows)));
}
let on_key = move |key: &Key| table.on_key(key, direction.peek());
let moves = memo(move || table.moves_columns());
let carried = table.header_drag.get().session.clone();
let nothing = Reactive::of(move || rows.with(|rows| rows.is_empty()));
let label = props.label;

[view]
rows_or_empty size:size nothing:nothing kept:row_height empty:(props.empty.clone()) commands:(table.commands()) has_over:(Reactive::of(move || table.is_ordered_from_over_it())) track_node_id:host
    list_bar slot:"over" table:table label:label label_hidden:props.label_hidden host:host
    if let Some(grid) = grid
        scroll grow:1 role:(if table.is_tree() { Role::TreeGrid } else { Role::Grid }) reserve_bar multiselectable:(table.chooses_several()) a11y_label:$label
                consumes_keys:(table.keys()) on_key:(move |key: &Key| on_key(key)) on_focus:(move |now: bool| if now { grid.seed_cursor() })
                focus_ring:(if $as_list { grid.own_ring() } else { None }) active_descendant:(grid.cursor_control())
                track_viewport:view track_focus_id:list arrival_margin_bottom:(table.footer_height()) arrival_margin_start:(table.covered().start) arrival_margin_end:(table.covered().end)
            table_lines table:table
    else
        scroll grow:1 reserve_bar a11y_label:$label track_viewport:view arrival_margin_bottom:(table.footer_height()) arrival_margin_start:(table.covered().start) arrival_margin_end:(table.covered().end)
            table_lines table:table label:label
    header_menu table:table host:host
    if $moves
        drag_label label:(Reactive::of({ let carried = carried.clone(); move || carried.label() })) pointer:(Reactive::of({ let carried = carried.clone(); move || carried.pointer() }))
    box role:status absolute announces:$said
