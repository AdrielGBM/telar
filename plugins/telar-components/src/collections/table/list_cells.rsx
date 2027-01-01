[logic]
use std::rc::Rc;

use crate::collections::table::content::{DeclaredCell, LineKey, TableLine};
use crate::collections::table::list_form::UNSEEN;
use crate::collections::table::summaries::Summary;
use crate::collections::table::table_cell::{TableCellProps, table_cell};
use crate::collections::table::table_state::{Column, Table, TableTokens, bar_lane};
use crate::shared;
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey};
use telar::__markup::Leased;
use telar::{Press, Role, layout_grid, untrack};

/// The cells of a row of a table drawn as a list: what the row is over its details, those that say something, a dot between one and the next, and what stands at its end; or what a row that draws itself draws, from edge to edge. The cells of the columns it does not draw are there for a reader, who finds one for each column in every row, and a press between those it draws is one on the first. A rule under it stands in from the row's start as far as its words, but where what it opened shows under it or the totals, which draw their own, come next.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The row.
    pub row: Rc<TableLine<K, C>>,
    /// What it says, for a row of the table's own over some of its rows.
    #[props(default)]
    pub summary: Option<Summary<K, C>>,
}

let (table, row, summary) = (props.table, props.row, props.summary);
let size = table.size();
let inset = TableTokens::current().pad_x(size);
let ring = table.list_ring();
let draws_itself = row.drawn_narrow().is_some();
// What the application draws, and the name a row of the table's own gives, say how strong each of their words is.
let is_plain = draws_itself || summary.is_some();
let (main, details, end, unseen) = (
    table.list.main,
    table.list.details,
    table.list.end,
    table.list.unseen,
);
let first = table.columns.peek().first().map(|first| {
    Rc::new(GridCell {
        row: Line::Entry(row.id.clone()),
        column: first.key.clone(),
    })
});
let press = {
    let first = first.clone();
    move |press: Press| {
        if let Some(at) = &first {
            table.press(at, press.by);
        }
    }
};
let double_press = move || {
    if let Some(at) = &first {
        table.grid().double_press(at);
    }
};
let shown = {
    let (row, summary) = (Rc::clone(&row), summary.clone());
    move |column: &Leased<Column<K, C>>| -> Reactive<Option<DeclaredCell<C>>> {
        match &summary {
            Some(summary) => {
                let leads = untrack(|| table.leads(&column.key));
                Reactive::constant(Some(summary.cell(column.clone(), leads)))
            }
            None => table.listed_cell(&row, &column.key),
        }
    }
};
let says = {
    let shown = shown.clone();
    move |column: &Leased<Column<K, C>>| {
        let shown = shown(column);
        Reactive::of(move || {
            shown
                .get()
                .is_some_and(|cell| !cell.text.get().trim().is_empty())
        })
    }
};
let speaking = memo(move || {
    details.with(|details| {
        let says = details.iter().filter(|column| says(column).get());
        Vec::from_iter(says.map(|column| column.key.clone()))
    })
});
let follows = move |column: &C| {
    speaking.with(|speaking| {
        speaking
            .iter()
            .position(|key| key == column)
            .is_some_and(|at| at > 0)
    })
};
let level = table.level_of(row.id.clone());
let under_words = move || match table.nests.get() {
    true => {
        let indent = TableTokens::current().indent(size);
        level.get().saturating_sub(1) as f32 * indent
            + shared::icon_size(size)
            + shared::gap_sm(size)
    }
    false => 0.0,
};
// The least the surface can draw, since the cells beside it are padded already: a whole cell in a terminal.
let beside_dot = layout_grid().snap_size_x(1.0);
let quiet = memo(shared::muted);
let (pad_start, pad_end, pad_y) = match draws_itself {
    true => (0.0, 0.0, 0.0),
    false => (
        inset - ring,
        inset + bar_lane() - ring,
        shared::gap_xs(size),
    ),
};
let ruled = {
    let row = Rc::clone(&row);
    let ended = move |id: &LineKey<K, C>| {
        let last = table
            .rows
            .with(|rows| rows.iter().next_back().is_some_and(|last| last.id == *id));
        *id == LineKey::Totals || (last && table.totals.with(Option::is_some))
    };
    move || !draws_itself && !ended(&row.id) && !(row.has_panel() && table.is_open(&row.id))
};

[view]
row align:center grow:1 shrink:1 basis:0 min_width:0 pad_start:(pad_start) pad_end:(pad_end) pad_y:(pad_y)
    if table.grid.is_some()
        box absolute:fill role:group a11y:hidden on_press:press on_double_press:double_press
    col input_transparent grow:1 shrink:1 basis:0 min_width:0
        if is_plain
            view main
        else
            col input_transparent font_weight:$theme.font_weight_strong
                view main
        if $speaking.len() > 0
            row input_transparent align:center min_width:0 pad_start:(under_words()) color:$quiet font_size:(shared::CAPTION_RATIO)em
                for column in $details key column.identity()
                    if follows(&column.peek().key)
                        row a11y:hidden input_transparent shrink:0 pad_x:(beside_dot)
                            text "·"
                    view cell with:(column.peek())
        else
            for column in $details key column.identity()
                view unseen with:(column.peek())
    for column in $end key column.identity()
        view cell with:(column.peek())
    for column in $unseen key column.identity()
        view unseen with:(column.peek())
    box absolute input_transparent shown:(ruled()) inset_start:(inset) inset_end:0 inset_bottom:0 height:(shared::border_width()) fill:(shared::border())

[view "main"]
for column in $main key column.identity()
    view cell with:(column.peek())

[view "cell" with:(column: Leased<Column<K, C>>)]
let said = shown(&column)
match $said as said key said.as_ref().map(|cell| cell.id())
    said
        table_cell table:table row:(Rc::clone(&row)) column:(column.clone()) cell:(said.peek())

[view "unseen" with:(column: Leased<Column<K, C>>)]
let said = shown(&column)
box role:(if column.heads_rows && row.row_key().is_some() { Role::RowHeader } else { Role::Cell }) a11y_label:(said.get().map_or_else(String::new, |cell| cell.text.get())) absolute
        inset_start:0 inset_bottom:0 width:(UNSEEN) height:(UNSEEN)
