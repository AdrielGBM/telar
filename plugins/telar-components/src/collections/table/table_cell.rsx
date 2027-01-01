[logic]
use std::rc::Rc;

use crate::collections::table::column_order::LineEnd;
use crate::collections::table::column_pins::Pin;
use crate::collections::table::content::{DeclaredCell, LineKey, TableLine};
use crate::collections::table::pin_ground::{PinGroundProps, pin_ground};
use crate::collections::table::row_opener::{RowOpenerProps, row_opener};
use crate::collections::table::table_state::{Column, Table, TableTokens, wash};
use crate::shared::collection::GridCell;
use crate::shared::row_cells::{CellContent, cell_content};
use crate::shared::rows::{Line, RowKey};
use telar::__markup::Leased;
use telar::focus::FocusId;
use telar::{Align, Clip, JustifyContent, Press, Role, Side, TextAlign, untrack};

/// A cell of a row of a table, read rather than operated, or of a grid, ringed while the keyboard's cursor is on it and pressed like the row it is in, or chosen itself and washed where the grid's cells are, squared off so those beside each other read as one block. It draws what its declaration holds, named by its text, as a reader would otherwise hear whatever it draws, or else that text, on as many lines as its width needs where its column wraps; nothing, where the row has no cell in its column. In the first column of a table whose rows open it stands under the row's own, set in by how deep the row is, after the mark that opens the row or the place one without leaves for it. A control in it is pressed from the grid with the cursor on it, or worked once the cell is entered, and stays a Tab stop of its own in a table read.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The row it is in.
    pub row: Rc<TableLine<K, C>>,
    /// Its column.
    pub column: Leased<Column<K, C>>,
    /// The cell as it was declared, `None` where the row has none in the column.
    pub cell: Option<DeclaredCell<C>>,
    /// Whether the pointer is over its row, followed where the cell is pinned.
    #[props(some, default)]
    pub hovered: Option<RwSignal<bool>>,
}

let (table, column, row) = (props.table, props.column, props.row);
let (size, heights) = (table.size(), table.cell_heights());
let place = column.cell;
let is_listed = table.as_list.peek();
// In a list only what the row is has lines to itself.
let wraps = column.wraps && (!is_listed || untrack(|| table.leads(&column.key)));
let at = Rc::new(GridCell {
    row: Line::Entry(row.id.clone()),
    column: column.key.clone(),
});
let cell = props.cell;
let text = cell.as_ref().map(|cell| cell.text);
let said = move || text.map_or_else(String::new, |text| text.get());
let drawn = cell
    .as_ref()
    .map(|cell| cell.children)
    .filter(Children::is_handed);
let is_drawn = drawn.is_some();
let nests = table.nests.peek();
let leads = {
    let column = column.clone();
    memo(move || nests && table.leads(&column.key))
};
let name = move || (is_drawn || leads.get()).then(&said);
let content = match (drawn, table.grid) {
    (Some(drawn), Some(grid)) => Some(cell_content(grid, table.controls, &at, &drawn)?),
    (Some(drawn), None) => Some(CellContent {
        drawn,
        controls: None,
    }),
    (None, _) => None,
};
let controls = content.as_ref().and_then(|content| content.controls);
let content = content.map(|content| content.drawn);
let held: RwSignal<Option<FocusId>> = signal(None);
if let Some(grid) = table.grid.filter(|_| controls.is_none()) {
    grid.built().track((*at).clone(), held);
}
let chosen = table.cells.map(|cells| {
    let at = Rc::clone(&at);
    let holds = memo(move || cells.holds(&at));
    Reactive::of(move || holds.get())
});
let fill = {
    let chosen = chosen.clone();
    move || wash(chosen.as_ref()?.get(), false)
};
let ground = untrack(|| table.pinned.get()).then(|| column.clone());
let rule = (row.id == LineKey::Totals).then_some(Side::Above);
let over = {
    let (id, chosen, hovered) = (row.id.clone(), chosen.clone(), props.hovered);
    Reactive::of(move || match (&chosen, table.grid) {
        (Some(chosen), _) => wash(chosen.get(), false),
        (None, Some(_)) => table.wash(&id, hovered.is_some_and(|hovered| hovered.get())),
        (None, None) => None,
    })
};
let radius = move || match table.cells {
    Some(_) => 0.0,
    None => TableTokens::current().radius(),
};
let ring = {
    let at = Rc::clone(&at);
    move || match controls {
        Some(_) => None,
        None => table.ring(&at),
    }
};
let press = {
    let at = Rc::clone(&at);
    move |press: Press| match controls {
        Some(controls) => controls.press(),
        None => table.press(&at, press.by),
    }
};
let double_press = {
    let at = Rc::clone(&at);
    move || {
        if controls.is_none() {
            table.grid().double_press(&at)
        }
    }
};
let reach = move || table.reach(&at);
let (across, justify) = match column.align {
    Align::Start => (TextAlign::Start, JustifyContent::START),
    Align::Center => (TextAlign::Center, JustifyContent::CENTER),
    Align::End => (TextAlign::End, JustifyContent::END),
};
let heads = match row.row_key() {
    Some(_) => column.heads_rows,
    None => untrack(|| table.leads(&column.key)),
};
let role = match heads {
    true => Role::RowHeader,
    false => Role::Cell,
};
let (clip, lines) = match is_listed {
    true => (Clip::default(), Some(std::num::NonZeroU16::MIN)),
    false => (Clip::both(), None),
};

[view]
if table.grid.is_some() && heads
    row role:rowheader reached_by:reach a11y_label:(name()) keyboard_cursor:(ring()) track_focus_id:held on_press:press on_double_press:double_press
            toggled:chosen fill:(fill()) radius:(radius())
            align:center justify:(justify) height:(heights.height) min_height:(heights.min_height) pad_y:(heights.pad_y)
            pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
            sticky:(place.get().pin.is_some()) inset_start:(Pin::inset(place.get().pin, LineEnd::Start)) inset_end:(Pin::inset(place.get().pin, LineEnd::End))
        view shown
else if table.grid.is_some()
    row role:gridcell reached_by:reach a11y_label:(name()) keyboard_cursor:(ring()) track_focus_id:held on_press:press on_double_press:double_press
            toggled:chosen fill:(fill()) radius:(radius())
            align:center justify:(justify) height:(heights.height) min_height:(heights.min_height) pad_y:(heights.pad_y)
            pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
            sticky:(place.get().pin.is_some()) inset_start:(Pin::inset(place.get().pin, LineEnd::Start)) inset_end:(Pin::inset(place.get().pin, LineEnd::End))
        view shown
else
    row role:(role) a11y_label:(name())
            align:center justify:(justify) height:(heights.height) min_height:(heights.min_height) pad_y:(heights.pad_y)
            pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
            sticky:(place.get().pin.is_some()) inset_start:(Pin::inset(place.get().pin, LineEnd::Start)) inset_end:(Pin::inset(place.get().pin, LineEnd::End))
        view shown

[view "shown"]
if let Some(column) = ground
    pin_ground table:table column:column wash:over ruled:rule
if nests
    if $leads
        row_opener table:table row:(Rc::clone(&row))
if let Some(content) = content
    children content
else if wraps
    text "{said()}" grow:1 shrink:1 min_width:0 text_wrap:wrap text_align:(across) font_size:(size.text_scale())em
else
    text "{said()}" shrink:1 min_width:0 text_wrap:nowrap clip:(clip) max_lines:(lines) ellipsis font_size:(size.text_scale())em
