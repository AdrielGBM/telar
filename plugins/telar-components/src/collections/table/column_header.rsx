[logic]
use crate::collections::table::table_state::{Table, TableTokens};
use crate::layout::resizable::resize_handle::{
    ResizableTokens, ResizeEdge, ResizeHandleProps, SizeEdit, resize_handle,
};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey};
use crate::shared::{self, Mark, MarkProps, mark};
use crate::strings;
use telar::focus::FocusId;
use telar::{Clip, Press, Size, SortDirection};

/// The header of a column of a table, named by the column's label alone, so a reader does not hear its splitter's name in it too: in a grid a cell the cursor rests on, in a table a cell holding the button that sorts by it where it is sortable.
///
/// On its inline-end edge stands the splitter a drag or a key step resizes the column by, where a canceled drag gives the widths back as they were before it, so a flexible column it took hold of flexes again; or, on a column not resized from there, the same rule drawn and not said, since a rule a reader heard would stand among the row's cells.
pub(crate) struct Props<K: RowKey> {
    /// The table.
    pub table: Table<K>,
    /// The place of the column among the table's.
    pub column: usize,
}

let (table, index) = (props.table, props.column);
let size = table.size();
let column = table.column(index);
let (sortable, resizable) = (column.sortable, column.resizable);
let divides = index + 1 < table.width();
let label = Reactive::of(table.label_of(index));
let narrowest = Size::new(column.min_width, 0.0);
let sorted = {
    let id = column.id.clone();
    Reactive::of(move || table.sorted_by(&id).filter(|_| sortable))
};
let point = Reactive::of(move || match sorted.get() {
    Some(SortDirection::Descending) => Mark::ChevronDown,
    _ => Mark::ChevronUp,
});
let at = GridCell {
    row: Line::Head,
    column: index,
};
let held: RwSignal<Option<FocusId>> = signal(None);
if let Some(grid) = table.grid {
    grid.built().track(at.clone(), held);
}
let ring = {
    let at = at.clone();
    move || table.ring(&at)
};
let press = {
    let at = at.clone();
    move |press: Press| table.press(&at, press.by)
};
let double_press = {
    let at = at.clone();
    move || table.grid().double_press(&at)
};
let reach = move || table.reach(&at);
let laid = signal(Rect::default());
let edits = {
    let id = column.id.clone();
    SizeEdit::new(table.widths, move |widths, size| {
        widths.insert(id.clone(), size.width);
    })
};

[view]
if table.grid.is_some()
    row role:columnheader reached_by:reach a11y_label:$label sorted:$sorted keyboard_cursor:(ring()) track_focus_id:held track_rect:laid
            on_press:press on_double_press:double_press radius:(TableTokens::current().radius())
            align:center justify:(table.cell(index).justify) height:(table.row_height) pad_start:(table.cell(index).pad_start) pad_end:(table.cell(index).pad_end)
            width:(table.cell(index).width) basis:(table.cell(index).basis) grow:(table.cell(index).grow) shrink:(table.cell(index).shrink) min_width:(table.cell(index).min_width)
        view words
        view edge
else
    row role:columnheader a11y_label:$label sorted:$sorted track_rect:laid
            align:center justify:(table.cell(index).justify) height:(table.row_height) pad_start:(table.cell(index).pad_start) pad_end:(table.cell(index).pad_end)
            width:(table.cell(index).width) basis:(table.cell(index).basis) grow:(table.cell(index).grow) shrink:(table.cell(index).shrink) min_width:(table.cell(index).min_width)
        if sortable
            row role:button a11y_label:$label on_press:(move |_| table.sort_by(index)) align:center min_width:0 shrink:1
                    radius:(TableTokens::current().radius()) hover_style(fill:(shared::hover_wash()))
                view words
        else
            view words
        view edge

[view "words"]
text "{$label}" shrink:1 min_width:0 text_wrap:nowrap clip:(Clip::both()) font_size:(size.text_scale())em font_weight:(shared::strong_weight())
if $sorted.is_some()
    row align:center shrink:0 pad_start:(shared::gap_sm(size))
        mark name:point size:size

[view "edge"]
if resizable
    row absolute inset_top:(shared::gap_sm(size)) inset_bottom:(shared::gap_sm(size)) inset_end:0
        resize_handle edge:(ResizeEdge::End) content_size:(Size::new($laid.width, 0.0)) edits:edits.clone() min:narrowest divider:divides
                label:(strings::text_with(strings::RESIZE_COLUMN, &[("label", &$label)]))
else if divides
    row absolute inset_top:(shared::gap_sm(size)) inset_bottom:(shared::gap_sm(size)) inset_end:0
        col align:center width:(ResizableTokens::current().thickness())
            box grow:1 width:(ResizableTokens::current().rule_width()) fill:(ResizableTokens::current().rule()) radius:full
