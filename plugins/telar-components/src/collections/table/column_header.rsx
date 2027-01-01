[logic]
use crate::collections::table::column_order::LineEnd;
use crate::collections::table::column_pins::Pin;
use crate::collections::table::pin_ground::{PinGroundProps, pin_ground};
use crate::collections::table::table_state::{Column, Sorted, Table, TableTokens};
use crate::layout::resizable::resize_handle::{
    ResizableTokens, ResizeEdge, ResizeHandleProps, SizeEdit, resize_handle,
};
use crate::overlays::menu::context_menu::{MenuPlace, TargetCommand};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey};
use crate::shared::{self, Mark, MarkProps, mark};
use crate::strings;
use telar::__markup::Leased;
use telar::focus::{self, FocusId};
use telar::{
    Align, Clip, CommandScope, JustifyContent, Press, Side, Size, SortDirection, commands,
    untrack,
};

/// The header of a column of a table, named by the column's label alone, so a reader does not hear its splitter's name in it too: in a grid a cell the cursor rests on, in a table a cell holding the button that sorts by it where it is sortable.
///
/// Where it has a menu of its own, a secondary press, a long press or the context-menu key on it opens that. A column that can be moved is carried by its header, which shows the line a column carried would land on where that is beside it. On its inline-end edge, or its inline-start one while it is pinned at the end, stands the splitter a drag or a key step resizes the column by, where a canceled drag gives the widths back as they were before it, so a flexible column it took hold of flexes again; or, on a column not resized from there, the same rule drawn and not said, since a rule a reader heard would stand among the row's cells.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The column.
    pub column: Leased<Column<K, C>>,
}

let (table, column) = (props.table, props.column);
let (size, place) = (table.size(), column.cell);
let justify = match column.align {
    Align::Start => JustifyContent::START,
    Align::Center => JustifyContent::CENTER,
    Align::End => JustifyContent::END,
};
let sortable = {
    let column = column.clone();
    Reactive::of(move || column.is_sortable())
};
let resizable = {
    let column = column.clone();
    Reactive::of(move || column.is_resizable())
};
let label = {
    let column = column.clone();
    Reactive::of(move || column.label())
};
let narrowest = {
    let column = column.clone();
    Reactive::of(move || Size::new(column.min_width(), 0.0))
};
let sorted = {
    let key = column.key.clone();
    Reactive::of(move || table.sorted_by(&key).filter(|_| sortable.get()))
};
let point = Reactive::of(move || match sorted.get().map(|sorted| sorted.direction) {
    Some(SortDirection::Descending) => Mark::ChevronDown,
    _ => Mark::ChevronUp,
});
// A document may say it of one header at a time, the one that orders the rows before the rest.
let leads = Reactive::of(move || {
    let first = sorted.get().filter(|sorted| sorted.place == 1);
    first.map(|sorted| sorted.direction)
});
let follows = Reactive::of(move || sorted.get().and_then(Sorted::described));
let ordinal = Reactive::of(move || {
    let several = sorted.get().filter(|sorted| sorted.count > 1);
    several.map(|sorted| sorted.place.to_string())
});
let at = GridCell {
    row: Line::Head,
    column: column.key.clone(),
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
    let column = column.clone();
    move |press: Press| table.press_header(&column, press.by)
};
let sort = {
    let column = column.clone();
    move || table.sort_by(&column, telar::modifiers().is_shift)
};
let double_press = {
    let at = at.clone();
    move || table.grid().double_press(&at)
};
let sorter: RwSignal<Option<FocusId>> = signal(None);
let has_menu = untrack(|| table.has_menu(&column));
let asks_at = has_menu.then(|| {
    let at = at.clone();
    Handler::from(move |x: f32, y: f32| {
        if let Some(grid) = table.grid {
            grid.put_cursor(&at);
            grid.take_focus();
        } else if let Some(sorter) = sorter.peek() {
            focus::pass_to(sorter);
        }
        table.ask_header(&at.column, MenuPlace::At((x, y)));
    })
});
let asks_from_keyboard = has_menu.then(|| {
    let key = column.key.clone();
    commands(
        CommandScope::Within,
        move |TargetCommand::Ask: TargetCommand| table.ask_header_from_keyboard(&key),
    )
});
let reach = move || table.reach(&at);
let laid = signal(Rect::default());
let drag = table.header_drag.get();
drag.track(&column.key, laid);
let sought = untrack(|| column.is_movable() || column.is_pinnable());
if sought {
    let (key, drag) = (column.key.clone(), drag.clone());
    effect(move || {
        let laid = laid.get();
        if drag.takes_sight_of(&key) {
            table.reveal_span(&key, laid);
        }
    });
}
let lands = {
    let key = column.key.clone();
    memo(move || table.lands_on(&key))
};
let carried = {
    let column = column.clone();
    move || table.carried(&column)
};
let ground = untrack(|| table.pinned.get()).then(|| column.clone());
// The end of a column pinned there stays against the table's, so it widens from its start.
let from_start = memo(move || place.get().pin.is_some_and(|pin| pin.edge == LineEnd::End));
// The line along a pinned column's inner edge stands where its rule would.
let divides = memo(move || {
    let place = place.get();
    place.divides && table.lined_edge(place.pin) != Some(LineEnd::Start)
});
let edits = {
    let key = column.key.clone();
    SizeEdit::new(table.widths, move |widths, size| {
        widths.insert(key.clone(), size.width);
    })
};

