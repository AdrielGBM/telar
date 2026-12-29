[logic]
use std::rc::Rc;

use crate::collections::table::content::TableLine;
use crate::collections::table::table_state::{Table, TableTokens};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey};
use telar::focus::FocusId;
use telar::{Align, Clip, Press, Role, TextAlign};

/// A cell of a row of a table, read rather than operated, or of a grid, ringed while the keyboard's cursor is on it and pressed like the row it is in. It draws what its declaration holds, named by its text, as a reader would otherwise hear whatever it draws, or else that text, on as many lines as its width needs where its column wraps.
pub(crate) struct Props<K: RowKey> {
    /// The table.
    pub table: Table<K>,
    /// The row it is in.
    pub row: Rc<TableLine<K>>,
    /// The place of its column among the table's.
    pub column: usize,
}

let (table, index, row) = (props.table, props.column, props.row);
let (size, places) = (table.size(), table.places);
let column = table.column(index);
let wraps = column.wrap;
let content = row.content(index).cloned();
let drawn = content.is_some();
let at = Rc::new(GridCell {
    row: Line::Entry(row.id.clone()),
    column: index,
});
let said = move || row.cell_text(index);
let name = {
    let said = said.clone();
    move || drawn.then(&said)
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
let across = match column.align {
    Align::Start => TextAlign::Start,
    Align::Center => TextAlign::Center,
    Align::End => TextAlign::End,
};

[view]
if table.grid.is_some()
    row role:gridcell reached_by:reach a11y_label:(name()) keyboard_cursor:(ring()) track_focus_id:held on_press:press on_double_press:double_press
            radius:(TableTokens::current().radius())
            align:center justify:(table.cell(index).justify) height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
            pad_start:(table.cell(index).pad_start) pad_end:(table.cell(index).pad_end)
            width:(table.cell(index).width) basis:(table.cell(index).basis) grow:(table.cell(index).grow) shrink:(table.cell(index).shrink) min_width:(table.cell(index).min_width)
        view shown
else
    row role:(Role::Cell) a11y_label:(name())
            align:center justify:(table.cell(index).justify) height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
            pad_start:(table.cell(index).pad_start) pad_end:(table.cell(index).pad_end)
            width:(table.cell(index).width) basis:(table.cell(index).basis) grow:(table.cell(index).grow) shrink:(table.cell(index).shrink) min_width:(table.cell(index).min_width)
        view shown

[view "shown"]
if let Some(content) = content
    children content
else if wraps
    text "{said()}" grow:1 shrink:1 min_width:0 text_wrap:wrap text_align:(across) font_size:(size.text_scale())em
else
    text "{said()}" shrink:1 min_width:0 text_wrap:nowrap clip:(Clip::both()) font_size:(size.text_scale())em
