[logic]
use std::rc::Rc;

use crate::collections::table::content::TableLine;
use crate::collections::table::table_state::{Table, TableTokens};
use crate::shared;
use crate::shared::collection::GridCell;
use crate::shared::row_cells::{CellContent, cell_content};
use crate::shared::rows::{Line, RowKey};
use telar::focus::FocusId;
use telar::{Press, Role, untrack};

/// What an open row of a table shows under it: a row of its own, of one cell across every column, as tall as what it holds and set in to stand under the row's own words. It keeps to the view while the columns scroll sideways, and in a grid is a cell the cursor walks to, whose controls are worked as those of any cell are, and which a press goes to without choosing anything.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The line, as its row declared what it shows.
    pub row: Rc<TableLine<K, C>>,
}

let (table, row) = (props.table, props.row);
let (size, places, id) = (table.size(), table.places, row.id.clone());
let drawn = row.shown_under().cloned().unwrap_or_default();
let place = table.place_of(id.clone());
let level = table.level_of(id.clone());
let inset = TableTokens::current().pad_x(size);
let indent = TableTokens::current().indent(size);
let mark = shared::icon_size(size) + shared::gap_sm(size);
let pad_start = move || inset + mark + level.get().saturating_sub(2) as f32 * indent;
let width = memo(move || table.width_in_view());
let at = table.columns.peek().first().map(|first| {
    Rc::new(GridCell {
        row: Line::Entry(id),
        column: first.key.clone(),
    })
});
let content = match (table.grid, &at) {
    (Some(grid), Some(at)) => cell_content(grid, table.controls, &**at, &drawn)?,
    _ => CellContent {
        drawn,
        controls: None,
    },
};
let (controls, content) = (content.controls, content.drawn);
let held: RwSignal<Option<FocusId>> = signal(None);
if let (Some(grid), Some(at), None) = (table.grid, &at, controls) {
    grid.built().track((**at).clone(), held);
}
let ring = {
    let at = at.clone();
    move || match controls {
        Some(_) => None,
        None => table.ring(at.as_deref()?),
    }
};
let press = {
    let at = at.clone();
    move |press: Press| match (controls, &at) {
        (Some(controls), _) => controls.press(),
        (None, Some(at)) => table.press(at, press.by),
        (None, None) => {}
    }
};
let reach = move || {
    if let Some(at) = &at {
        table.reach(at);
    }
};
let radius = TableTokens::current().radius();
let is_tree = untrack(|| table.is_tree());

[view]
if table.grid.is_some()
    row role:(if is_tree { Role::TreeRow } else { Role::Row }) reached_by:(reach.clone()) positioned:$place shrink:0 pad_start:(table.bar_lane().start) pad_end:(table.bar_lane().end)
        row role:gridcell reached_by:reach keyboard_cursor:(ring()) track_focus_id:held on_press:press radius:(radius)
                align:center min_height:(table.row_height) pad_y:(shared::gap_sm(size)) pad_start:(pad_start()) pad_end:(inset)
                width:$width min_width:0 max_width:$width sticky inset_start:(table.bar_lane().start)
            view shown
else
    row role:row positioned:$place shrink:0 pad_start:(table.bar_lane().start) pad_end:(table.bar_lane().end)
        row role:(Role::Cell)
                align:center min_height:(table.row_height) pad_y:(shared::gap_sm(size)) pad_start:(pad_start()) pad_end:(inset)
                width:$width min_width:0 max_width:$width sticky inset_start:(table.bar_lane().start)
            view shown

[view "shown"]
col grow:1 basis:0 min_width:0
    children content