[view]
if table.grid.is_some()
    row role:columnheader reached_by:reach a11y_label:$label sorted:$leads described:$follows keyboard_cursor:(ring()) track_focus_id:held track_rect:laid drag_item:(carried())
            on_press:press on_double_press:double_press on_context_menu:asks_at commands:asks_from_keyboard radius:(TableTokens::current().radius())
            align:center justify:(justify) height:(table.row_height) pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
            sticky:(place.get().pin.is_some()) inset_start:(Pin::inset(place.get().pin, LineEnd::Start)) inset_end:(Pin::inset(place.get().pin, LineEnd::End))
        view ground
        view words
        view edge
else
    row role:columnheader a11y_label:$label sorted:$leads described:$follows track_rect:laid drag_item:(carried()) on_context_menu:asks_at commands:asks_from_keyboard
            align:center justify:(justify) height:(table.row_height) pad_start:(place.get().pad_start) pad_end:(place.get().pad_end)
            width:(place.get().width) basis:(place.get().basis) grow:(place.get().grow) shrink:(place.get().shrink) min_width:(place.get().min_width)
            sticky:(place.get().pin.is_some()) inset_start:(Pin::inset(place.get().pin, LineEnd::Start)) inset_end:(Pin::inset(place.get().pin, LineEnd::End))
        view ground
        if $sortable
            row role:button track_focus_id:sorter a11y_label:$label on_press:(move |_| sort()) align:center min_width:0 shrink:1
                    radius:(TableTokens::current().radius()) hover_style(fill:(shared::hover_wash()))
                view words
        else
            view words
        view edge

[view "ground"]
if let Some(column) = ground
    pin_ground table:table column:column ruled:Side::Below

[view "words"]
text "{$label}" shrink:1 min_width:0 text_wrap:nowrap clip:(Clip::both()) font_size:(size.text_scale())em font_weight:(shared::strong_weight())
if $sorted.is_some()
    row align:center shrink:0 pad_start:(shared::gap_sm(size))
        mark name:point size:size
        if let Some(ordinal) = $ordinal
            text "{$ordinal}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em font_weight:(shared::strong_weight())

[view "edge"]
if $resizable && $from_start
    row absolute inset_top:(shared::gap_sm(size)) inset_bottom:(shared::gap_sm(size)) inset_start:0
        resize_handle edge:(ResizeEdge::Start) content_size:(Size::new($laid.width, 0.0)) edits:edits.clone() min:($narrowest)
                label:(strings::text_with(strings::RESIZE_COLUMN, &[("label", &$label)]))
else if $resizable
    row absolute inset_top:(shared::gap_sm(size)) inset_bottom:(shared::gap_sm(size)) inset_end:0
        resize_handle edge:(ResizeEdge::End) content_size:(Size::new($laid.width, 0.0)) edits:edits.clone() min:($narrowest) divider:$divides
                label:(strings::text_with(strings::RESIZE_COLUMN, &[("label", &$label)]))
else if $divides
    row absolute inset_top:(shared::gap_sm(size)) inset_bottom:(shared::gap_sm(size)) inset_end:0
        col align:center width:(ResizableTokens::current().thickness())
            box grow:1 width:(ResizableTokens::current().rule_width()) fill:(ResizableTokens::current().rule()) radius:full
if let Some(edge) = $lands
    box absolute input_transparent inset_top:0 inset_bottom:0 width:(shared::focus_ring_width()) fill:(shared::accent())
            inset_start:(($edge == LineEnd::Start).then_some(0.0)) inset_end:(($edge == LineEnd::End).then_some(0.0))
