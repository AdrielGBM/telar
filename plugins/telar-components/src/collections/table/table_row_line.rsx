[logic]
use std::rc::Rc;

use crate::collections::table::content::TableLine;
use crate::collections::table::list_cells::{ListCellsProps, list_cells};
use crate::collections::table::table_cell::{TableCellProps, table_cell};
use crate::collections::table::table_state::{Table, TableTokens, bar_lane};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey};
use telar::{Role, untrack};

/// A row of a table, one it declares or one of the table's own over some of those, or of a grid, whose rows are chosen and washed under the pointer unless its cells are chosen instead: a cell for each column, saying where it stands among the rows as they are ordered now.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The row as it was declared.
    pub row: Rc<TableLine<K, C>>,
}

let (table, row) = (props.table, props.row);
let columns = table.columns;
let id = row.id.clone();
let place = table.place_of(id.clone());
let height = table.places.height();
let as_list = table.as_list.peek();
let min_height = table
    .places
    .min_height()
    .filter(|_| as_list && row.drawn_narrow().is_none());
let lane = if as_list { 0.0 } else { bar_lane() };
let align = match height {
    Some(_) => telar::AlignItems::CENTER,
    None => telar::AlignItems::STRETCH,
};
let wash = {
    let id = id.clone();
    move |hovered: bool| table.wash(&id, hovered)
};
// A cell held over those that scroll is washed by itself, and hears what hovers the row.
let hovered = untrack(|| table.pinned.get()).then(|| signal(false));
let hovers = hovered.map(|hovered| Handler::from(move |over: bool| hovered.set(over)));
let summary = table.summary_of(&row);
let selected = (table.cells.is_none() && row.row_key().is_some()).then(|| {
    let id = id.clone();
    Reactive::of(move || table.grid().selection().is_selected(&id))
});
let headed = !table.heading.peek().is_empty();
let name = {
    let (row, summary) = (Rc::clone(&row), summary.clone());
    move || match (&summary, headed) {
        (Some(summary), _) => Some(summary.words()),
        (None, true) => table.heading.with(|columns| row.said_in(columns)),
        (None, false) => None,
    }
};
let is_tree = untrack(|| table.is_tree());
let opened = untrack(|| row.opens()).then(|| {
    let id = id.clone();
    Reactive::of(move || table.is_open(&id))
});
let reach = move || {
    if let Some(first) = columns.peek().first() {
        table.reach(&GridCell {
            row: Line::Entry(id.clone()),
            column: first.key.clone(),
        });
    }
};

[view]
if is_tree
    row role:(Role::TreeRow) on_hover:hovers reached_by:(reach.clone()) a11y_label:(name()) positioned:$place toggled:selected expanded:opened align:(align) shrink:0 height:(height) min_height:(min_height)
            pad_end:(lane)
            fill:(wash(false)) radius:(TableTokens::current().radius()) hover_style(fill:(wash(true)))
        view cells
else if table.grid.is_some()
    row role:row on_hover:hovers reached_by:reach a11y_label:(name()) positioned:$place toggled:selected align:(align) shrink:0 height:(height) min_height:(min_height)
            pad_end:(lane)
            fill:(wash(false)) radius:(TableTokens::current().radius()) hover_style(fill:(wash(true)))
        view cells
else
    row role:row a11y_label:(name()) positioned:$place align:(align) shrink:0 height:(height) min_height:(min_height) pad_end:(lane)
        view cells

[view "cells"]
if as_list
    list_cells table:table row:(Rc::clone(&row)) summary:(summary.clone())
else if let Some(summary) = summary.clone()
    for column in $columns key column.identity()
        match table.leads(&column.peek().key) as leads key *leads
            leads
                table_cell table:table row:(Rc::clone(&row)) column:(column.peek()) cell:(Some(summary.cell(column.peek(), leads))) hovered:hovered
else
    for column in $columns key column.identity()
        let shown = row.shown_in(&column.peek().key)
        match $shown as shown key shown.as_ref().map(|cell| cell.id())
            shown
                table_cell table:table row:(Rc::clone(&row)) column:(column.peek()) cell:(shown.peek()) hovered:hovered
