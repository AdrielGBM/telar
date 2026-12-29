[logic]
use std::rc::Rc;

use crate::collections::table::content::TableLine;
use crate::collections::table::table_state::{Column, Table, TableTokens};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey};
use telar::__markup::Leased;
use telar::focus::FocusId;
use telar::{Align, Clip, JustifyContent, Press, Role, TextAlign};

/// A cell of a row of a table, read rather than operated, or of a grid, ringed while the keyboard's cursor is on it and pressed like the row it is in. It draws what its declaration holds, named by its text, as a reader would otherwise hear whatever it draws, or else that text, on as many lines as its width needs where its column wraps; nothing, while the row has no cell in its column.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The row it is in.
    pub row: Rc<TableLine<K, C>>,
    /// Its column.
    pub column: Leased<Column<K, C>>,
}

let (table, column, row) = (props.table, props.column, props.row);
let (size, places) = (table.size(), table.places);
let (wraps, place) = (column.wraps, column.cell);
let at = Rc::new(GridCell {
    row: Line::Entry(row.id.clone()),
    column: column.key.clone(),
});
let shown = row.shown_in(&at.column);
let said = move || shown.get().map_or_else(String::new, |cell| cell.text.get());
let name = move || {
    let drawn = shown.get().filter(|cell| cell.children.is_handed());
    drawn.map(|cell| cell.text.get())
};
let held: RwSignal<Option<FocusId>> = signal(None);
if let Some(grid) = table.grid {
    grid.built().track((*at).clone(), held);
}
let ring = {
    let at = Rc::clone(&at);
    move || table.ring(&at)
};
let press = {
    let at = Rc::clone(&at);
    move |press: Press| table.press(&at, press.by)
};
let double_press = {
    let at = Rc::clone(&at);
    move || table.grid().double_press(&at)
};
let reach = move || table.reach(&at);
let (across, justify) = match column.align {
    Align::Start => (TextAlign::Start, JustifyContent::START),
    Align::Center => (TextAlign::Center, JustifyContent::CENTER),
    Align::End => (TextAlign::End, JustifyContent::END),
};
let role = match column.heads_rows {
    true => Role::RowHeader,
    false => Role::Cell,
};

[view]
if table.grid.is_some() && column.heads_rows
    row role:rowheader reached_by:reach a11y_label:(name()) keyboard_cursor:(ring()) track_focus_id:held on_press:press on_double_press:double_press
            radius:(TableTokens::current().radius())
            align:center justify:(justify) height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
            pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
        view shown
else if table.grid.is_some()
    row role:gridcell reached_by:reach a11y_label:(name()) keyboard_cursor:(ring()) track_focus_id:held on_press:press on_double_press:double_press
            radius:(TableTokens::current().radius())
            align:center justify:(justify) height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
            pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
        view shown
else
    row role:(role) a11y_label:(name())
            align:center justify:(justify) height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
            pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
        view shown

[view "shown"]
match $shown as cell key cell.as_ref().map(|cell| cell.id())
    Some(cell) if cell.children.is_handed()
        let content = cell.peek().children.clone()
        children content
    _ if wraps
        text "{said()}" grow:1 shrink:1 min_width:0 text_wrap:wrap text_align:(across) font_size:(size.text_scale())em
    _
        text "{said()}" shrink:1 min_width:0 text_wrap:nowrap clip:(Clip::both()) font_size:(size.text_scale())em
